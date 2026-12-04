//! Steam inside a bottle, and Steam libraries on the Mac's own disk.

use crate::{bottle::Bottle, drives, launcher::Launcher, paths, settings::Settings, system::SystemInfo, wine};
use anyhow::{bail, Context, Result};
use std::path::PathBuf;
use std::process::Command;

pub const SETUP_URL: &str = "https://cdn.cloudflare.steamstatic.com/client/installer/SteamSetup.exe";
pub const STEAM_EXE: &str = r"C:\Program Files (x86)\Steam\steam.exe";

pub fn steam_dir(b: &Bottle) -> PathBuf {
    b.drive_c().join("Program Files (x86)/Steam")
}

pub fn is_installed(b: &Bottle) -> bool {
    steam_dir(b).join("steam.exe").exists()
}

/// Download SteamSetup.exe, install it silently, and add a Steam launcher.
pub fn install(s: &Settings, sys: &SystemInfo, b: &mut Bottle) -> Result<()> {
    let setup = paths::cache_dir().join("SteamSetup.exe");
    if !setup.exists() {
        std::fs::create_dir_all(paths::cache_dir())?;
        let status = Command::new("curl")
            .args(["-fL", "--retry", "3", "-o"])
            .arg(&setup)
            .arg(SETUP_URL)
            .status()
            .context("could not run curl")?;
        if !status.success() {
            let _ = std::fs::remove_file(&setup);
            bail!("Downloading Steam failed. Check your internet connection.");
        }
    }
    wine::apply_settings(s, sys, b, false)?;
    let ctx = wine::context(s, sys, b)?;
    ctx.run_wait("steam-setup", [setup.into_os_string(), "/S".into()])?;
    ctx.wait_idle();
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
