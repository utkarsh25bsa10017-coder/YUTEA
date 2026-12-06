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

/// Wine setup for Steam.
///
/// `game == true`: Steam is started to launch a game, which inherits Steam's
/// Wine, so it gets the bottle's full setup ([`context`]).
///
/// `game == false`: Steam's own window. That only drew on the Mac with the
/// user's plain Wine (no DXMT/D3DMetal copy) and nothing but WINEPREFIX set,
/// so that is all it gets: Wine's built-in DirectX, no sync tweaks, no HUD,
/// no custom variables.
pub fn steam_context(s: &Settings, sys: &SystemInfo, b: &Bottle, game: bool) -> Result<WineCtx> {
    if game {
        return context(s, sys, b);
    }
    let backend = Backend::WineD3D;
    let runtime = runtime::for_backend(s, backend)?;
    let mut env = BTreeMap::new();
    env.insert("WINEPREFIX".to_string(), b.dir.to_string_lossy().into_owned());
    env.insert("WINEDEBUG".to_string(), debug_channels(b).to_string());
    // Bottles on DXVK keep DXVK's DLLs in system32: use Wine's own instead.
    let overrides: BTreeMap<String, String> = backend.dll_overrides().into_iter().collect();
    env.insert("WINEDLLOVERRIDES".to_string(), join_overrides(&overrides));
    Ok(WineCtx {
        runtime,
        prefix: b.dir.clone(),
        backend,
        env,
        logs: b.logs_dir(),
    })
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

    /// Stop every program running in this bottle.
    pub fn kill_all(&self) -> Result<()> {
        if let Ok(mut m) = KILLED_AT.lock() {
            m.insert(self.prefix.clone(), std::time::Instant::now());
        }
        let _ = self.wineserver(&["-k"]).status()?;
        Ok(())
    }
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
