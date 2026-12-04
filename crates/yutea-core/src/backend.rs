//! Graphics backends: how DirectX calls from Windows games reach the Mac GPU.

use crate::{bottle::Bottle, components, components::Component, settings::Settings, system::SystemInfo};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    /// Pick the best available backend (game profile first).
    #[default]
    Auto,
    /// Apple's D3DMetal from the Game Porting Toolkit: DirectX 11 and 12.
    D3DMetal,
    /// DXMT: Metal-native DirectX 10/11.
    Dxmt,
    /// DXVK over MoltenVK: DirectX 9/10/11 via Vulkan.
    Dxvk,
    /// Wine's built-in wined3d (OpenGL). Works everywhere, slowest.
    WineD3D,
}

/// DirectX DLLs that YUTEA swaps in and out of bottles.
pub const MANAGED_DLLS: [&str; 4] = ["d3d9", "d3d10core", "d3d11", "dxgi"];

impl Backend {
    pub const ALL: [Backend; 5] = [
        Backend::Auto,
        Backend::D3DMetal,
        Backend::Dxmt,
        Backend::Dxvk,
        Backend::WineD3D,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Backend::Auto => "Auto",
            Backend::D3DMetal => "D3DMetal",
            Backend::Dxmt => "DXMT",
            Backend::Dxvk => "DXVK",
            Backend::WineD3D => "WineD3D",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Backend::Auto => "Uses the game profile's backend, otherwise the fastest one available on this Mac.",
            Backend::D3DMetal => "Apple's Game Porting Toolkit. DirectX 11 and 12. Best for GTA V and RDR2. Apple Silicon + macOS 14 or newer.",
            Backend::Dxmt => "Metal-native DirectX 10/11. Fast for DX11 games. macOS 14 or newer.",
            Backend::Dxvk => "DirectX 9/10/11 through Vulkan (MoltenVK). Works on Ventura and Intel Macs.",
            Backend::WineD3D => "Wine's own OpenGL renderer. Works everywhere, slowest. No DirectX 12.",
        }
    }

    /// Ok if this backend can run on this Mac with the installed components.
    pub fn availability(self, s: &Settings, sys: &SystemInfo) -> Result<(), String> {
        match self {
            Backend::Auto | Backend::WineD3D => Ok(()),
            Backend::D3DMetal => {
                if !sys.apple_silicon {
                    Err("needs an Apple Silicon Mac".into())
                } else if !sys.at_least(14, 0) {
                    Err("needs macOS 14 Sonoma or newer".into())
                } else if !components::ok(Component::Gptk, s) {
                    Err("Game Porting Toolkit not set up".into())
                } else {
                    Ok(())
                }
            }
            Backend::Dxmt => {
                if !sys.at_least(14, 0) {
                    Err("needs macOS 14 Sonoma or newer".into())
                } else if !components::ok(Component::Dxmt, s) {
                    Err("DXMT not set up".into())
                } else {
                    Ok(())
                }
            }
            Backend::Dxvk => {
                if !components::ok(Component::Dxvk, s) {
                    Err("DXVK not set up".into())
                } else {
                    Ok(())
                }
            }
        }
    }

    /// Turn `Auto` into a concrete backend.
    pub fn resolve(self, preferred: Option<Backend>, s: &Settings, sys: &SystemInfo) -> Backend {
        if self != Backend::Auto {
            return self;
        }
        preferred
            .into_iter()
            .filter(|b| *b != Backend::Auto)
            .chain([Backend::D3DMetal, Backend::Dxmt, Backend::Dxvk])
            .find(|b| b.availability(s, sys).is_ok())
            .unwrap_or(Backend::WineD3D)
    }

    /// DLLs this backend installs into the bottle as native overrides.
    pub fn native_dlls(self) -> &'static [&'static str] {
        match self {
            Backend::Dxvk => &MANAGED_DLLS,
            Backend::Dxmt => &["d3d10core", "d3d11", "dxgi"],
            _ => &[],
        }
    }

    /// WINEDLLOVERRIDES entries for this backend.
    pub fn dll_overrides(self) -> Vec<(String, String)> {
        MANAGED_DLLS
            .iter()
            .map(|d| {
                let mode = if self.native_dlls().contains(d) { "n,b" } else { "b" };
                (d.to_string(), mode.to_string())
            })
            .collect()
    }
}

/// Make sure the bottle's system32/syswow64 hold the right DirectX DLLs for
/// `backend`. Wine's own files are backed up and restored when switching away.
pub fn prepare_prefix(bottle: &Bottle, s: &Settings, backend: Backend) -> Result<()> {
    let state = bottle.state_dir();
    std::fs::create_dir_all(&state)?;
    let marker = state.join("graphics-dlls");
    let source = match backend {
        Backend::Dxvk => s.dxvk_dir.clone(),
        Backend::Dxmt => s.dxmt_dir.clone(),
        _ => None,
    };
    let want = match &source {
        Some(p) => format!("{}:{}", backend.label(), p.display()),
        None => "builtin".to_string(),
    };
    if std::fs::read_to_string(&marker).ok().as_deref() == Some(want.as_str()) {
        return Ok(());
    }
    restore_backups(bottle)?;
    if let Some(src) = source {
        let (x64, x32) = match backend {
            Backend::Dxvk => (src.join("x64"), src.join("x32")),
            _ => (src.join("x86_64-windows"), src.join("i386-windows")),
        };
        let win = bottle.drive_c().join("windows");
        install_dlls(bottle, backend, &x64, &win.join("system32"), "system32")?;
        install_dlls(bottle, backend, &x32, &win.join("syswow64"), "syswow64")?;
    }
    std::fs::write(marker, want)?;
    Ok(())
}

fn install_dlls(bottle: &Bottle, backend: Backend, from: &Path, to: &Path, tag: &str) -> Result<()> {
    if !from.is_dir() || !to.is_dir() {
        return Ok(());
    }
    let backup = bottle.state_dir().join("dll-backup").join(tag);
    std::fs::create_dir_all(&backup)?;
    for name in backend.native_dlls() {
        let file = format!("{name}.dll");
        let src = from.join(&file);
        if !src.exists() {
            continue;
        }
        let dst = to.join(&file);
        let saved = backup.join(&file);
        if dst.exists() && !saved.exists() {
            std::fs::copy(&dst, &saved)?;
        }
        std::fs::copy(&src, &dst)?;
    }
    Ok(())
}

fn restore_backups(bottle: &Bottle) -> Result<()> {
    let backup = bottle.state_dir().join("dll-backup");
    if !backup.is_dir() {
        return Ok(());
    }
    let win = bottle.drive_c().join("windows");
    for tag in ["system32", "syswow64"] {
        let Ok(rd) = std::fs::read_dir(backup.join(tag)) else { continue };
        for e in rd.flatten() {
            std::fs::copy(e.path(), win.join(tag).join(e.file_name()))?;
        }
    }
    std::fs::remove_dir_all(backup)?;
    Ok(())
}
