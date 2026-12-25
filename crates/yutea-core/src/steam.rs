//! Steam inside a bottle, and Steam libraries on the Mac's own disk.

use crate::{bottle::Bottle, drives, launcher::Launcher, paths, settings::Settings, system::SystemInfo, wine};
use crate::wine::WineCtx;
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

pub const SETUP_URL: &str = "https://cdn.cloudflare.steamstatic.com/client/installer/SteamSetup.exe";
pub const STEAM_EXE: &str = r"C:\Program Files (x86)\Steam\steam.exe";

/// The value Steam adds to the bottle's "run at startup" list ("Run Steam
/// when my computer starts"). Wine runs that list when the bottle boots the
/// Windows way (`wineboot`), which would start Steam hidden on whatever Wine
/// booted it. YUTEA starts Steam itself, so it removes the entry.
pub const AUTOSTART: &str = "Steam";

pub fn steam_dir(b: &Bottle) -> PathBuf {
    b.drive_c().join("Program Files (x86)/Steam")
}

/// Steam's installer writes `Steam.exe`; match any letter case so this also
/// works on case-sensitive disks.
pub fn is_installed(b: &Bottle) -> bool {
    std::fs::read_dir(steam_dir(b)).is_ok_and(|rd| {
        rd.flatten()
            .any(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case("steam.exe"))
    })
}

/// Download SteamSetup.exe, install it silently, and add a Steam launcher.
pub fn install(s: &Settings, sys: &SystemInfo, b: &mut Bottle) -> Result<()> {
    let setup = paths::cache_dir().join("SteamSetup.exe");
    if !setup.exists() {
        std::fs::create_dir_all(paths::cache_dir())?;
        // Same curl as setup: timeout and the Mac's proxy. Download to a
        // temporary name so an interrupted download is never reused.
        let part = paths::cache_dir().join("SteamSetup.exe.part");
        let mut cmd = crate::setup::curl();
        cmd.args(["-fL", "--retry", "3", "--retry-delay", "2", "-o"]).arg(&part).arg(SETUP_URL);
        if let Err(e) = crate::setup::run_curl(&mut cmd) {
            let _ = std::fs::remove_file(&part);
            return Err(e.context("downloading Steam"));
        }
        std::fs::rename(&part, &setup)?;
    }
    wine::apply_settings(s, sys, b, false)?;
    let ctx = wine::context(s, sys, b)?;
    // Before Steam's first start, which may happen without YUTEA's help.
    install_window_fix(b)?;
    ctx.run_wait("steam-setup", [setup.into_os_string(), "/S".into()])?;
    ctx.wait_idle();
    ctx.remove_autostart(AUTOSTART);
    if !is_installed(b) {
        bail!("Steam's installer finished but steam.exe is missing. Check the bottle's logs.");
    }
    if !b.config.launchers.iter().any(|l| l.command.eq_ignore_ascii_case(STEAM_EXE) && l.args.is_empty()) {
        b.config.launchers.insert(0, Launcher::new("Steam", STEAM_EXE, ""));
        b.save()?;
    }
    Ok(())
}

/// Add `<letter>:\SteamLibrary` to Steam's library list so it shows up under
/// Settings > Storage. Steam must be closed. Returns the Mac folder used.
pub fn register_library(b: &Bottle, letter: char) -> Result<PathBuf> {
    if !is_installed(b) {
        bail!("Install Steam in this bottle first");
    }
    drives::apply(b)?;
    let letter = letter.to_ascii_uppercase();
    let win_path = format!("{letter}:\\SteamLibrary");
    let unix = drives::to_unix(b, &win_path).context("that drive is not mapped")?;
    std::fs::create_dir_all(unix.join("steamapps"))?;

    let vdf_path = steam_dir(b).join("steamapps/libraryfolders.vdf");
    let mut text = std::fs::read_to_string(&vdf_path).unwrap_or_else(|_| {
        "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"label\"\t\t\"\"\n\t\t\"contentid\"\t\t\"0\"\n\t\t\"totalsize\"\t\t\"0\"\n\t\t\"apps\"\n\t\t{\n\t\t}\n\t}\n}\n".to_string()
    });
    let escaped = win_path.replace('\\', "\\\\");
    if text.to_lowercase().contains(&escaped.to_lowercase()) {
        return Ok(unix);
    }
    let next = text
        .lines()
        .filter_map(|l| {
            let t = l.trim();
            (l.starts_with('\t') && !l.starts_with("\t\t") && t.starts_with('"') && t.ends_with('"'))
                .then(|| t.trim_matches('"').parse::<u32>().ok())
                .flatten()
        })
        .max()
        .map_or(1, |n| n + 1);
    let entry = format!(
        "\t\"{next}\"\n\t{{\n\t\t\"path\"\t\t\"{escaped}\"\n\t\t\"label\"\t\t\"YUTEA\"\n\t\t\"contentid\"\t\t\"0\"\n\t\t\"totalsize\"\t\t\"0\"\n\t\t\"apps\"\n\t\t{{\n\t\t}}\n\t}}\n"
    );
    let close = text.rfind('}').context("libraryfolders.vdf is malformed")?;
    text.insert_str(close, &entry);
    std::fs::create_dir_all(vdf_path.parent().unwrap())?;
    std::fs::write(&vdf_path, text)?;
    Ok(unix)
}

// ---- Steam's window ---------------------------------------------------------

/// Stand-in for version.dll that makes Steam's window draw on the Mac (source
/// and explanation: tools/steam-window-fix). It goes next to
/// steamwebhelper.exe, the program that draws Steam's window. It is not one
/// of Steam's own files, so Steam's file check and updates leave it alone.
const WINDOW_FIX: &[u8] = include_bytes!("../../../tools/steam-window-fix/version.dll");

/// Put the window fix in place. Also done before Steam has downloaded the
/// rest of itself: the first window it opens after that needs the fix too.
pub fn install_window_fix(b: &Bottle) -> Result<()> {
    let cef = steam_dir(b).join("bin/cef");
    let dirs = [
        // The 64-bit builds of Steam's browser: Windows 10+ and Windows 7/8.
        cef.join("cef.win64"),
        cef.join("cef.win7x64"),
        // The sign-in page of Rockstar's launcher (GTA V, RDR2). Steam
        // installs it on the first Play, right before that page opens.
        b.drive_c().join("Program Files/Rockstar Games/Social Club"),
    ];
    for dir in dirs {
        let dll = dir.join("version.dll");
        if std::fs::read(&dll).is_ok_and(|d| d == WINDOW_FIX) {
            continue;
        }
        std::fs::create_dir_all(&dir)?;
        let _ = std::fs::remove_file(&dll);
        std::fs::write(&dll, WINDOW_FIX).with_context(|| format!("writing {}", dll.display()))?;
    }
    Ok(())
}

// ---- Starting and stopping Steam --------------------------------------------
//
// Games started by Steam run on the Wine Steam runs on, so Steam always gets
// the bottle's graphics runtime (DXMT...) and settings. Games then work from
// YUTEA's cards and from Steam's own Play button.

/// Was steam.exe asked to start a game (`-applaunch`, `steam://...`)?
pub fn starts_game(args: &[String]) -> bool {
    args.iter().any(|a| {
        let l = a.trim().to_lowercase();
        l == "-applaunch" || l == "-rungameid" || l.starts_with("steam://")
    })
}

/// File recording the Wine and settings Steam was last started with here.
fn started_file(b: &Bottle) -> PathBuf {
    b.state_dir().join("steam-started")
}

fn signature(ctx: &WineCtx) -> String {
    let mut out = format!("{}\n", ctx.runtime.root.display());
    for (k, v) in &ctx.env {
        out.push_str(&format!("{k}={v}\n"));
    }
    out
}

/// Forget how Steam was started (it is no longer running).
pub fn clear_started(b: &Bottle) {
    let _ = std::fs::remove_file(started_file(b));
    // Written by older versions.
    let _ = std::fs::remove_file(b.state_dir().join("steam-mode"));
}

/// Steam in one bottle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SteamState {
    Stopped,
    Running,
    /// Pieces of a Steam that crashed or was force-quit: its window helper
    /// without steam.exe, or a program held by Wine's crash handler. A new
    /// Steam would hand over to them and show a black window, and
    /// `steam.exe -shutdown` would start a new Steam instead of closing one.
    Leftovers,
}

fn state_of(images: &[String]) -> SteamState {
    let has = |exe: &str| images.iter().any(|i| i == exe);
    if has("winedbg.exe") || (!has("steam.exe") && (has("steamwebhelper.exe") || has("steamerrorreporter.exe"))) {
        SteamState::Leftovers
    } else if has("steam.exe") {
        SteamState::Running
    } else {
        SteamState::Stopped
    }
}

fn images(prefix: &Path) -> Vec<String> {
    wine::prefix_processes(prefix)
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.image)
        .collect()
}

/// What Steam is doing in the bottle at `prefix`.
pub fn state(prefix: &Path) -> SteamState {
    state_of(&images(prefix))
}

/// Windows' and Steam's own background programs.
const BACKGROUND: [&str; 21] = [
    "", "services.exe", "winedevice.exe", "plugplay.exe", "svchost.exe", "explorer.exe", "rpcss.exe",
    "lsass.exe", "conhost.exe", "start.exe", "tabtip.exe", "rundll32.exe", "wineboot.exe", "spoolsv.exe",
    "steam.exe", "steamwebhelper.exe", "steamservice.exe", "steamerrorreporter.exe", "gameoverlayui.exe",
    "gameoverlayui64.exe", "winedbg.exe",
];

/// A game or other program (not Steam itself) that is running.
fn other_program(images: &[String]) -> Option<&String> {
    images.iter().find(|i| !BACKGROUND.contains(&i.as_str()))
}

/// True once someone has signed in to Steam in this bottle with
/// "Remember me", so Steam can start hidden and sign in by itself.
pub fn signed_in(b: &Bottle) -> bool {
    std::fs::read_to_string(steam_dir(b).join("config/loginusers.vdf")).is_ok_and(|t| remembers_login(&t))
}

/// Does Steam's loginusers.vdf have an account with "Remember me" on?
fn remembers_login(text: &str) -> bool {
    text.lines().any(|l| {
        let t = l.trim().to_lowercase();
        (t.starts_with("\"rememberpassword\"") || t.starts_with("\"allowautologin\"")) && t.ends_with("\"1\"")
    })
}

/// Folders where Steam's built-in browser keeps its cache.
fn web_cache_dirs(b: &Bottle) -> Vec<PathBuf> {
    let mut dirs = vec![steam_dir(b).join("config/htmlcache")];
    if let Ok(rd) = std::fs::read_dir(b.drive_c().join("users")) {
        for e in rd.flatten() {
            dirs.push(e.path().join("AppData/Local/Steam/htmlcache"));
        }
    }
    dirs.into_iter().filter(|d| d.is_dir()).collect()
}

/// Delete Steam's browser cache. A cache left behind by a crash or a forced
/// quit (lock files, half-written files) can leave Steam's window dark. Steam
/// rebuilds it; sign-in is stored elsewhere and is kept.
fn clear_web_cache(b: &Bottle) {
    for d in web_cache_dirs(b) {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Stop everything in the bottle by force and clean up after Steam.
fn force_stop(ctx: &WineCtx, b: &Bottle) -> Result<()> {
    ctx.kill_all()?;
    ctx.remove_autostart(AUTOSTART);
    clear_web_cache(b);
    clear_started(b);
    Ok(())
}

/// Get ready to start steam.exe and return the Wine setup to start it with:
/// - Steam already running here with the same Wine and settings, or a game
///   running: the request is handed to that Steam.
/// - Steam running with other settings (the graphics backend was changed, for
///   example): it is closed properly first, because games use what Steam was
///   started with.
/// - Leftovers of a crashed or force-quit Steam: the bottle is stopped.
pub fn prepare_start(s: &Settings, sys: &SystemInfo, b: &Bottle, extra_env: &BTreeMap<String, String>) -> Result<WineCtx> {
    let mut ctx = wine::context(s, sys, b)?;
    ctx.env.extend(extra_env.iter().map(|(k, v)| (k.clone(), v.clone())));
    let want = signature(&ctx);
    let running = images(&ctx.prefix);
    match state_of(&running) {
        SteamState::Running => {
            let same = std::fs::read_to_string(started_file(b)).ok().as_deref() == Some(want.as_str());
            if same || other_program(&running).is_some() {
                return Ok(ctx);
            }
            shutdown(s, sys, b)?;
        }
        SteamState::Leftovers => force_stop(&ctx, b)?,
        SteamState::Stopped => {}
    }
    install_window_fix(b)?;
    ctx.remove_autostart(AUTOSTART);
    std::fs::create_dir_all(b.state_dir())?;
    std::fs::write(started_file(b), want)?;
    Ok(ctx)
}

/// Close Steam in this bottle the way Steam closes itself (`-shutdown`), so it
/// saves its state. If it hasn't closed after 30 seconds, or only leftovers of
/// a crashed Steam are running, every program in the bottle is stopped. Steam
/// is also taken out of the bottle's startup list, so it doesn't come back by
/// itself.
pub fn shutdown(s: &Settings, sys: &SystemInfo, b: &Bottle) -> Result<()> {
    let ctx = wine::stop_context(s, sys, b)?;
    match state(&ctx.prefix) {
        SteamState::Stopped => {
            ctx.remove_autostart(AUTOSTART);
            clear_started(b);
            return Ok(());
        }
        SteamState::Leftovers => return force_stop(&ctx, b),
        // While Steam runs, the bottle is up, so this can't start anything.
        SteamState::Running => ctx.remove_autostart(AUTOSTART),
    }
    let mut asker = ctx
        .wine([STEAM_EXE, "-shutdown"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut closed = false;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_secs(1));
        if let Some(c) = asker.as_mut() {
            if !matches!(c.try_wait(), Ok(None)) {
                asker = None;
            }
        }
        if asker.is_none() && state(&ctx.prefix) == SteamState::Stopped {
            closed = true;
            break;
        }
    }
    if let Some(mut c) = asker {
        let _ = c.kill();
        let _ = c.wait();
    }
    if !closed {
        return force_stop(&ctx, b);
    }
    clear_started(b);
    Ok(())
}

/// Stop everything in a bottle: Steam first, properly, then the rest (by
/// force if needed, whichever Wine runs it).
pub fn stop_bottle(s: &Settings, sys: &SystemInfo, b: &Bottle) -> Result<()> {
    let ctx = wine::stop_context(s, sys, b)?;
    let _ = shutdown(s, sys, b);
    clear_started(b);
    ctx.kill_all()?;
    // Everything is stopped now, so the startup list can be edited directly.
    ctx.remove_autostart(AUTOSTART);
    Ok(())
}

// ---- Games -------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GameState {
    NotInstalled,
    /// Downloading, updating or paused, with the share done (0 to 1).
    Downloading(f32),
    Installed,
}

/// The Steam app id in a launcher's arguments (`-applaunch 271590`).
pub fn app_id(args: &str) -> Option<u32> {
    let mut it = args.split_whitespace();
    while let Some(a) = it.next() {
        if a.eq_ignore_ascii_case("-applaunch") {
            return it.next()?.parse().ok();
        }
    }
    None
}

/// Is a Steam game installed in this bottle (on C: or a mapped drive)?
pub fn game_state(b: &Bottle, app: u32) -> GameState {
    let mut dirs = vec![steam_dir(b).join("steamapps")];
    for d in b.config.drives.iter().filter(|d| !d.letter.eq_ignore_ascii_case(&'z')) {
        dirs.push(Path::new(&d.path).join("SteamLibrary/steamapps"));
        dirs.push(Path::new(&d.path).join("steamapps"));
    }
    dirs.iter()
        .find_map(|d| std::fs::read_to_string(d.join(format!("appmanifest_{app}.acf"))).ok())
        .map_or(GameState::NotInstalled, |t| manifest_state(&t))
}

fn manifest_state(text: &str) -> GameState {
    let num = |key: &str| -> Option<u64> {
        text.lines().find_map(|l| {
            let mut parts = l.split('"').filter(|p| !p.trim().is_empty());
            (parts.next()?.eq_ignore_ascii_case(key)).then(|| parts.next()?.parse().ok())?
        })
    };
    // Bit 4: fully installed. Other bits: updates and running state.
    if num("StateFlags").unwrap_or(0) & 4 != 0 {
        return GameState::Installed;
    }
    let (done, total) = (num("BytesDownloaded").unwrap_or(0), num("BytesToDownload").unwrap_or(0));
    GameState::Downloading(if total == 0 { 0.0 } else { (done as f32 / total as f32).min(1.0) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn tells_game_launches() {
        assert!(!starts_game(&[]));
        assert!(!starts_game(&args(&["-cef-disable-gpu"])));
        assert!(starts_game(&args(&["-applaunch", "271590"])));
        assert!(starts_game(&args(&["steam://rungameid/271590"])));
        assert_eq!(app_id("-applaunch 271590 -nobattleye"), Some(271590));
        assert_eq!(app_id("-silent"), None);
    }

    #[test]
    fn installs_window_fix() {
        let dir = std::env::temp_dir().join(format!("yutea-fix-{}", std::process::id()));
        let b = Bottle { dir: dir.clone(), config: Default::default() };
        install_window_fix(&b).unwrap();
        let dll = steam_dir(&b).join("bin/cef/cef.win64/version.dll");
        assert_eq!(std::fs::read(&dll).unwrap(), WINDOW_FIX);
        std::fs::write(&dll, b"old").unwrap();
        install_window_fix(&b).unwrap();
        assert_eq!(std::fs::read(&dll).unwrap(), WINDOW_FIX);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_game_manifest() {
        let m = |f: u32, d: u64, t: u64| {
            format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"271590\"\n\t\"StateFlags\"\t\t\"{f}\"\n\t\"BytesToDownload\"\t\t\"{t}\"\n\t\"BytesDownloaded\"\t\t\"{d}\"\n}}\n")
        };
        assert_eq!(manifest_state(&m(4, 0, 0)), GameState::Installed);
        assert_eq!(manifest_state(&m(6, 0, 10)), GameState::Installed);
        assert_eq!(manifest_state(&m(1026, 25, 100)), GameState::Downloading(0.25));
        assert_eq!(manifest_state(&m(1026, 0, 0)), GameState::Downloading(0.0));
    }

    #[test]
    fn spots_running_games() {
        assert_eq!(other_program(&args(&["", "steam.exe", "steamwebhelper.exe", "services.exe"])), None);
        assert_eq!(other_program(&args(&["steam.exe", "gta5.exe"])).map(String::as_str), Some("gta5.exe"));
    }

    #[test]
    fn reads_remembered_login() {
        let on = "\"users\"\n{\n\t\"7656\"\n\t{\n\t\t\"AccountName\"\t\t\"x\"\n\t\t\"RememberPassword\"\t\t\"1\"\n\t}\n}\n";
        assert!(remembers_login(on));
        assert!(!remembers_login(&on.replace("\"1\"", "\"0\"")));
        assert!(!remembers_login(""));
    }

    #[test]
    fn tells_steam_state() {
        let st = |a: &[&str]| state_of(&args(a));
        assert_eq!(st(&[]), SteamState::Stopped);
        assert_eq!(st(&["", "services.exe", "explorer.exe"]), SteamState::Stopped);
        assert_eq!(st(&["steam.exe", "steamwebhelper.exe"]), SteamState::Running);
        assert_eq!(st(&["steamwebhelper.exe", "explorer.exe"]), SteamState::Leftovers);
        assert_eq!(st(&["steam.exe", "winedbg.exe"]), SteamState::Leftovers);
        assert_eq!(st(&["gta5.exe", "winedbg.exe"]), SteamState::Leftovers);
    }
}
