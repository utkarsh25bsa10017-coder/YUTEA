//! Where YUTEA keeps its files.
//!
//! * App data (bottles, runtimes, components): `~/YUTEA/Data` once everything
//!   has been gathered into one folder (`yutea gather`), otherwise
//!   `~/Library/Application Support/YUTEA`. The `YUTEA_HOME` environment
//!   variable overrides both.
//! * Game library shared with Steam: `~/YUTEA` (mapped as drive X: in bottles).
//! * Copies of Wine, DXVK and DXMT inside the app: `Contents/Resources/Parts`.
//! * Exported launcher apps: `~/Applications/YUTEA Launchers`.

use std::path::{Path, PathBuf};

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

pub fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("YUTEA_HOME") {
        return PathBuf::from(p);
    }
    let gathered = gathered_data_dir();
    if gathered.is_dir() {
        gathered
    } else {
        library_data_dir()
    }
}

/// App data inside the one YUTEA folder.
pub fn gathered_data_dir() -> PathBuf {
    default_library_dir().join("Data")
}

/// App data in the Mac's Library folder.
pub fn library_data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| home().join(".local/share"))
        .join("YUTEA")
}

/// `path` with its start `from` replaced by `to`, if that's where it is.
pub fn rebase(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    (from != to).then(|| path.strip_prefix(from).ok().map(|rest| to.join(rest)))?
}

/// The app's own copy of a release file, so setup and repairs work without
/// the internet, and even if the release disappears from GitHub.
pub fn bundled_part(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().and_then(std::fs::canonicalize).ok()?;
    let file = exe.parent()?.parent()?.join("Resources/Parts").join(name);
    file.is_file().then_some(file)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebases_only_what_is_inside() {
        let (old, new) = (Path::new("/u/Library/YUTEA"), Path::new("/u/YUTEA/Data"));
        assert_eq!(
            rebase(Path::new("/u/Library/YUTEA/Components/dxmt"), old, new),
            Some(PathBuf::from("/u/YUTEA/Data/Components/dxmt"))
        );
        assert_eq!(rebase(Path::new("/Applications/Wine.app"), old, new), None);
        assert_eq!(rebase(Path::new("/u/Library/YUTEA/Components"), old, old), None);
    }
}
