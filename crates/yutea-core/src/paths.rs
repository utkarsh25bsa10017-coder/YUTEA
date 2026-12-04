//! Where YUTEA keeps its files.
//!
//! * App data (bottles, runtimes, components): `~/Library/Application Support/YUTEA`
//!   (override with the `YUTEA_HOME` environment variable).
//! * Game library shared with Steam: `~/YUTEA` (mapped as drive X: in bottles).
//! * Exported launcher apps: `~/Applications/YUTEA Launchers`.

use std::path::PathBuf;

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

pub fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("YUTEA_HOME") {
        return PathBuf::from(p);
    }
    dirs::data_dir()
        .unwrap_or_else(|| home().join(".local/share"))
        .join("YUTEA")
}

pub fn bottles_dir() -> PathBuf {
    data_dir().join("Bottles")
}

pub fn runtimes_dir() -> PathBuf {
    data_dir().join("Runtimes")
}

pub fn components_dir() -> PathBuf {
    data_dir().join("Components")
}

pub fn cache_dir() -> PathBuf {
    data_dir().join("Cache")
}

pub fn settings_file() -> PathBuf {
    data_dir().join("settings.toml")
}

/// The local Mac folder games are downloaded into (drive X: inside bottles).
pub fn default_library_dir() -> PathBuf {
    home().join("YUTEA")
}

pub fn launcher_apps_dir() -> PathBuf {
    home().join("Applications").join("YUTEA Launchers")
}

pub fn ensure_dirs() -> std::io::Result<()> {
    for d in [bottles_dir(), runtimes_dir(), components_dir(), cache_dir()] {
        std::fs::create_dir_all(d)?;
    }
    Ok(())
}
