//! Tuned settings for specific games.
//!
//! These are YUTEA's own presets. Online modes of Rockstar games use anti-cheat
//! (BattlEye / Rockstar's) that refuses to run under Wine; profiles target
//! story mode.

use crate::{backend::Backend, bottle::WindowsVersion};

pub struct GameProfile {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    /// Preferred backend; `Auto` falls back to the next best one on older Macs.
    pub backend: Backend,
    pub windows: WindowsVersion,
    pub msync: bool,
    pub esync: bool,
    pub advertise_avx: bool,
    pub metalfx: bool,
    pub env: &'static [(&'static str, &'static str)],
    /// (launcher name, command, arguments)
    pub launcher: Option<(&'static str, &'static str, &'static str)>,
    pub notes: &'static [&'static str],
}

const STEAM_EXE: &str = r"C:\Program Files (x86)\Steam\steam.exe";

static PROFILES: [GameProfile; 5] = [
    GameProfile {
        id: "gta5-legacy",
        name: "GTA V (Legacy, DirectX 11)",
        summary: "DXMT on Sonoma+; DXVK on Ventura or Intel Macs.",
        backend: Backend::Dxmt,
        windows: WindowsVersion::Win10,
        msync: true,
        esync: false,
        advertise_avx: false,
        metalfx: false,
        env: &[],
        launcher: Some(("GTA V", STEAM_EXE, "-applaunch 271590 -nobattleye")),
        notes: &[
            "Story mode only: GTA Online's BattlEye anti-cheat blocks Wine.",
            "In-game: Settings > Graphics > DirectX Version: DirectX 11.",
            "Starts with -nobattleye: BattlEye doesn't run in Wine and story mode doesn't need it.",
        ],
    },
    GameProfile {
        id: "gta5-enhanced",
        name: "GTA V Enhanced (DirectX 12)",
        summary: "D3DMetal only (Apple Silicon, macOS 14+). AVX and MetalFX on.",
        backend: Backend::D3DMetal,
        windows: WindowsVersion::Win10,
        msync: true,
        esync: false,
        advertise_avx: true,
        metalfx: true,
        env: &[],
        launcher: Some(("GTA V Enhanced", STEAM_EXE, "-applaunch 3240220")),
        notes: &[
            "Story mode only: GTA Online's BattlEye anti-cheat blocks Wine.",
            "Needs DirectX 12, so only D3DMetal works (Apple Silicon + macOS 14 or newer).",
            "AVX for Rosetta needs macOS 15 Sequoia or newer.",
        ],
    },
    GameProfile {
        id: "rdr2",
        name: "Red Dead Redemption 2",
        summary: "D3DMetal with DirectX 12, AVX on.",
        backend: Backend::D3DMetal,
        windows: WindowsVersion::Win10,
        msync: true,
        esync: false,
        advertise_avx: true,
        metalfx: true,
        env: &[],
        launcher: Some(("Red Dead Redemption 2", STEAM_EXE, "-applaunch 1174180")),
        notes: &[
            "In-game: Settings > Graphics > Advanced > Graphics API: DirectX 12 (Vulkan isn't supported by D3DMetal).",
            "Red Dead Online is not supported.",
            "AVX for Rosetta needs macOS 15 Sequoia or newer.",
        ],
    },
    GameProfile {
        id: "steam",
        name: "Steam games (general)",
        summary: "Good defaults for most DirectX 11/12 Steam games.",
        backend: Backend::Auto,
        windows: WindowsVersion::Win10,
        msync: true,
        esync: false,
        advertise_avx: false,
        metalfx: false,
        env: &[],
        launcher: Some(("Steam", STEAM_EXE, "")),
        notes: &[],
    },
    GameProfile {
        id: "generic",
        name: "Generic application",
        summary: "Plain Windows 10 bottle.",
        backend: Backend::Auto,
        windows: WindowsVersion::Win10,
        msync: true,
        esync: false,
        advertise_avx: false,
        metalfx: false,
        env: &[],
        launcher: None,
        notes: &[],
    },
];

pub fn all() -> &'static [GameProfile] {
    &PROFILES
}

pub fn find(id: &str) -> Option<&'static GameProfile> {
    PROFILES.iter().find(|p| p.id == id)
}
