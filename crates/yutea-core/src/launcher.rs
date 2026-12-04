//! Launchers: saved commands (a game, Steam, an installer...) and the
//! macOS `.app` shortcuts YUTEA can create for them.

use crate::{
    bottle::Bottle, drives, fsutil, paths, settings::Settings, system::SystemInfo, wine,
};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Child;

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

/// Start a command in a bottle (preparing drives, DLLs and registry first).
pub fn spawn(
    s: &Settings,
    sys: &SystemInfo,
    bottle: &Bottle,
    name: &str,
    command: &str,
    args: &[String],
    workdir: Option<&Path>,
    extra_env: &BTreeMap<String, String>,
) -> Result<Child> {
    if command.trim().is_empty() {
        bail!("Nothing to run: the command is empty");
    }
    wine::apply_settings(s, sys, bottle, false)?;
    let mut ctx = wine::context(s, sys, bottle)?;
    ctx.env.extend(extra_env.iter().map(|(k, v)| (k.clone(), v.clone())));
    let (wargs, default_dir) = wine_args(bottle, command, args);
    let dir = workdir.map(Path::to_path_buf).or(default_dir);
    ctx.spawn(name, wargs, dir.as_deref())
}

pub fn spawn_launcher(s: &Settings, sys: &SystemInfo, bottle: &Bottle, l: &Launcher) -> Result<Child> {
    let args = fsutil::split_args(&l.args);
    let workdir = (!l.workdir.trim().is_empty())
        .then(|| drives::to_unix(bottle, l.workdir.trim()))
        .flatten();
    spawn(s, sys, bottle, &l.name, &l.command, &args, workdir.as_deref(), &l.env)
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
        fsutil::shell_quote(&bottle.config.name),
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
