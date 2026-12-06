//! Wine runtimes.
//!
//! The base runtime is the Wine build the user installed. D3DMetal and DXMT
//! need extra files inside Wine's own `lib/` folder, so YUTEA keeps a private
//! clone per backend in `Runtimes/<backend>` (APFS clones: no extra space)
//! and leaves the user's install untouched.

use crate::{backend::Backend, components::Component, fsutil, paths, settings::Settings};
use anyhow::{anyhow, bail, Result};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static BUILD_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug)]
pub struct Runtime {
    pub root: PathBuf,
}

impl Runtime {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn wine(&self) -> PathBuf {
        let w64 = self.root.join("bin/wine64");
        if w64.exists() {
            w64
        } else {
            self.root.join("bin/wine")
        }
    }

    pub fn wineserver(&self) -> PathBuf {
        self.root.join("bin/wineserver")
    }

    pub fn is_valid(&self) -> bool {
        crate::components::is_valid(Component::Wine, &self.root)
    }
}

/// The runtime a bottle should use for `backend`, building it if needed.
pub fn for_backend(s: &Settings, backend: Backend) -> Result<Runtime> {
    let base = s
        .wine_root
        .clone()
        .ok_or_else(|| anyhow!("No Wine runtime is set up. Open Components and set one up first."))?;
    if !Runtime::new(base.clone()).is_valid() {
        bail!("The Wine runtime at {} is missing bin/wine.", base.display());
    }
    match backend {
        Backend::D3DMetal => {
            let gptk = s.gptk_dir.clone().ok_or_else(|| anyhow!("Game Porting Toolkit is not set up"))?;
            // Game Porting Toolkit Wine: D3DMetal is already inside it.
            if gptk == base {
                return Ok(Runtime::new(base));
            }
            variant(&base, "d3dmetal", &gptk, |dst, src| {
                fsutil::merge_tree(&src.join("lib"), &dst.join("lib"))
            })
        }
        Backend::Dxmt => {
            let dxmt = s.dxmt_dir.clone().ok_or_else(|| anyhow!("DXMT is not set up"))?;
            variant(&base, "dxmt", &dxmt, |dst, src| {
                // DXMT replaces Wine's own d3d10/d3d11/dxgi, so its files go
                // into this private Wine copy's lib/wine folders.
                let lib = dst.join("lib/wine");
                for arch in ["x86_64-unix", "x86_64-windows", "i386-unix", "i386-windows"] {
                    let from = src.join(arch);
                    if from.is_dir() {
                        fsutil::merge_tree(&from, &lib.join(arch))?;
                    }
                }
                Ok(())
            })
        }
        _ => Ok(Runtime::new(base)),
    }
}

fn variant(
    base: &Path,
    name: &str,
    src: &Path,
    overlay: impl FnOnce(&Path, &Path) -> Result<()>,
) -> Result<Runtime> {
    let _guard = BUILD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = paths::runtimes_dir().join(name);
    let stamp = dir.join(".yutea-variant");
    // The base's wineserver identifies its Wine build: Steam's window runs on
    // the base and games on this copy in the same bottle, so both must be the
    // same build. A replaced base (same folder, new Wine) rebuilds the copy.
    let server = std::fs::metadata(base.join("bin/wineserver"));
    let build = server
        .as_ref()
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let size = server.map_or(0, |m| m.len());
    let want = format!(
        "base={}\nsrc={}\nwineserver={build}:{size}\n",
        base.display(),
        src.display()
    );
    if std::fs::read_to_string(&stamp).ok().as_deref() == Some(want.as_str())
        && Runtime::new(dir.clone()).is_valid()
    {
        match_inf_date(base, &dir);
        return Ok(Runtime::new(dir));
    }
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    fsutil::clone_tree(base, &dir)?;
    overlay(&dir, src)?;
    fsutil::strip_quarantine(&dir);
    match_inf_date(base, &dir);
    std::fs::write(stamp, want)?;
    Ok(Runtime::new(dir))
}

/// Wine re-runs its slow "updating the Wine configuration" step whenever
/// wine.inf's date differs from the one the bottle was last updated with.
/// Steam's window runs on the base Wine and games on this copy, in the same
/// bottle, so the copy's wine.inf must carry the base's date.
fn match_inf_date(base: &Path, dir: &Path) {
    const INF: &str = "share/wine/wine.inf";
    let Ok(date) = std::fs::metadata(base.join(INF)).and_then(|m| m.modified()) else {
        return;
    };
    let copy = dir.join(INF);
    if std::fs::metadata(&copy).and_then(|m| m.modified()).ok() == Some(date) {
        return;
    }
    if let Ok(f) = std::fs::File::options().write(true).open(&copy) {
        let _ = f.set_modified(date);
    }
}

/// Delete the per-backend clones; they are rebuilt on next launch.
pub fn reset_variants() -> Result<()> {
    let dir = paths::runtimes_dir();
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(dir)?;
    Ok(())
}
