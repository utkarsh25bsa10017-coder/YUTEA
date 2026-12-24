//! Bottles: self-contained Windows environments (Wine prefixes) plus their
//! YUTEA settings in `yutea-bottle.toml`, which you can edit by hand or from
//! the Advanced tab.

use crate::{backend::Backend, drives::DriveMapping, fsutil, launcher::Launcher, paths, profiles::GameProfile};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const CONFIG_FILE: &str = "yutea-bottle.toml";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum WindowsVersion {
    Win11,
    #[default]
    Win10,
    Win81,
    Win7,
}

impl WindowsVersion {
    pub const ALL: [WindowsVersion; 4] = [
        WindowsVersion::Win11,
        WindowsVersion::Win10,
        WindowsVersion::Win81,
        WindowsVersion::Win7,
    ];

    pub fn label(self) -> &'static str {
        match self {
            WindowsVersion::Win11 => "Windows 11 (64-bit)",
            WindowsVersion::Win10 => "Windows 10 (64-bit)",
            WindowsVersion::Win81 => "Windows 8.1 (64-bit)",
            WindowsVersion::Win7 => "Windows 7 (64-bit)",
        }
    }

    pub fn wine_id(self) -> &'static str {
        match self {
            WindowsVersion::Win11 => "win11",
            WindowsVersion::Win10 => "win10",
            WindowsVersion::Win81 => "win81",
            WindowsVersion::Win7 => "win7",
        }
    }
}

/// How Wine moves the mouse pointer for games (DirectInput `MouseWarpOverride`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum WarpOverride {
    #[default]
    Enable,
    Disable,
    Force,
}

impl WarpOverride {
    pub const ALL: [WarpOverride; 3] = [WarpOverride::Enable, WarpOverride::Disable, WarpOverride::Force];

    pub fn wine_id(self) -> &'static str {
        match self {
            WarpOverride::Enable => "enable",
            WarpOverride::Disable => "disable",
            WarpOverride::Force => "force",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            WarpOverride::Enable => "Enable (default)",
            WarpOverride::Disable => "Disable",
            WarpOverride::Force => "Force (best for mouse-look games)",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct MouseSettings {
    pub warp_override: WarpOverride,
    /// Off = notched scrolling for external mice; on = smooth trackpad scrolling.
    pub precise_scrolling: bool,
    /// Take over the whole display in fullscreen (hides YUTEA's overlay).
    pub capture_displays_for_fullscreen: bool,
    pub left_command_is_ctrl: bool,
    pub right_command_is_ctrl: bool,
}

impl Default for MouseSettings {
    fn default() -> Self {
        Self {
            warp_override: WarpOverride::Enable,
            precise_scrolling: false,
            capture_displays_for_fullscreen: false,
            left_command_is_ctrl: false,
            right_command_is_ctrl: false,
        }
    }
}

impl MouseSettings {
    /// Settings that suit an external USB/Bluetooth mouse in games.
    pub fn external_mouse() -> Self {
        Self {
            warp_override: WarpOverride::Force,
            precise_scrolling: false,
            ..Self::default()
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct GraphicsSettings {
    pub backend: Backend,
    /// Apple's Metal Performance HUD (FPS, frame time, GPU memory) in games.
    pub fps_hud: bool,
    /// DXVK's own HUD, e.g. "fps,frametimes" (DXVK backend only).
    pub dxvk_hud: String,
    /// Map DLSS to MetalFX upscaling (D3DMetal only).
    pub metalfx: bool,
    /// Tell Rosetta 2 to report AVX (needed by some new games, macOS 15+).
    pub advertise_avx: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct BottleConfig {
    /// Never changes, even when the bottle is renamed. Mac launcher apps use
    /// it to find their bottle.
    pub id: String,
    pub name: String,
    pub windows_version: WindowsVersion,
    /// Id of the game profile this bottle was tuned for.
    pub profile: Option<String>,
    pub graphics: GraphicsSettings,
    pub msync: bool,
    pub esync: bool,
    /// Report 192 DPI and turn off pixel doubling on Retina displays.
    pub high_resolution: bool,
    pub mouse: MouseSettings,
    /// WINEDEBUG channels; "-all" keeps logs small.
    pub debug_channels: String,
    pub env: BTreeMap<String, String>,
    pub dll_overrides: BTreeMap<String, String>,
    pub drives: Vec<DriveMapping>,
    pub launchers: Vec<Launcher>,
}

impl BottleConfig {
    pub fn to_toml(&self) -> Result<String> {
        Ok(toml::to_string_pretty(self)?)
    }

    pub fn from_toml(text: &str) -> Result<Self> {
        Ok(toml::from_str(text)?)
    }
}

impl Default for BottleConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "New Bottle".into(),
            windows_version: WindowsVersion::Win10,
            profile: None,
            graphics: GraphicsSettings::default(),
            msync: true,
            esync: false,
            high_resolution: false,
            mouse: MouseSettings::default(),
            debug_channels: "-all".into(),
            env: BTreeMap::new(),
            dll_overrides: BTreeMap::new(),
            drives: crate::drives::defaults(&paths::default_library_dir()),
            launchers: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Bottle {
    pub dir: PathBuf,
    pub config: BottleConfig,
}

impl Bottle {
    pub fn load(dir: &Path) -> Result<Self> {
        let file = dir.join(CONFIG_FILE);
        let text = std::fs::read_to_string(&file)
            .with_context(|| format!("reading {}", file.display()))?;
        let config: BottleConfig =
            toml::from_str(&text).with_context(|| format!("parsing {}", file.display()))?;
        let mut bottle = Self { dir: dir.to_path_buf(), config };
        if bottle.config.id.is_empty() {
            // Bottles made before ids existed get one now.
            bottle.config.id = crate::launcher::new_id();
            let _ = bottle.save();
        }
        // GTA V cards made before BattlEye had to be turned off.
        for l in &mut bottle.config.launchers {
            if crate::launcher::is_steam(&l.command) && l.args.trim() == "-applaunch 271590" {
                l.args = "-applaunch 271590 -nobattleye".into();
            }
        }
        Ok(bottle)
    }

    /// All bottles, sorted by name. Broken bottles are skipped.
    pub fn all() -> Vec<Bottle> {
        let mut out: Vec<Bottle> = std::fs::read_dir(paths::bottles_dir())
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().join(CONFIG_FILE).exists())
                    .filter_map(|e| Bottle::load(&e.path()).ok())
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by_key(|b| b.config.name.to_lowercase());
        out
    }

    /// Find a bottle by id, display name or folder name (case-insensitive).
    pub fn find(name: &str) -> Result<Bottle> {
        let want = name.to_lowercase();
        Bottle::all()
            .into_iter()
            .find(|b| {
                b.config.id == name
                    || b.config.name.to_lowercase() == want
                    || b.dir.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == want)
            })
            .with_context(|| format!("no bottle named \"{name}\""))
    }

    /// Create the bottle folder and config. The Windows environment itself is
    /// created by [`crate::wine::init_bottle`].
    pub fn create(
        name: &str,
        windows_version: WindowsVersion,
        profile: Option<&GameProfile>,
        library_dir: &Path,
    ) -> Result<Bottle> {
        let name = name.trim();
        if name.is_empty() {
            bail!("Give the bottle a name");
        }
        // Launchers and the command line find bottles by name, so keep names unique.
        if Bottle::find(name).is_ok() {
            bail!("A bottle named \"{name}\" already exists. Pick another name.");
        }
        std::fs::create_dir_all(paths::bottles_dir())?;
        let dir = fsutil::unique_dir(&paths::bottles_dir(), &fsutil::sanitize_name(name));
        std::fs::create_dir_all(&dir)?;
        let mut bottle = Bottle {
            dir,
            config: BottleConfig {
                id: crate::launcher::new_id(),
                name: name.to_string(),
                windows_version,
                drives: crate::drives::defaults(library_dir),
                ..BottleConfig::default()
            },
        };
        if let Some(p) = profile {
            bottle.apply_profile(p);
        }
        bottle.save()?;
        Ok(bottle)
    }

    pub fn save(&self) -> Result<()> {
        let file = self.dir.join(CONFIG_FILE);
        let tmp = self.dir.join(format!("{CONFIG_FILE}.tmp"));
        std::fs::write(&tmp, toml::to_string_pretty(&self.config)?)?;
        std::fs::rename(tmp, file)?;
        Ok(())
    }

    pub fn config_path(&self) -> PathBuf {
        self.dir.join(CONFIG_FILE)
    }

    pub fn drive_c(&self) -> PathBuf {
        self.dir.join("drive_c")
    }

    pub fn dosdevices(&self) -> PathBuf {
        self.dir.join("dosdevices")
    }

    /// YUTEA's private bookkeeping inside the bottle.
    pub fn state_dir(&self) -> PathBuf {
        self.dir.join(".yutea")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.state_dir().join("logs")
    }

    pub fn is_initialized(&self) -> bool {
        self.drive_c().join("windows").is_dir()
    }

    pub fn launcher(&self, key: &str) -> Option<&Launcher> {
        let k = key.to_lowercase();
        self.config
            .launchers
            .iter()
            .find(|l| l.id == key || l.name.to_lowercase() == k)
    }

    /// Apply a game profile's tuned settings and add its launcher.
    pub fn apply_profile(&mut self, p: &GameProfile) {
        let c = &mut self.config;
        c.profile = Some(p.id.to_string());
        c.windows_version = p.windows;
        c.graphics.backend = Backend::Auto;
        c.graphics.advertise_avx = p.advertise_avx;
        c.graphics.metalfx = p.metalfx;
        c.msync = p.msync;
        c.esync = p.esync;
        c.high_resolution = false;
        c.mouse = MouseSettings::external_mouse();
        for (k, v) in p.env {
            c.env.insert(k.to_string(), v.to_string());
        }
        if let Some((name, command, args)) = p.launcher {
            if !c.launchers.iter().any(|l| l.name == name) {
                c.launchers.push(Launcher::new(name, command, args));
            }
        }
    }

    /// Rename the bottle and its folder.
    pub fn rename(&mut self, new_name: &str) -> Result<()> {
        let new_name = new_name.trim();
        if new_name.is_empty() {
            bail!("Name can't be empty");
        }
        if Bottle::find(new_name).is_ok_and(|other| other.dir != self.dir) {
            bail!("A bottle named \"{new_name}\" already exists. Pick another name.");
        }
        let parent = self.dir.parent().context("bottle has no parent folder")?.to_path_buf();
        let new_dir = fsutil::unique_dir(&parent, &fsutil::sanitize_name(new_name));
        std::fs::rename(&self.dir, &new_dir)?;
        self.dir = new_dir;
        self.config.name = new_name.to_string();
        self.save()
    }

    pub fn duplicate(&self) -> Result<Bottle> {
        // "Games copy", then "Games copy 2", ... whichever name is free.
        let base = format!("{} copy", self.config.name);
        let name = std::iter::once(base.clone())
            .chain((2..).map(|n| format!("{base} {n}")))
            .find(|n| Bottle::find(n).is_err())
            .expect("infinite iterator");
        let dir = fsutil::unique_dir(&paths::bottles_dir(), &fsutil::sanitize_name(&name));
        fsutil::clone_tree(&self.dir, &dir)?;
        let mut copy = Bottle::load(&dir)?;
        copy.config.id = crate::launcher::new_id();
        copy.config.name = name;
        copy.save()?;
        Ok(copy)
    }

    /// Move the bottle to the Trash.
    pub fn delete(self) -> Result<()> {
        trash::delete(&self.dir).map_err(|e| anyhow::anyhow!("could not move bottle to Trash: {e}"))
    }
}
