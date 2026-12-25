//! The pieces YUTEA runs on top of: Wine, D3DMetal (GPTK), DXVK and DXMT.
//!
//! None of them are in YUTEA's source. An app built with `parts/` carries its
//! own copies; otherwise setup downloads them, or the user points YUTEA at them
//! (or imports a copy into YUTEA's data folder).

use crate::{fsutil, paths, settings::Settings};
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Component {
    Wine,
    Gptk,
    Dxvk,
    Dxmt,
}

impl Component {
    pub const ALL: [Component; 4] = [
        Component::Wine,
        Component::Gptk,
        Component::Dxvk,
        Component::Dxmt,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Component::Wine => "Wine runtime",
            Component::Gptk => "D3DMetal (Game Porting Toolkit)",
            Component::Dxvk => "DXVK for macOS",
            Component::Dxmt => "DXMT",
        }
    }

    pub fn dir_name(self) -> &'static str {
        match self {
            Component::Wine => "wine",
            Component::Gptk => "gptk",
            Component::Dxvk => "dxvk",
            Component::Dxmt => "dxmt",
        }
    }

    pub fn how_to_get(self) -> &'static str {
        match self {
            Component::Wine => {
                "Install Wine in Terminal, then press Auto-detect:\n  brew install --cask gcenx/wine/wine-staging\nOr press Choose folder… and pick the Wine .app."
            }
            Component::Gptk => {
                "Optional: only DirectX 12 games (GTA V Enhanced, RDR2) use it. GTA V Legacy uses DXMT instead. With a Wine that supports it, download \"Game Porting Toolkit\" from developer.apple.com/games (free Apple ID), open the .dmg, then press Auto-detect."
            }
            Component::Dxvk => {
                "Download a release from github.com/Gcenx/DXVK-macOS (the file WITHOUT \"builtin\" in its name), extract it, and import the folder that contains x64/ and x32/."
            }
            Component::Dxmt => {
                "Download a release from github.com/3Shain/dxmt, extract it, and import the folder that contains x86_64-windows/ and x86_64-unix/."
            }
        }
    }

    pub fn path(self, s: &Settings) -> Option<&PathBuf> {
        match self {
            Component::Wine => s.wine_root.as_ref(),
            Component::Gptk => s.gptk_dir.as_ref(),
            Component::Dxvk => s.dxvk_dir.as_ref(),
            Component::Dxmt => s.dxmt_dir.as_ref(),
        }
    }

    pub fn set_path(self, s: &mut Settings, p: Option<PathBuf>) {
        match self {
            Component::Wine => s.wine_root = p,
            Component::Gptk => s.gptk_dir = p,
            Component::Dxvk => s.dxvk_dir = p,
            Component::Dxmt => s.dxmt_dir = p,
        }
    }
}

pub fn is_valid(kind: Component, dir: &Path) -> bool {
    match kind {
        Component::Wine => {
            dir.join("bin/wine").exists() || dir.join("bin/wine64").exists()
        }
        // Every GPTK redist (and Gcenx's Game Porting Toolkit Wine) has this.
        // Don't accept d3d12.dll alone: stock Wine ships one too.
        Component::Gptk => dir.join("lib/external/D3DMetal.framework").exists(),
        Component::Dxvk => dir.join("x64").is_dir(),
        Component::Dxmt => {
            dir.join("x86_64-windows").is_dir()
                && dir.join("x86_64-unix/winemetal.so").exists()
        }
    }
}

pub fn ok(kind: Component, s: &Settings) -> bool {
    kind.path(s).is_some_and(|p| is_valid(kind, p))
}

/// DXMT before 0.81 stops any program that draws with Direct2D, such as the
/// Rockstar Games Launcher ("Unable to launch game, please try reinstalling
/// the game"). Those versions log this message just before they do.
const DXMT_NO_DIRECT2D: &[u8] = b"SwapDeviceContextState\0\"SwapDeviceContextState\"\0";

/// Is the DXMT in use too old for Rockstar's launcher?
pub fn dxmt_outdated(s: &Settings) -> bool {
    Component::Dxmt
        .path(s)
        .and_then(|p| std::fs::read(p.join("x86_64-windows/d3d11.dll")).ok())
        .is_some_and(|d| lacks_direct2d(&d))
}

fn lacks_direct2d(d3d11: &[u8]) -> bool {
    d3d11.windows(DXMT_NO_DIRECT2D.len()).any(|w| w == DXMT_NO_DIRECT2D)
}

/// Accept the folder the user picked, or the obvious sub-folder inside it
/// (a mounted GPTK disk image, a Wine.app bundle, a release archive root...).
pub fn normalize(kind: Component, picked: &Path) -> Option<PathBuf> {
    let mut candidates = vec![picked.to_path_buf()];
    match kind {
        Component::Wine => {
            candidates.push(picked.join("Contents/Resources/wine"));
            candidates.push(picked.join("wine"));
        }
        Component::Gptk => candidates.push(picked.join("redist")),
        Component::Dxvk | Component::Dxmt => {}
    }
    // Also look inside sub-folders (extracted archives often add one or two levels).
    let mut level = vec![picked.to_path_buf()];
    for _ in 0..3 {
        let mut next = Vec::new();
        for dir in &level {
            if let Ok(rd) = std::fs::read_dir(dir) {
                next.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
            }
        }
        candidates.extend(next.iter().cloned());
        level = next;
    }
    candidates.into_iter().find(|c| is_valid(kind, c))
}

/// Copy a component into YUTEA's own data folder so it keeps working after
/// the download or disk image is removed.
pub fn import(kind: Component, picked: &Path) -> Result<PathBuf> {
    let Some(src) = normalize(kind, picked) else {
        bail!(
            "{} doesn't look like {}.\n{}",
            picked.display(),
            kind.label(),
            kind.how_to_get()
        );
    };
    let dst = paths::components_dir().join(kind.dir_name());
    if dst.exists() {
        std::fs::remove_dir_all(&dst)?;
    }
    fsutil::clone_tree(&src, &dst)?;
    fsutil::strip_quarantine(&dst);
    Ok(dst)
}

/// Find an installed Wine build: any `Wine*.app` in /Applications or
/// ~/Applications (Gcenx's builds), YUTEA's own copy, or a `wine64`/`wine`
/// command on the PATH (Homebrew). The Game Porting Toolkit Wine is never
/// picked automatically: current Steam crashes in it (its bcrypt.dll).
pub fn detect_wine() -> Option<PathBuf> {
    detect_wine_all().into_iter().next()
}

/// Every Wine runtime found, best first (Wine Staging, then the others).
pub fn detect_wine_all() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if is_valid(Component::Wine, &p) && !wine_has_d3dmetal(&p) && !found.contains(&p) {
            found.push(p);
        }
    };

    push(paths::components_dir().join("wine"));
    for apps in [
        PathBuf::from("/Applications"),
        paths::home().join("Applications"),
        paths::components_dir().join("apps"),
    ] {
        let Ok(rd) = std::fs::read_dir(&apps) else { continue };
        let mut bundles: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|e| e == "app")
                    && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                        let n = n.to_lowercase();
                        n.starts_with("wine")
                    })
            })
            .collect();
        // Newest Wine first: Staging, Devel, Crossover, then Stable.
        bundles.sort_by_key(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if n.contains("staging") {
                0
            } else if n.contains("devel") {
                1
            } else if n.contains("crossover") {
                2
            } else {
                3
            }
        });
        for b in bundles {
            push(b.join("Contents/Resources/wine"));
        }
    }

    // Homebrew and other installs that put `wine64`/`wine` on the PATH.
    let mut dirs: Vec<PathBuf> = vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ];
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    for dir in dirs {
        for exe in ["wine64", "wine"] {
            let Ok(real) = std::fs::canonicalize(dir.join(exe)) else { continue };
            // .../<root>/bin/wine64 -> <root>
            if let Some(root) = real.parent().and_then(|bin| bin.parent()) {
                push(root.to_path_buf());
            }
        }
    }
    found
}

/// True if this Wine install has D3DMetal built in (Gcenx's Game Porting
/// Toolkit Wine does). Then it needs no separate GPTK copy.
pub fn wine_has_d3dmetal(wine_root: &Path) -> bool {
    is_valid(Component::Wine, wine_root) && is_valid(Component::Gptk, wine_root)
}

/// Find D3DMetal: built into the Wine YUTEA uses, or on a mounted
/// Game Porting Toolkit disk image.
pub fn detect_gptk(s: &Settings) -> Option<PathBuf> {
    s.wine_root
        .clone()
        .filter(|w| wine_has_d3dmetal(w))
        .or_else(detect_gptk_volume)
}

/// Find a mounted Game Porting Toolkit disk image.
pub fn detect_gptk_volume() -> Option<PathBuf> {
    let vols = std::fs::read_dir("/Volumes").ok()?;
    vols.flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                let n = n.to_lowercase();
                n.starts_with("evaluation environment for windows games")
                    || n.contains("porting toolkit")
                    || n.contains("gptk")
            })
        })
        .find_map(|p| normalize(Component::Gptk, &p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_dxmt_without_direct2d() {
        assert!(lacks_direct2d(b"x\0SwapDeviceContextState\0\"SwapDeviceContextState\"\0Upda"));
        // 0.81 only has the function's own name.
        assert!(!lacks_direct2d(b"ImmediateContext22SwapDeviceContextStateEP22ID3D"));
    }
}
