//! Steam inside a bottle, and Steam libraries on the Mac's own disk.

use crate::{bottle::Bottle, drives, launcher::Launcher, paths, settings::Settings, system::SystemInfo, wine};
use crate::wine::WineCtx;
use anyhow::{bail, Context, Result};
use std::path::PathBuf;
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

// ---- Starting and stopping Steam -------------------------------------------
//
// Steam's window is drawn by steamwebhelper (Chromium). On the Mac it only
// drew the sign-in screen when Steam ran on plain Wine with two software
// drawing options and nothing else ("test A"). Games started from Steam run
// on Steam's Wine, though, so a game needs Steam on the bottle's graphics
// runtime (DXMT, D3DMetal...). YUTEA therefore starts Steam one of two ways
// and restarts it when the other way is needed.

/// How YUTEA starts Steam in a bottle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SteamMode {
    /// Steam's own window (sign in, store, library, downloads): plain Wine,
    /// software drawing, no game settings.
    Window,
    /// Steam started to launch a game (`-applaunch`, `steam://...`): the
    /// bottle's graphics runtime and settings, Steam's window hidden.
    Game,
}

impl SteamMode {
    /// The mode for steam.exe started with `args`.
    pub fn for_args(args: &[String]) -> Self {
        let game = args.iter().any(|a| {
            let l = a.trim().to_lowercase();
            l == "-applaunch" || l == "-rungameid" || l.starts_with("steam://")
        });
        if game {
            SteamMode::Game
        } else {
            SteamMode::Window
        }
    }

    fn id(self) -> &'static str {
        match self {
            SteamMode::Window => "window",
            SteamMode::Game => "game",
        }
    }
}

/// The Wine setup Steam is started with in `mode`.
pub fn context(s: &Settings, sys: &SystemInfo, b: &Bottle, mode: SteamMode) -> Result<WineCtx> {
    wine::steam_context(s, sys, b, mode == SteamMode::Game)
}

/// The Wine setup to stop Steam with: the one it was started with, or the
/// window-mode one if that can't be set up any more (stopping works by
/// bottle, whichever Wine runs it).
fn stop_context(s: &Settings, sys: &SystemInfo, b: &Bottle) -> Result<WineCtx> {
    context(s, sys, b, started_mode(b)).or_else(|_| context(s, sys, b, SteamMode::Window))
}

/// File recording how YUTEA last started Steam in this bottle.
fn mode_file(b: &Bottle) -> PathBuf {
    b.state_dir().join("steam-mode")
}

fn mode_signature(mode: SteamMode, ctx: &WineCtx) -> String {
    format!("{}\n{}\n", mode.id(), ctx.runtime.root.display())
}

/// How YUTEA last started Steam in this bottle (window mode if unknown).
/// Steam has to be stopped with the same Wine it was started with.
fn started_mode(b: &Bottle) -> SteamMode {
    match std::fs::read_to_string(mode_file(b)) {
        Ok(t) if t.lines().next() == Some(SteamMode::Game.id()) => SteamMode::Game,
        _ => SteamMode::Window,
    }
}

/// Forget how Steam was started (it is no longer running).
pub fn clear_mode(b: &Bottle) {
    let _ = std::fs::remove_file(mode_file(b));
}

/// Is any steam.exe running on this Mac? (Wine programs show up under their
/// .exe name.) Cheap; does not tell which bottle.
pub fn running() -> bool {
    pgrep(r"steam\.exe")
}

/// True if a process other than YUTEA itself matches `pattern` (`yutea run
/// ... steam.exe` has steam.exe in its own command line).
fn pgrep(pattern: &str) -> bool {
    let Ok(out) = std::process::Command::new("pgrep")
        .args(["-i", "-f", pattern])
        .stderr(Stdio::null())
        .output()
    else {
        return false;
    };
    let me = std::process::id();
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .filter_map(|p| p.parse::<u32>().ok())
        .any(|p| p != me)
}

/// Windows programs running in this bottle, lower-cased, from Wine's
/// `tasklist`. None if that could not be run.
fn tasks(ctx: &WineCtx) -> Option<String> {
    let mut child = ctx
        .wine(["tasklist"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out = String::new();
                if let Some(mut so) = child.stdout.take() {
                    use std::io::Read;
                    let _ = so.read_to_string(&mut out);
                }
                let out = out.to_lowercase();
                // A working tasklist always lists at least Wine's own services.
                return (status.success() && out.contains(".exe")).then_some(out);
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(200)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn lists(tasks: &str, exe: &str) -> bool {
    tasks.lines().any(|l| l.trim_start().starts_with(exe))
}

/// Steam in one bottle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SteamState {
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

fn state(ctx: &WineCtx) -> SteamState {
    if let Some(procs) = wine::prefix_processes(&ctx.prefix) {
        let images: Vec<String> = procs.into_iter().map(|p| p.image).collect();
        return state_of(&images);
    }
    // This Mac doesn't show which bottle a process belongs to: ask Wine.
    if !running() && !pgrep(r"steamwebhelper\.exe") {
        return SteamState::Stopped;
    }
    match tasks(ctx) {
        Some(t) if lists(&t, "steam.exe") || lists(&t, "steamwebhelper.exe") => SteamState::Running,
        Some(_) => SteamState::Stopped,
        // Can't tell which bottle: assume this one.
        None => SteamState::Running,
    }
}

/// Is Steam (or what is left of it) running in this bottle?
fn running_here(ctx: &WineCtx) -> bool {
    state(ctx) != SteamState::Stopped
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

/// Delete Steam's browser cache. A cache left behind by a forced quit
/// (lock files, half-written GPU caches) can leave Steam's window dark.
/// Steam rebuilds it; sign-in is stored elsewhere and is kept.
pub fn clear_web_cache(b: &Bottle) {
    for d in web_cache_dirs(b) {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Get ready to start steam.exe in `mode` and return the Wine setup to start
/// it with:
/// - Steam already running here the same way: the request is handed to it.
/// - Steam running here another way (or started outside YUTEA): it is closed
///   properly first, because the running Steam decides which Wine its window
///   and its games use.
/// - Leftovers of a crashed or force-quit Steam: the bottle is stopped.
/// - Before every fresh start, Steam is taken out of the bottle's startup
///   list and its browser cache is cleared.
pub fn prepare_start(s: &Settings, sys: &SystemInfo, b: &Bottle, mode: SteamMode) -> Result<WineCtx> {
    let ctx = context(s, sys, b, mode)?;
    let want = mode_signature(mode, &ctx);
    match state(&ctx) {
        SteamState::Running => {
            if std::fs::read_to_string(mode_file(b)).ok().as_deref() == Some(want.as_str()) {
                return Ok(ctx);
            }
            shutdown(s, sys, b)?;
        }
        SteamState::Leftovers => {
            ctx.kill_all()?;
            clear_mode(b);
        }
        SteamState::Stopped => {}
    }
    ctx.remove_autostart(AUTOSTART);
    clear_web_cache(b);
    std::fs::create_dir_all(b.state_dir())?;
    std::fs::write(mode_file(b), want)?;
    Ok(ctx)
}

/// Close Steam in this bottle the way Steam closes itself (`-shutdown`), so it
/// saves its state and doesn't leave a broken cache. If it hasn't closed after
/// 30 seconds, or only leftovers of a crashed Steam are running, every
/// program in the bottle is stopped. Steam is also taken out of the bottle's
/// startup list, so it doesn't come back by itself.
pub fn shutdown(s: &Settings, sys: &SystemInfo, b: &Bottle) -> Result<()> {
    let ctx = stop_context(s, sys, b)?;
    if !is_installed(b) {
        clear_mode(b);
        return Ok(());
    }
    match state(&ctx) {
        SteamState::Stopped => {
            ctx.remove_autostart(AUTOSTART);
            clear_mode(b);
            return Ok(());
        }
        SteamState::Leftovers => {
            ctx.kill_all()?;
            ctx.remove_autostart(AUTOSTART);
            clear_mode(b);
            return Ok(());
        }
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
        std::thread::sleep(Duration::from_secs(2));
        if let Some(c) = asker.as_mut() {
            if !matches!(c.try_wait(), Ok(None)) {
                asker = None;
            }
        }
        if asker.is_none() && !running_here(&ctx) {
            closed = true;
            break;
        }
    }
    if let Some(mut c) = asker {
        let _ = c.kill();
        let _ = c.wait();
    }
    if !closed {
        ctx.kill_all()?;
        ctx.remove_autostart(AUTOSTART);
    }
    clear_mode(b);
    Ok(())
}

/// Stop everything in a bottle: Steam first, properly, then the rest (by
/// force if needed, whichever Wine runs it).
pub fn stop_bottle(s: &Settings, sys: &SystemInfo, b: &Bottle) -> Result<()> {
    let ctx = stop_context(s, sys, b)?;
    if is_installed(b) {
        let _ = shutdown(s, sys, b);
    }
    clear_mode(b);
    ctx.kill_all()?;
    // Everything is stopped now, so the startup list can be edited directly.
    ctx.remove_autostart(AUTOSTART);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn picks_mode_from_args() {
        assert_eq!(SteamMode::for_args(&[]), SteamMode::Window);
        assert_eq!(SteamMode::for_args(&args(&["-cef-disable-gpu"])), SteamMode::Window);
        assert_eq!(SteamMode::for_args(&args(&["-applaunch", "271590"])), SteamMode::Game);
        assert_eq!(SteamMode::for_args(&args(&["steam://rungameid/271590"])), SteamMode::Game);
    }

    #[test]
    fn remembers_started_mode() {
        let dir = std::env::temp_dir().join(format!("yutea-mode-{}", std::process::id()));
        let b = Bottle { dir: dir.clone(), config: Default::default() };
        assert_eq!(started_mode(&b), SteamMode::Window);
        std::fs::create_dir_all(b.state_dir()).unwrap();
        std::fs::write(mode_file(&b), "game\n/rt\n").unwrap();
        assert_eq!(started_mode(&b), SteamMode::Game);
        clear_mode(&b);
        assert_eq!(started_mode(&b), SteamMode::Window);
        let _ = std::fs::remove_dir_all(&dir);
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

    #[test]
    fn reads_tasklist() {
        let t = "image name  pid\nsteam.exe   0000012c\nsteamwebhelper.exe  00000150\n".to_string();
        assert!(lists(&t, "steam.exe"));
        assert!(lists(&t, "steamwebhelper.exe"));
        assert!(!lists("services.exe  0x20\n", "steam.exe"));
    }
}
