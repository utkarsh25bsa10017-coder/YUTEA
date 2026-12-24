//! Running Wine for a bottle with the right runtime and environment.

use crate::{
    backend::{self, Backend},
    bottle::Bottle,
    drives, fsutil, profiles, registry,
    runtime::{self, Runtime},
    settings::Settings,
    system::SystemInfo,
};
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// When Kill All last ran for each bottle, so programs it stopped are not
/// reported as crashes.
static KILLED_AT: std::sync::Mutex<BTreeMap<PathBuf, std::time::Instant>> =
    std::sync::Mutex::new(BTreeMap::new());

/// True if Kill All ran for this bottle after `since`.
pub fn killed_since(prefix: &Path, since: std::time::Instant) -> bool {
    KILLED_AT
        .lock()
        .ok()
        .and_then(|m| m.get(prefix).copied())
        .is_some_and(|t| t >= since)
}

pub struct WineCtx {
    pub runtime: Runtime,
    pub prefix: PathBuf,
    pub backend: Backend,
    pub env: BTreeMap<String, String>,
    logs: PathBuf,
}

/// The backend a bottle will actually use on this Mac.
pub fn effective_backend(s: &Settings, sys: &SystemInfo, b: &Bottle) -> Backend {
    let preferred = b
        .config
        .profile
        .as_deref()
        .and_then(profiles::find)
        .map(|p| p.backend);
    let chosen = b.config.graphics.backend.resolve(preferred, s, sys);
    // A backend that isn't set up (for example D3DMetal after switching away
    // from the Game Porting Toolkit Wine) falls back to what Auto would pick,
    // so programs still start.
    if chosen.availability(s, sys).is_ok() {
        chosen
    } else {
        Backend::Auto.resolve(preferred, s, sys)
    }
}

/// Environment variables Wine is started with for this bottle.
pub fn environment(s: &Settings, sys: &SystemInfo, b: &Bottle, backend: Backend) -> BTreeMap<String, String> {
    let c = &b.config;
    let mut env = BTreeMap::new();
    let mut set = |k: &str, v: &str| {
        env.insert(k.to_string(), v.to_string());
    };
    set("WINEPREFIX", &b.dir.to_string_lossy());
    set("WINEDEBUG", debug_channels(b));
    if c.msync {
        set("WINEMSYNC", "1");
    }
    if c.esync {
        set("WINEESYNC", "1");
    }
    if c.graphics.fps_hud || s.hud_enabled {
        set("MTL_HUD_ENABLED", "1");
    }
    if backend == Backend::Dxvk && !c.graphics.dxvk_hud.trim().is_empty() {
        set("DXVK_HUD", c.graphics.dxvk_hud.trim());
    }
    if c.graphics.advertise_avx && sys.at_least(15, 0) {
        set("ROSETTA_ADVERTISE_AVX", "1");
    }
    if c.graphics.metalfx && backend == Backend::D3DMetal {
        set("D3DM_ENABLE_METALFX", "1");
    }

    let mut overrides: BTreeMap<String, String> = backend.dll_overrides().into_iter().collect();
    for (k, v) in &c.dll_overrides {
        overrides.insert(k.clone(), v.clone());
    }
    set("WINEDLLOVERRIDES", &join_overrides(&overrides));

    for (k, v) in &c.env {
        if !k.trim().is_empty() {
            env.insert(k.trim().to_string(), v.clone());
        }
    }
    env
}

/// WINEDEBUG for a bottle; "-all" keeps logs small.
fn debug_channels(b: &Bottle) -> &str {
    let d = b.config.debug_channels.trim();
    if d.is_empty() {
        "-all"
    } else {
        d
    }
}

fn join_overrides(overrides: &BTreeMap<String, String>) -> String {
    overrides
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(";")
}

pub fn context(s: &Settings, sys: &SystemInfo, b: &Bottle) -> Result<WineCtx> {
    let backend = effective_backend(s, sys, b);
    if let Err(why) = backend.availability(s, sys) {
        bail!("{} can't be used: {why}. Pick another graphics backend in Settings.", backend.label());
    }
    let runtime = runtime::for_backend(s, backend)?;
    Ok(WineCtx {
        runtime,
        prefix: b.dir.clone(),
        backend,
        env: environment(s, sys, b, backend),
        logs: b.logs_dir(),
    })
}

/// A Wine setup for stopping programs. Stopping works by bottle, whichever
/// graphics copy of Wine runs it, so the plain Wine will do when the bottle's
/// own can't be set up.
pub fn stop_context(s: &Settings, sys: &SystemInfo, b: &Bottle) -> Result<WineCtx> {
    context(s, sys, b).or_else(|_| {
        let backend = Backend::WineD3D;
        Ok(WineCtx {
            runtime: runtime::for_backend(s, backend)?,
            prefix: b.dir.clone(),
            backend,
            env: environment(s, sys, b, backend),
            logs: b.logs_dir(),
        })
    })
}

impl WineCtx {
    pub fn wine<I, A>(&self, args: I) -> Command
    where
        I: IntoIterator<Item = A>,
        A: Into<OsString>,
    {
        let mut c = Command::new(self.runtime.wine());
        let args: Vec<OsString> = args.into_iter().map(|a| a.into()).collect();
        c.args(args).envs(&self.env);
        c
    }

    pub fn wineserver(&self, args: &[&str]) -> Command {
        let mut c = Command::new(self.runtime.wineserver());
        c.args(args).envs(&self.env);
        c
    }

    fn log_file(&self, name: &str) -> Result<(File, PathBuf)> {
        std::fs::create_dir_all(&self.logs)?;
        let path = self
            .logs
            .join(format!("{}-{}.log", fsutil::unix_time(), fsutil::sanitize_name(name)));
        Ok((File::create(&path)?, path))
    }

    /// Run a Wine command and wait for it.
    pub fn run_wait<I, A>(&self, name: &str, args: I) -> Result<()>
    where
        I: IntoIterator<Item = A>,
        A: Into<OsString>,
    {
        let (log, path) = self.log_file(name)?;
        let status = self
            .wine(args)
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .status()
            .context("could not start Wine")?;
        if !status.success() {
            bail!("{name} exited with {status}. See log: {}", path.display());
        }
        Ok(())
    }

    /// Start a Wine program in the background, logging its output. Returns the
    /// process and the path of its log file.
    pub fn spawn(&self, name: &str, args: Vec<OsString>, workdir: Option<&Path>) -> Result<(Child, PathBuf)> {
        let (log, path) = self.log_file(name)?;
        let mut cmd = self.wine(args);
        if let Some(dir) = workdir.filter(|d| d.is_dir()) {
            cmd.current_dir(dir);
        }
        let child = cmd
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .spawn()
            .context("could not start Wine")?;
        Ok((child, path))
    }

    /// Wait until every Wine process of this bottle has exited.
    pub fn wait_idle(&self) {
        let _ = self.wineserver(&["-w"]).status();
    }

    /// Stop every program running in this bottle: Wine's own way first, then
    /// by force for anything left (a program frozen by Wine's crash handler,
    /// or one started with another Wine that this wineserver can't reach).
    pub fn kill_all(&self) -> Result<()> {
        if let Ok(mut m) = KILLED_AT.lock() {
            m.insert(self.prefix.clone(), std::time::Instant::now());
        }
        let _ = self.wineserver(&["-k"]).status();
        force_kill_prefix(&self.prefix);
        Ok(())
    }

    /// Remove `name` from the bottle's "run at startup" list, which Wine runs
    /// when the bottle boots the Windows way (`wineboot`).
    pub fn remove_autostart(&self, name: &str) {
        let user_reg = self.prefix.join("user.reg");
        if !registry::has_run_entry(&user_reg, name) {
            return;
        }
        if prefix_running(&self.prefix) {
            // The running wineserver owns the registry and would write the
            // old value back: ask it. (The bottle is already started, so this
            // doesn't start anything.)
            let _ = self
                .wine(["reg", "delete", registry::RUN_KEY, "/v", name, "/f"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        } else {
            let _ = registry::remove_run_entry(&user_reg, name);
        }
    }
}

// ---- Wine processes of a bottle ---------------------------------------------
//
// Every process of a bottle, whichever Wine build runs it, shares memory with
// the bottle's wineserver through a file in the server's folder. That folder
// is named after the bottle folder's device and inode numbers:
// /tmp/.wine-<uid>/server-<dev>-<inode>. (WINEPREFIX in a process's environment
// is no use on the Mac: Wine overwrites it with the Windows command line.)

/// A process running in a bottle.
#[derive(Clone, Debug)]
pub struct WineProc {
    pub pid: u32,
    /// Lower-case Windows program name (`steam.exe`), or "" for Wine's own
    /// helpers (wineserver, preloader).
    pub image: String,
}

/// Name of the wineserver folder of the bottle at `prefix`.
fn server_dir_name(prefix: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(prefix).ok()?;
    Some(format!("server-{:x}-{:x}", m.dev(), m.ino()))
}

/// The processes running in the bottle at `prefix`. None if that can't be
/// told.
pub fn prefix_processes(prefix: &Path) -> Option<Vec<WineProc>> {
    let Some(server) = server_dir_name(prefix) else {
        return Some(Vec::new()); // no bottle folder, nothing running in it
    };
    let me = std::process::id();
    let candidates: Vec<(u32, String)> = all_processes()?
        .into_iter()
        .filter(|(pid, cmd)| *pid != me && !is_yutea(cmd) && looks_like_wine(cmd))
        .collect();
    if candidates.is_empty() {
        return Some(Vec::new());
    }
    let pids: Vec<u32> = candidates.iter().map(|(p, _)| *p).collect();
    let inside = pids_using(&pids, &server)?;
    Some(
        candidates
            .into_iter()
            .filter(|(pid, _)| inside.contains(pid))
            .map(|(pid, cmd)| WineProc { pid, image: image_name(&cmd) })
            .collect(),
    )
}

/// True if anything (wineserver included) runs in the bottle at `prefix`.
/// False if that can't be told.
pub fn prefix_running(prefix: &Path) -> bool {
    prefix_processes(prefix).is_some_and(|p| !p.is_empty())
}

/// SIGKILL whatever still runs in the bottle at `prefix`, after giving
/// `wineserver -k` a moment, and wait for it to be gone.
pub fn force_kill_prefix(prefix: &Path) {
    let gone = |secs: u64| {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        loop {
            match prefix_processes(prefix) {
                Some(p) if !p.is_empty() => {}
                _ => return true,
            }
            if std::time::Instant::now() >= end {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    };
    if gone(3) {
        return;
    }
    if let Some(procs) = prefix_processes(prefix) {
        let pids: Vec<String> = procs.iter().map(|p| p.pid.to_string()).collect();
        if !pids.is_empty() {
            let _ = Command::new("kill")
                .arg("-9")
                .args(&pids)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    gone(5);
}

/// The YUTEA app or command-line tool (never stopped as part of a bottle).
/// Only the program itself is looked at, not its arguments.
fn is_yutea(cmd: &str) -> bool {
    cmd.split_whitespace().next().is_some_and(|exe| {
        let exe = exe.to_lowercase();
        let name = exe.rsplit('/').next().unwrap_or(&exe);
        exe.contains("yutea.app/contents/macos/") || name == "yutea" || name == "yutea-app"
    })
}

/// Could this be a Wine process? (Checked further by [`pids_using`].)
fn looks_like_wine(cmd: &str) -> bool {
    let c = cmd.to_lowercase();
    c.contains(".exe") || c.contains("wine")
}

/// Which of `pids` have a file open or mapped in a folder called `dir`.
#[cfg(target_os = "linux")]
fn pids_using(pids: &[u32], dir: &str) -> Option<Vec<u32>> {
    let needle = format!("/{dir}/");
    Some(
        pids.iter()
            .copied()
            .filter(|p| std::fs::read_to_string(format!("/proc/{p}/maps")).is_ok_and(|m| m.contains(&needle)))
            .collect(),
    )
}

/// Which of `pids` have a file open or mapped in a folder called `dir`.
#[cfg(not(target_os = "linux"))]
fn pids_using(pids: &[u32], dir: &str) -> Option<Vec<u32>> {
    let list = pids.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(",");
    // lsof exits with an error when any of the processes is gone by now, so
    // only its output counts.
    let out = Command::new("/usr/sbin/lsof")
        .args(["-nP", "-w", "-Fpn", "-p", &list])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some(parse_lsof(&String::from_utf8_lossy(&out.stdout), dir))
}

/// Process ids in `lsof -Fpn` output (`p<pid>` lines, each followed by its
/// `n<file>` lines) with a file in a folder called `dir`.
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn parse_lsof(text: &str, dir: &str) -> Vec<u32> {
    let (mid, end) = (format!("/{dir}/"), format!("/{dir}"));
    let mut found = Vec::new();
    let mut pid = None;
    for line in text.lines() {
        if let Some(p) = line.strip_prefix('p') {
            pid = p.parse::<u32>().ok();
        } else if let (Some(file), Some(p)) = (line.strip_prefix('n'), pid) {
            if (file.contains(&mid) || file.ends_with(&end)) && !found.contains(&p) {
                found.push(p);
            }
        }
    }
    found
}

/// The Windows program a Wine process runs: the first `.exe` in its command
/// line (`C:\...\steam.exe -silent` gives `steam.exe`).
pub fn image_name(cmd: &str) -> String {
    let lower = cmd.to_lowercase();
    let Some(end) = lower.find(".exe") else {
        return String::new();
    };
    let head = &lower[..end + 4];
    let start = head.rfind(['\\', '/', '"', '\0']).map_or(0, |i| i + 1);
    head[start..].trim().to_string()
}

/// (pid, command line) of every process.
fn all_processes() -> Option<Vec<(u32, String)>> {
    let out = Command::new("ps")
        .args(["-axww", "-o", "pid=,command="])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some(
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| {
                let (pid, cmd) = l.trim_start().split_once(' ')?;
                Some((pid.parse().ok()?, cmd.trim_start().to_string()))
            })
            .collect(),
    )
}

/// Build the Windows environment for a new bottle and apply its settings.
pub fn init_bottle(s: &Settings, sys: &SystemInfo, b: &Bottle) -> Result<()> {
    let ctx = context(s, sys, b)?;
    ctx.run_wait("wineboot", ["wineboot", "--init"])?;
    ctx.wait_idle();
    apply_settings_with(&ctx, s, b, true)
}

/// Push the bottle's settings into Wine (Windows version, registry, drives, DLLs).
pub fn apply_settings(s: &Settings, sys: &SystemInfo, b: &Bottle, force: bool) -> Result<()> {
    let ctx = context(s, sys, b)?;
    if !b.is_initialized() {
        ctx.run_wait("wineboot", ["wineboot", "--init"])?;
        ctx.wait_idle();
    }
    apply_settings_with(&ctx, s, b, force)
}

fn apply_settings_with(ctx: &WineCtx, s: &Settings, b: &Bottle, force: bool) -> Result<()> {
    drives::apply(b)?;
    backend::prepare_prefix(b, s, ctx.backend)?;
    let state = b.state_dir();
    std::fs::create_dir_all(&state)?;
    let sig_file = state.join("applied-settings");
    let sig = registry::signature(&b.config);
    if !force && std::fs::read_to_string(&sig_file).ok().as_deref() == Some(sig.as_str()) {
        return Ok(());
    }
    ctx.run_wait("winecfg", ["winecfg", "-v", b.config.windows_version.wine_id()])?;
    let temp = b.drive_c().join("windows/temp");
    std::fs::create_dir_all(&temp)?;
    std::fs::write(temp.join("yutea-settings.reg"), registry::reg_file(&b.config))?;
    // No wait_idle() here: it would block until Steam or a running game exits.
    ctx.run_wait("regedit", ["regedit", "/S", r"C:\windows\temp\yutea-settings.reg"])?;
    std::fs::write(sig_file, sig)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_program_name() {
        assert_eq!(image_name(r"C:\Program Files (x86)\Steam\steam.exe -silent"), "steam.exe");
        assert_eq!(
            image_name(r"C:\Program Files (x86)\Steam\bin\cef\cef.win64\steamwebhelper.exe -steampath=C:\Program Files (x86)\Steam\steam.exe"),
            "steamwebhelper.exe"
        );
        assert_eq!(image_name("/usr/lib/wine/wine64 C:\\windows\\system32\\WINEDBG.EXE --auto 32"), "winedbg.exe");
        assert_eq!(image_name("C:\\windows\\system32\\services.exe\0"), "services.exe");
        assert_eq!(image_name("/opt/wine/bin/wineserver"), "");
    }

    #[test]
    fn finds_bottle_processes_in_lsof() {
        let t = "p10\nn/private/tmp/.wine-501/server-100000f-7dc8e4/tmpmap-b1\nn/x\n\
                 p11\nn/private/tmp/.wine-501/server-100000f-7dc8e45/tmpmap-b1\n\
                 p12\nn/private/tmp/.wine-501/server-100000f-7dc8e4\nn/private/tmp/.wine-501/server-100000f-7dc8e4/lock\n\
                 p13\nn/usr/lib/dyld\n";
        assert_eq!(parse_lsof(t, "server-100000f-7dc8e4"), vec![10, 12]);
        assert!(parse_lsof("", "server-1-2").is_empty());
    }

    #[test]
    fn never_stops_yutea() {
        assert!(is_yutea("/Applications/YUTEA.app/Contents/MacOS/yutea launch --bottle x"));
        assert!(is_yutea("/Applications/YUTEA.app/Contents/MacOS/yutea-app"));
        assert!(!is_yutea("C:\\Steam\\steam.exe _=/Applications/YUTEA.app/Contents/MacOS/yutea"));
        assert!(!is_yutea("/Users/u/Library/Application Support/YUTEA/Runtimes/dxmt/bin/wineserver"));
    }
}
