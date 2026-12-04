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
    let want = format!("base={}\nsrc={}\n", base.display(), src.display());
    if std::fs::read_to_string(&stamp).ok().as_deref() == Some(want.as_str())
        && Runtime::new(dir.clone()).is_valid()
    {
        return Ok(Runtime::new(dir));
    }
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    fsutil::clone_tree(base, &dir)?;
    overlay(&dir, src)?;
    fsutil::strip_quarantine(&dir);
    std::fs::write(stamp, want)?;
    Ok(Runtime::new(dir))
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
