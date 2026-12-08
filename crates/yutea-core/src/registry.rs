//! Wine registry settings YUTEA manages (mouse, Retina mode, DPI, crash
//! dialog) and the bottle's "run at startup" list.

use crate::bottle::BottleConfig;
use std::path::Path;

/// Programs Windows (and Wine, whenever a bottle starts) runs at startup.
pub const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

/// The Run key's section header in Wine's user.reg.
const RUN_SECTION: &[u8] = br"[Software\\Microsoft\\Windows\\CurrentVersion\\Run]";

fn yn(b: bool) -> &'static str {
    if b { "y" } else { "n" }
}

/// A REGEDIT4 file with the bottle's managed settings.
///
/// Wine's crash dialog is turned off: while it is open, the crashed program
/// stays frozen instead of exiting. Steam's window helper then never gets
/// restarted (Steam's window stays black) and the frozen programs outlive
/// Quit. Crashes are still written to the program's log.
pub fn reg_file(c: &BottleConfig) -> String {
    let dpi: u32 = if c.high_resolution { 192 } else { 96 };
    format!(
        "REGEDIT4\r\n\r\n\
[HKEY_CURRENT_USER\\Software\\Wine\\Mac Driver]\r\n\
\"RetinaMode\"=\"{retina}\"\r\n\
\"CaptureDisplaysForFullscreen\"=\"{capture}\"\r\n\
\"UsePreciseScrolling\"=\"{precise}\"\r\n\
\"LeftCommandIsCtrl\"=\"{lcmd}\"\r\n\
\"RightCommandIsCtrl\"=\"{rcmd}\"\r\n\r\n\
[HKEY_CURRENT_USER\\Software\\Wine\\DirectInput]\r\n\
\"MouseWarpOverride\"=\"{warp}\"\r\n\r\n\
[HKEY_CURRENT_USER\\Control Panel\\Desktop]\r\n\
\"LogPixels\"=dword:{dpi:08x}\r\n\r\n\
[HKEY_CURRENT_USER\\Software\\Wine\\WineDbg]\r\n\
\"ShowCrashDialog\"=dword:00000000\r\n",
        retina = yn(c.high_resolution),
        capture = yn(c.mouse.capture_displays_for_fullscreen),
        precise = yn(c.mouse.precise_scrolling),
        lcmd = yn(c.mouse.left_command_is_ctrl),
        rcmd = yn(c.mouse.right_command_is_ctrl),
        warp = c.mouse.warp_override.wine_id(),
    )
}

/// Everything that must be pushed into Wine for the config to take effect.
/// Stored after applying so launches only re-apply when something changed.
pub fn signature(c: &BottleConfig) -> String {
    format!("{}\n{}", c.windows_version.wine_id(), reg_file(c))
}

/// Lines of the Run section of a Wine user.reg that set `name`, as byte
/// ranges (a value can continue on the next line after a trailing `\`).
fn run_entry_lines(text: &[u8], name: &str) -> Vec<std::ops::Range<usize>> {
    let want = format!("\"{}\"=", name.to_lowercase()).into_bytes();
    let mut out = Vec::new();
    let mut in_run = false;
    let mut pos = 0;
    let mut dropping = false;
    while pos < text.len() {
        let end = text[pos..].iter().position(|&c| c == b'\n').map_or(text.len(), |i| pos + i + 1);
        let line = &text[pos..end];
        let body = line.strip_suffix(b"\n").unwrap_or(line);
        let body = body.strip_suffix(b"\r").unwrap_or(body);
        if dropping {
            out.push(pos..end);
            dropping = body.ends_with(b"\\");
        } else if body.first() == Some(&b'[') {
            in_run = body.len() >= RUN_SECTION.len() && body[..RUN_SECTION.len()].eq_ignore_ascii_case(RUN_SECTION);
        } else if in_run && body.len() >= want.len() && body[..want.len()].eq_ignore_ascii_case(&want) {
            out.push(pos..end);
            dropping = body.ends_with(b"\\");
        }
        pos = end;
    }
    out
}

/// True if Wine's `user.reg` starts `name` with the bottle.
pub fn has_run_entry(user_reg: &Path, name: &str) -> bool {
    std::fs::read(user_reg).is_ok_and(|t| !run_entry_lines(&t, name).is_empty())
}

/// Take `name` out of the Run list in Wine's `user.reg`. Only while the
/// bottle is stopped: a running wineserver writes its own copy back.
pub fn remove_run_entry(user_reg: &Path, name: &str) -> std::io::Result<bool> {
    let text = std::fs::read(user_reg)?;
    let drop = run_entry_lines(&text, name);
    if drop.is_empty() {
        return Ok(false);
    }
    let mut out = Vec::with_capacity(text.len());
    let mut pos = 0;
    for r in drop {
        out.extend_from_slice(&text[pos..r.start]);
        pos = r.end;
    }
    out.extend_from_slice(&text[pos..]);
    let tmp = user_reg.with_extension("reg.yutea-tmp");
    std::fs::write(&tmp, out)?;
    std::fs::rename(&tmp, user_reg)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER_REG: &str = "WINE REGISTRY Version 2\n\
[Software\\\\Microsoft\\\\Windows\\\\CurrentVersion\\\\Run] 1733400000\n\
#time=1db47e0c0a1b2c3\n\
\"OneDrive\"=\"C:\\\\od.exe\"\n\
\"Steam\"=\"\\\"C:\\\\Program Files (x86)\\\\Steam\\\\steam.exe\\\" -silent\"\n\
\n\
[Software\\\\Valve\\\\Steam] 1733400000\n\
\"Steam\"=\"keep\"\n";

    #[test]
    fn removes_only_steam_from_run() {
        let dir = std::env::temp_dir().join(format!("yutea-reg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("user.reg");
        std::fs::write(&f, USER_REG).unwrap();
        assert!(has_run_entry(&f, "Steam"));
        assert!(!has_run_entry(&f, "Discord"));
        assert!(remove_run_entry(&f, "Steam").unwrap());
        let after = std::fs::read_to_string(&f).unwrap();
        assert!(!has_run_entry(&f, "Steam"));
        assert!(after.contains("\"OneDrive\"="));
        assert!(after.contains("\"Steam\"=\"keep\""));
        assert_eq!(after.lines().count(), USER_REG.lines().count() - 1);
        assert!(!remove_run_entry(&f, "Steam").unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn turns_off_crash_dialog() {
        let r = reg_file(&BottleConfig::default());
        assert!(r.contains("[HKEY_CURRENT_USER\\Software\\Wine\\WineDbg]\r\n\"ShowCrashDialog\"=dword:00000000"));
    }
}
