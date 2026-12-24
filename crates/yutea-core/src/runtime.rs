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

/// Gives DXMT the window functions that only CrossOver-style Wine builds have
/// (source: tools/metal-window).
const METAL_WINDOW_LIB: &[u8] = include_bytes!("../../../tools/metal-window/yuteamd.so");
/// Raise when the way variants are put together changes, so they are rebuilt.
const VARIANT_VERSION: u32 = 2;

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
                add_metal_window(&lib.join("x86_64-unix"))
            })
        }
        _ => Ok(Runtime::new(base)),
    }
}

/// DXMT gets the window it draws into from a table in Wine's Mac driver that
/// most Wine builds don't have. Without it games show nothing ("your Wine has
/// no exported symbols needed by DXMT"). For those builds, add YUTEA's own
/// library with the table and make DXMT load it in place of winemac.so.
fn add_metal_window(unix: &Path) -> Result<()> {
    let has_table = ["winemac.so", "winemac.drv.so"]
        .iter()
        .any(|f| file_contains(&unix.join(f), b"_macdrv_functions\0"));
    if has_table {
        return Ok(());
    }
    let winemetal = unix.join("winemetal.so");
    let patched = replace_once(&std::fs::read(&winemetal)?, b"@rpath/winemac.so\0", b"@rpath/yuteamd.so\0")
        .ok_or_else(|| anyhow!("this DXMT version can't be used with this Wine (unexpected winemetal.so)"))?;
    // New files, not in-place writes: macOS caches code it has already run.
    let lib = unix.join("yuteamd.so");
    let _ = std::fs::remove_file(&lib);
    std::fs::write(lib, METAL_WINDOW_LIB)?;
    std::fs::remove_file(&winemetal)?;
    std::fs::write(&winemetal, patched)?;
    #[cfg(target_os = "macos")]
    if std::process::Command::new("/usr/bin/codesign").args(["-d"]).arg(&winemetal).output().is_ok_and(|o| o.status.success()) {
        // Signed releases need a new signature after the change.
        fsutil::run(std::process::Command::new("/usr/bin/codesign").args(["--force", "-s", "-"]).arg(&winemetal))?;
    }
    Ok(())
}

/// `data` with its only occurrence of `from` replaced by `to` (same length).
fn replace_once(data: &[u8], from: &[u8], to: &[u8]) -> Option<Vec<u8>> {
    debug_assert_eq!(from.len(), to.len());
    let mut hits = data.windows(from.len()).enumerate().filter(|(_, w)| *w == from).map(|(i, _)| i);
    let at = hits.next()?;
    if hits.next().is_some() {
        return None;
    }
    let mut out = data.to_vec();
    out[at..at + to.len()].copy_from_slice(to);
    Some(out)
}

fn file_contains(path: &Path, needle: &[u8]) -> bool {
    std::fs::read(path).is_ok_and(|d| d.windows(needle.len()).any(|w| w == needle))
}

/// What a Wine build can do beyond plain Wine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Features {
    pub msync: bool,
    pub esync: bool,
    /// Has the interface Apple's D3DMetal DLLs call. Removed in Wine 11.
    pub d3dmetal: bool,
}

/// Look up [`Features`] in Wine's own files (remembered per Wine build).
pub fn features(root: &Path) -> Features {
    static CACHE: Mutex<Vec<(PathBuf, Option<std::time::SystemTime>, Features)>> = Mutex::new(Vec::new());
    let ntdll = root.join("lib/wine/x86_64-unix/ntdll.so");
    let date = std::fs::metadata(&ntdll).and_then(|m| m.modified()).ok();
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, _, f)) = cache.iter().find(|(r, d, _)| r == root && *d == date) {
        return *f;
    }
    let f = Features {
        msync: file_contains(&ntdll, b"WINEMSYNC"),
        esync: file_contains(&ntdll, b"WINEESYNC"),
        d3dmetal: file_contains(&root.join("lib/wine/x86_64-windows/ntdll.dll"), b"\0__wine_unix_call\0"),
    };
    cache.retain(|(r, _, _)| r != root);
    cache.push((root.to_path_buf(), date, f));
    f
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
        "base={}\nsrc={}\nwineserver={build}:{size}\nversion={VARIANT_VERSION}\n",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_only_a_single_hit() {
        assert_eq!(replace_once(b"xxabcxx", b"abc", b"def").as_deref(), Some(&b"xxdefxx"[..]));
        assert_eq!(replace_once(b"abc abc", b"abc", b"def"), None);
        assert_eq!(replace_once(b"nothing", b"abc", b"def"), None);
    }

    #[test]
    fn bundled_library_has_the_table() {
        assert!(METAL_WINDOW_LIB.windows(17).any(|w| w == b"_macdrv_functions"));
    }
}
