//! Launchers: saved commands (a game, Steam, an installer...) and the
//! macOS `.app` shortcuts YUTEA can create for them.

use crate::{
    bottle::Bottle,
    drives, fsutil, paths,
    settings::Settings,
    steam::{self, SteamMode},
    system::SystemInfo,
    wine,
};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Launcher {
    pub id: String,
    pub name: String,
    /// Windows path (`C:\...`), Mac path, or a built-in program (`winecfg`).
    pub command: String,
    pub args: String,
    /// Working folder; empty = the program's own folder.
    pub workdir: String,
    pub env: BTreeMap<String, String>,
}

impl Launcher {
    pub fn new(name: &str, command: &str, args: &str) -> Self {
        Self {
            id: new_id(),
            name: name.to_string(),
            command: command.to_string(),
            args: args.to_string(),
            ..Default::default()
        }
    }
}

pub fn new_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{nanos:x}")
}

/// Wine arguments and working folder for a command.
pub fn wine_args(bottle: &Bottle, command: &str, args: &[String]) -> (Vec<OsString>, Option<PathBuf>) {
    let command = command.trim();
    let lower = command.to_lowercase();
    let unix = drives::to_unix(bottle, command);
    let workdir = unix.as_ref().and_then(|p| p.parent().map(Path::to_path_buf));
    let mut out: Vec<OsString> = Vec::new();
    if lower.ends_with(".msi") {
        out.extend(["msiexec".into(), "/i".into(), command.into()]);
    } else if lower.ends_with(".exe") || !command.contains(['\\', '/']) {
        out.push(command.into());
    } else if command.starts_with('/') {
        out.extend(["start".into(), "/wait".into(), "/unix".into(), command.into()]);
    } else {
        out.extend(["start".into(), "/wait".into(), command.into()]);
    }
    out.extend(args.iter().map(OsString::from));
    (out, workdir)
}

/// Steam's window is drawn by steamwebhelper (Chromium). Under Wine on macOS
/// its GPU path crashes or draws nothing. These two options make it draw in
/// software; on the Mac they were the only ones that showed the sign-in
/// screen (more options, such as -cef-disable-d3d11 or turning off the
/// sandbox, are deliberately not added).
pub const STEAM_UI_FLAGS: [&str; 2] = ["-cef-disable-gpu", "-cef-disable-gpu-compositing"];

/// Starts Steam without showing its window, for game launches.
const STEAM_SILENT: &str = "-silent";

/// Exit code Steam uses for "I updated myself, start me again".
pub const STEAM_RESTART_CODE: i32 = 42;

/// True if `command` is Steam's own steam.exe.
pub fn is_steam(command: &str) -> bool {
    let c = command.trim().trim_matches('"').to_lowercase();
    c == "steam.exe" || c.ends_with("\\steam.exe") || c.ends_with("/steam.exe")
}

/// Arguments for a command, with Steam's window fixes added for steam.exe,
/// and `-silent` when Steam is started to launch a game.
fn final_args(command: &str, args: &[String]) -> Vec<String> {
    if !is_steam(command) {
        return args.to_vec();
    }
    let mut add: Vec<&str> = STEAM_UI_FLAGS.to_vec();
    if SteamMode::for_args(args) == SteamMode::Game {
        add.push(STEAM_SILENT);
    }
    let mut out: Vec<String> = add
        .into_iter()
        .filter(|f| !args.iter().any(|a| a.eq_ignore_ascii_case(f)))
        .map(|f| f.to_string())
        .collect();
    out.extend(args.iter().cloned());
    out
}

/// Start steam.exe in a bottle: its window on plain Wine, games on the
/// bottle's graphics runtime (see [`steam::SteamMode`]).
fn spawn_steam(
    s: &Settings,
    sys: &SystemInfo,
    bottle: &Bottle,
    name: &str,
    command: &str,
    args: &[String],
    workdir: Option<&Path>,
    extra_env: &BTreeMap<String, String>,
) -> Result<(Child, PathBuf)> {
    let mode = SteamMode::for_args(args);
    if mode == SteamMode::Game && !steam::signed_in(bottle) {
        // Starting hidden would leave the sign-in screen nowhere to be seen.
        let ctx = steam::prepare_start(s, sys, bottle, SteamMode::Window)?;
        let (wargs, dir) = wine_args(bottle, command, &final_args(command, &[]));
        let _ = ctx.spawn("Steam", wargs, dir.as_deref())?;
        bail!(
            "Sign in to Steam first. Its sign-in window is opening now (it can take a minute): \
             sign in with \"Remember me\" ticked, then click Launch on {name} again."
        );
    }
    let mut ctx = steam::prepare_start(s, sys, bottle, mode)?;
    if mode == SteamMode::Game {
        ctx.env.extend(extra_env.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    let (wargs, default_dir) = wine_args(bottle, command, &final_args(command, args));
    let dir = workdir.map(Path::to_path_buf).or(default_dir);
    ctx.spawn(name, wargs, dir.as_deref())
}

/// Start a command in a bottle (preparing drives, DLLs and registry first).
/// Returns the process and its log file.
pub fn spawn(
    s: &Settings,
    sys: &SystemInfo,
    bottle: &Bottle,
    name: &str,
    command: &str,
    args: &[String],
    workdir: Option<&Path>,
    extra_env: &BTreeMap<String, String>,
) -> Result<(Child, PathBuf)> {
    if command.trim().is_empty() {
        bail!("Nothing to run: the command is empty");
    }
    wine::apply_settings(s, sys, bottle, false)?;
    if is_steam(command) {
        return spawn_steam(s, sys, bottle, name, command, args, workdir, extra_env);
    }
    let mut ctx = wine::context(s, sys, bottle)?;
    ctx.env.extend(extra_env.iter().map(|(k, v)| (k.clone(), v.clone())));
    let (wargs, default_dir) = wine_args(bottle, command, &final_args(command, args));
    let dir = workdir.map(Path::to_path_buf).or(default_dir);
    ctx.spawn(name, wargs, dir.as_deref())
}

/// How a program run through [`run`] ended.
pub struct Finished {
    pub status: ExitStatus,
    pub log: PathBuf,
    /// Steam's process exited but Steam itself is still running (it handed the
    /// request to an already running Steam, or restarted itself).
    pub steam_running: bool,
    /// The program was stopped with Kill All.
    pub killed: bool,
    /// Wine reported a crash ("wine: Unhandled ...") in the program's log.
    pub crashed: bool,
}

impl Finished {
    /// Short text for success, or an error with the end of the log.
    pub fn summary(&self) -> Result<String> {
        if self.killed {
            return Ok("stopped (Kill All)".into());
        }
        if self.crashed {
            bail!(
                "crashed while starting.\nLog: {}\n{}",
                self.log.display(),
                fsutil::tail_lines(&self.log, 25)
            );
        }
        if self.steam_running {
            return Ok("Steam is running. The first start can take a minute before its window appears. \
                        Closing Steam's window only hides it: to quit, use Steam → Exit or Quit on its card."
                .into());
        }
        if self.status.success() {
            return Ok("closed".into());
        }
        let code = match self.status.code() {
            Some(c) => format!("exit code {c}"),
            None => self.status.to_string(),
        };
        bail!(
            "quit with {code}.\nLog: {}\n{}",
            self.log.display(),
            fsutil::tail_lines(&self.log, 25)
        )
    }
}

/// True if Wine wrote a crash report ("wine: Unhandled page fault ...",
/// "wine: Unhandled exception ...") into a program's log.
fn log_shows_crash(log: &Path) -> bool {
    std::fs::read(log).is_ok_and(|b| {
        String::from_utf8_lossy(&b).contains("wine: Unhandled ")
    })
}

/// Run a command and wait for it. When Steam exits with
/// [`STEAM_RESTART_CODE`] after updating itself, start it again.
pub fn run(
    s: &Settings,
    sys: &SystemInfo,
    bottle: &Bottle,
    name: &str,
    command: &str,
    args: &[String],
    workdir: Option<&Path>,
    extra_env: &BTreeMap<String, String>,
) -> Result<Finished> {
    let steam = is_steam(command);
    let mut restarts = 0;
    let started = std::time::Instant::now();
    loop {
        let (mut child, log) = spawn(s, sys, bottle, name, command, args, workdir, extra_env)?;
        let status = child.wait()?;
        let killed = wine::killed_since(&bottle.dir, started);
        if !killed && steam && status.code() == Some(STEAM_RESTART_CODE) && restarts < 3 {
            restarts += 1;
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        // A failed exit with Wine's crash report in the log is a crash, even
        // if some other steam.exe (another bottle, another Wine) is running.
        let crashed = !killed && !status.success() && log_shows_crash(&log);
        // steam.exe often hands over to a restarted or already running Steam
        // and exits (with 0 or an error code) while Steam keeps running.
        let steam_running = !killed && !crashed && steam && {
            // Give a restarted Steam a moment to show up.
            std::thread::sleep(Duration::from_secs(3));
            steam::running()
        };
        if steam && !steam_running {
            steam::clear_mode(bottle);
        }
        return Ok(Finished { status, log, steam_running, killed, crashed });
    }
}

fn launcher_parts(bottle: &Bottle, l: &Launcher) -> (Vec<String>, Option<PathBuf>) {
    let args = fsutil::split_args(&l.args);
    let workdir = (!l.workdir.trim().is_empty())
        .then(|| drives::to_unix(bottle, l.workdir.trim()))
        .flatten();
    (args, workdir)
}

pub fn spawn_launcher(s: &Settings, sys: &SystemInfo, bottle: &Bottle, l: &Launcher) -> Result<(Child, PathBuf)> {
    let (args, workdir) = launcher_parts(bottle, l);
    spawn(s, sys, bottle, &l.name, &l.command, &args, workdir.as_deref(), &l.env)
}

/// Run a saved launcher and wait for it (restarting Steam after updates).
pub fn run_launcher(s: &Settings, sys: &SystemInfo, bottle: &Bottle, l: &Launcher) -> Result<Finished> {
    let (args, workdir) = launcher_parts(bottle, l);
    run(s, sys, bottle, &l.name, &l.command, &args, workdir.as_deref(), &l.env)
}

/// Create `~/Applications/YUTEA Launchers/<name>.app` that starts the launcher
/// through the `yutea` command-line tool.
pub fn export_macos_app(bottle: &Bottle, l: &Launcher, cli: &Path) -> Result<PathBuf> {
    if !cli.exists() {
        bail!(
            "The yutea command-line tool was not found at {}. Build the app with scripts/bundle-macos.sh.",
            cli.display()
        );
    }
    let dir = paths::launcher_apps_dir();
    std::fs::create_dir_all(&dir)?;
    let app = dir.join(format!("{}.app", fsutil::sanitize_name(&l.name)));
    let macos = app.join("Contents/MacOS");
    std::fs::create_dir_all(&macos)?;
    let script = format!(
        "#!/bin/sh\nexec {} launch --bottle {} --launcher {}\n",
        fsutil::shell_quote(&cli.to_string_lossy()),
        fsutil::shell_quote(&bottle.config.id),
        fsutil::shell_quote(&l.id),
    );
    // Use YUTEA's icon (from YUTEA.app/Contents/Resources) for the launcher app.
    let icon = cli
        .parent()
        .and_then(|d| d.parent())
        .map(|contents| contents.join("Resources/AppIcon.icns"))
        .filter(|p| p.exists());
    let icon_key = if let Some(icon) = &icon {
        let res = app.join("Contents/Resources");
        std::fs::create_dir_all(&res)?;
        std::fs::copy(icon, res.join("AppIcon.icns"))?;
        "\n  <key>CFBundleIconFile</key><string>AppIcon</string>"
    } else {
        ""
    };
    let exe = macos.join("launch");
    std::fs::write(&exe, script)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755))?;
    }
    let bundle_id: String = l
        .id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>launch</string>
  <key>CFBundleIdentifier</key><string>app.yutea.launcher.{bundle_id}</string>
  <key>CFBundleName</key><string>{name}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>1.0</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>{icon_key}
</dict>
</plist>
"#,
        name = xml_escape(&l.name)
    );
    std::fs::write(app.join("Contents/Info.plist"), plist)?;
    Ok(app)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_steam() {
        assert!(is_steam(r"C:\Program Files (x86)\Steam\steam.exe"));
        assert!(is_steam(r"C:\Program Files (x86)\Steam\Steam.exe"));
        assert!(is_steam("steam.exe"));
        assert!(!is_steam(r"C:\Program Files (x86)\Steam\steamwebhelper.exe"));
        assert!(!is_steam(r"C:\Games\GTA5.exe"));
    }

    #[test]
    fn adds_steam_flags_once() {
        let args = vec!["-applaunch".to_string(), "271590".to_string(), "-cef-disable-gpu".to_string()];
        let out = final_args(r"C:\Program Files (x86)\Steam\steam.exe", &args);
        assert_eq!(out.iter().filter(|a| *a == "-cef-disable-gpu").count(), 1);
        assert!(out.ends_with(&args));
        assert!(out.contains(&"-cef-disable-gpu-compositing".to_string()));
        assert!(out.contains(&"-silent".to_string()));
        assert!(!out.contains(&"-cef-disable-d3d11".to_string()));
        assert_eq!(final_args("game.exe", &args), args);
    }

    #[test]
    fn steam_window_gets_only_test_a_flags() {
        let out = final_args(r"C:\Program Files (x86)\Steam\steam.exe", &[]);
        assert_eq!(out, vec!["-cef-disable-gpu", "-cef-disable-gpu-compositing"]);
    }
}
