//! App-wide preferences, stored in `settings.toml`.

use crate::{components, paths};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HudCorner {
    #[default]
    TopRight,
    TopLeft,
    BottomRight,
    BottomLeft,
}

impl HudCorner {
    pub const ALL: [HudCorner; 4] = [
        HudCorner::TopRight,
        HudCorner::TopLeft,
        HudCorner::BottomRight,
        HudCorner::BottomLeft,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HudCorner::TopRight => "Top right",
            HudCorner::TopLeft => "Top left",
            HudCorner::BottomRight => "Bottom right",
            HudCorner::BottomLeft => "Bottom left",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Wine runtime root: the folder holding `bin/wine` (or `bin/wine64`) and `lib/`.
    pub wine_root: Option<PathBuf>,
    /// Apple Game Porting Toolkit `redist` folder (holds `lib/external/D3DMetal.framework`).
    pub gptk_dir: Option<PathBuf>,
    /// DXVK for macOS (holds `x64/` and `x32/`).
    pub dxvk_dir: Option<PathBuf>,
    /// DXMT (holds `x86_64-windows/` and `x86_64-unix/`).
    pub dxmt_dir: Option<PathBuf>,
    /// Global shortcut for the HUD, e.g. `control+alt+KeyH`.
    pub hud_hotkey: String,
    pub hud_corner: HudCorner,
    /// When on, the system overlay is shown and games launch with the Metal FPS HUD.
    pub hud_enabled: bool,
    /// Local Mac folder for game downloads, mapped as X: in new bottles.
    pub library_dir: PathBuf,
    /// Which default Wine these settings were last migrated to; see
    /// [`WINE_GENERATION`].
    pub wine_generation: u32,
}

/// 2 = Wine Staging. Generation 1 used Gcenx's Game Porting Toolkit Wine,
/// whose bcrypt.dll crashes current Steam clients on start-up.
pub const WINE_GENERATION: u32 = 2;

impl Default for Settings {
    fn default() -> Self {
        Self {
            wine_root: None,
            gptk_dir: None,
            dxvk_dir: None,
            dxmt_dir: None,
            hud_hotkey: "control+alt+KeyH".into(),
            hud_corner: HudCorner::TopRight,
            hud_enabled: false,
            library_dir: paths::default_library_dir(),
            wine_generation: 0,
        }
    }
}

impl Settings {
    /// Load settings, filling in anything we can detect automatically.
    pub fn load() -> Self {
        let mut s: Settings = std::fs::read_to_string(paths::settings_file())
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default();
        let moved = s.follow_data_dir();
        if s.autodetect() || moved {
            let _ = s.save();
        }
        s
    }

    /// Components inside YUTEA's data folder are found by where that folder is
    /// now, so moving it doesn't lose them. Returns true if anything changed.
    fn follow_data_dir(&mut self) -> bool {
        let (old, new) = (paths::library_data_dir(), paths::data_dir());
        let mut changed = false;
        for slot in [&mut self.wine_root, &mut self.gptk_dir, &mut self.dxvk_dir, &mut self.dxmt_dir] {
            if let Some(p) = slot.as_ref().and_then(|p| paths::rebase(p, &old, &new)) {
                *slot = Some(p);
                changed = true;
            }
        }
        changed
    }

    pub fn save(&self) -> Result<()> {
        std::fs::create_dir_all(paths::data_dir())?;
        let tmp = paths::settings_file().with_extension("toml.tmp");
        std::fs::write(&tmp, toml::to_string_pretty(self)?)?;
        std::fs::rename(tmp, paths::settings_file())?;
        Ok(())
    }

    /// Fill in missing component paths. Returns true if anything changed.
    pub fn autodetect(&mut self) -> bool {
        let mut changed = false;
        // One time: leave the Game Porting Toolkit Wine (Steam crashes in it)
        // so setup picks or downloads Wine Staging. A GPTK Wine chosen by
        // hand later on is kept.
        if self.wine_generation < WINE_GENERATION {
            if self.wine_root.as_ref().is_some_and(|w| components::wine_has_d3dmetal(w)) {
                self.wine_root = None;
            }
            self.wine_generation = WINE_GENERATION;
            changed = true;
        }
        if self
            .wine_root
            .as_ref()
            .is_some_and(|p| !components::is_valid(components::Component::Wine, p))
        {
            self.wine_root = None;
            changed = true;
        }
        if self.wine_root.is_none() {
            if let Some(p) = components::detect_wine() {
                self.wine_root = Some(p);
                changed = true;
            }
        }
        for (slot, kind) in [
            (&mut self.gptk_dir, components::Component::Gptk),
            (&mut self.dxvk_dir, components::Component::Dxvk),
            (&mut self.dxmt_dir, components::Component::Dxmt),
        ] {
            if slot.as_ref().is_some_and(|p| !components::is_valid(kind, p)) {
                *slot = None;
                changed = true;
            }
            if slot.is_none() {
                let imported = paths::components_dir().join(kind.dir_name());
                if components::is_valid(kind, &imported) {
                    *slot = Some(imported);
                    changed = true;
                }
            }
        }
        self.sync_wine_d3dmetal() || changed
    }

    /// Gcenx's Game Porting Toolkit Wine has D3DMetal built in: use it when
    /// no other D3DMetal is set, and drop one that belongs to a Wine that is
    /// no longer selected. Returns true if anything changed.
    pub fn sync_wine_d3dmetal(&mut self) -> bool {
        let mut changed = false;
        if self.gptk_dir.as_ref().is_some_and(|g| {
            components::is_valid(components::Component::Wine, g) && Some(g) != self.wine_root.as_ref()
        }) {
            self.gptk_dir = None;
            changed = true;
        }
        if self.gptk_dir.is_none() {
            if let Some(wine) = self.wine_root.clone().filter(|w| components::wine_has_d3dmetal(w)) {
                self.gptk_dir = Some(wine);
                changed = true;
            }
        }
        changed
    }
}
