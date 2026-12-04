//! Automatic setup: find or download every component YUTEA needs, so there is
//! nothing to configure by hand.
//!
//! * Wine: an installed Wine app, otherwise Gcenx's build of Apple's Game
//!   Porting Toolkit Wine (macOS 14+) or Wine Stable (Ventura) from GitHub.
//! * DXVK and DXMT: downloaded from their GitHub releases.
//! * D3DMetal: Apple only offers it behind an Apple ID sign-in, so it can't be
//!   downloaded for you. YUTEA imports it automatically from a mounted
//!   Game Porting Toolkit disk image or a `.dmg` in Downloads/Desktop.
//! * Rosetta 2 (Apple Silicon) and the YUTEA game folder.

use crate::{
    components::{self, Component},
    fsutil, paths, runtime,
    settings::Settings,
    system::SystemInfo,
};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Info,
    Failed,
}

#[derive(Clone, Debug)]
pub struct Step {
    pub outcome: Outcome,
    pub message: String,
}

impl Step {
    fn done(m: impl Into<String>) -> Self {
        Self { outcome: Outcome::Done, message: m.into() }
    }
    fn info(m: impl Into<String>) -> Self {
        Self { outcome: Outcome::Info, message: m.into() }
    }
    fn failed(m: impl Into<String>) -> Self {
        Self { outcome: Outcome::Failed, message: m.into() }
    }
}

#[derive(Deserialize)]
struct Release {
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

fn wants_d3dmetal(sys: &SystemInfo) -> bool {
    sys.apple_silicon && sys.at_least(14, 0)
}

fn wants_dxmt(sys: &SystemInfo) -> bool {
    sys.at_least(14, 0)
}

/// True if setup has something to do on this launch.
pub fn needed(s: &Settings, sys: &SystemInfo) -> bool {
    sys.is_macos
        && (!components::ok(Component::Wine, s)
            || !components::ok(Component::Dxvk, s)
            || (wants_dxmt(sys) && !components::ok(Component::Dxmt, s))
            || (wants_d3dmetal(sys) && !components::ok(Component::Gptk, s) && find_gptk_source().is_some())
            || !sys.rosetta_installed
            || !s.library_dir.exists())
}

/// Set up everything that's missing. `progress` gets short status lines.
pub fn run(s: &mut Settings, sys: &SystemInfo, progress: &mut dyn FnMut(&str)) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut changed = false;

    if let Err(e) = std::fs::create_dir_all(&s.library_dir) {
        steps.push(Step::failed(format!("Game folder {}: {e}", s.library_dir.display())));
    }

    if !sys.rosetta_installed {
        progress("Installing Rosetta 2");
        steps.push(match install_rosetta() {
            Ok(()) => Step::done("Rosetta 2 installed"),
            Err(e) => Step::failed(format!("Rosetta 2: {e:#}")),
        });
    }

    if !components::ok(Component::Wine, s) {
        progress("Setting up Wine");
        let result = match components::detect_wine() {
            Some(p) => Ok(p),
            None => download_wine(sys, progress),
        };
        match result {
            Ok(root) => {
                fsutil::strip_quarantine(&root);
                steps.push(Step::done(format!("Wine: {}", root.display())));
                s.wine_root = Some(root);
                changed = true;
            }
            Err(e) => steps.push(Step::failed(format!("Wine: {e:#}"))),
        }
    }

    if !components::ok(Component::Dxvk, s) {
        progress("Downloading DXVK");
        match fetch_component(Component::Dxvk, "Gcenx/DXVK-macOS", |n| {
            n.starts_with("dxvk-macOS") && n.ends_with(".tar.gz") && !n.contains("builtin") && !n.contains("CrossOver")
        }) {
            Ok(p) => {
                s.dxvk_dir = Some(p);
                changed = true;
                steps.push(Step::done("DXVK installed"));
            }
            Err(e) => steps.push(Step::failed(format!("DXVK: {e:#}"))),
        }
    }

    if wants_dxmt(sys) && !components::ok(Component::Dxmt, s) {
        progress("Downloading DXMT");
        match fetch_component(Component::Dxmt, "3Shain/dxmt", |n| n.starts_with("dxmt-") && n.ends_with(".tar.gz")) {
            Ok(p) => {
                s.dxmt_dir = Some(p);
                changed = true;
                steps.push(Step::done("DXMT installed"));
            }
            Err(e) => steps.push(Step::failed(format!("DXMT: {e:#}"))),
        }
    }

    if wants_d3dmetal(sys) && !components::ok(Component::Gptk, s) {
        progress("Looking for Apple's Game Porting Toolkit");
        match import_gptk() {
            Ok(Some(p)) => {
                s.gptk_dir = Some(p);
                changed = true;
                steps.push(Step::done("D3DMetal imported from Game Porting Toolkit"));
            }
            Ok(None) => steps.push(Step::info(
                "D3DMetal (for DirectX 12 games like GTA V Enhanced and RDR2): download \"Game Porting Toolkit\" from developer.apple.com/games into your Downloads folder. YUTEA imports it automatically next time it opens.",
            )),
            Err(e) => steps.push(Step::failed(format!("D3DMetal: {e:#}"))),
        }
    }

    if changed {
        let _ = runtime::reset_variants();
        if let Err(e) = s.save() {
            steps.push(Step::failed(format!("Saving preferences: {e:#}")));
        }
    }
    steps
}

fn install_rosetta() -> Result<()> {
    let plain = Command::new("/usr/sbin/softwareupdate")
        .args(["--install-rosetta", "--agree-to-license"])
        .status();
    if plain.is_ok_and(|s| s.success()) {
        return Ok(());
    }
    // Needs admin rights on some Macs: macOS shows its own password prompt.
    fsutil::run(Command::new("/usr/bin/osascript").args([
        "-e",
        "do shell script \"/usr/sbin/softwareupdate --install-rosetta --agree-to-license\" with administrator privileges",
    ]))
}

fn download_wine(sys: &SystemInfo, progress: &mut dyn FnMut(&str)) -> Result<PathBuf> {
    let (repo, label): (&str, &str) = if sys.at_least(14, 0) {
        ("Gcenx/game-porting-toolkit", "Game Porting Toolkit Wine")
    } else {
        ("Gcenx/macOS_Wine_builds", "Wine Stable")
    };
    progress(&format!("Downloading {label} (about 250 MB)"));
    let extracted = if sys.at_least(14, 0) {
        fetch_extract(repo, |n| n.starts_with("game-porting-toolkit") && n.ends_with(".tar.xz"))?
    } else {
        fetch_extract(repo, |n| n.starts_with("wine-stable") && n.ends_with(".tar.xz"))?
    };
    let app = find_app(&extracted).with_context(|| format!("no .app inside the {label} download"))?;
    let apps_dir = paths::components_dir().join("apps");
    std::fs::create_dir_all(&apps_dir)?;
    let dest = apps_dir.join(app.file_name().unwrap());
    if dest.exists() {
        std::fs::remove_dir_all(&dest)?;
    }
    std::fs::rename(&app, &dest)?;
    let _ = std::fs::remove_dir_all(extracted.parent().unwrap_or(&extracted));
    fsutil::strip_quarantine(&dest);
    // Same as the Homebrew cask: ad-hoc sign so Apple Silicon runs it.
    let _ = Command::new("/usr/bin/codesign")
        .args(["--force", "--deep", "-s", "-"])
        .arg(&dest)
        .output();
    let root = dest.join("Contents/Resources/wine");
    if !components::is_valid(Component::Wine, &root) {
        bail!("the {label} download has no wine program inside");
    }
    Ok(root)
}

fn find_app(dir: &Path) -> Option<PathBuf> {
    let mut level = vec![dir.to_path_buf()];
    for _ in 0..3 {
        let mut next = Vec::new();
        for d in &level {
            for e in std::fs::read_dir(d).ok()?.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "app") {
                    return Some(p);
                }
                if p.is_dir() {
                    next.push(p);
                }
            }
        }
        level = next;
    }
    None
}

/// Download a release from GitHub and copy the valid component folder into
/// YUTEA's Components folder.
fn fetch_component(kind: Component, repo: &str, want: impl Fn(&str) -> bool) -> Result<PathBuf> {
    let extracted = fetch_extract(repo, want)?;
    let result = components::import(kind, &extracted);
    let _ = std::fs::remove_dir_all(extracted.parent().unwrap_or(&extracted));
    result
}

/// Download the newest matching release file and extract it. Returns the
/// folder it was extracted into.
fn fetch_extract(repo: &str, want: impl Fn(&str) -> bool) -> Result<PathBuf> {
    let (name, url) = github_asset(repo, &want)?;
    let work = paths::cache_dir().join(format!("download-{}-{}", fsutil::unix_time(), fsutil::sanitize_name(&name)));
    let out = work.join("files");
    std::fs::create_dir_all(&out)?;
    let archive = work.join(&name);
    fsutil::run(
        Command::new("curl")
            .args(["-fL", "--retry", "3", "--silent", "--show-error", "-o"])
            .arg(&archive)
            .arg(&url),
    )
    .with_context(|| format!("downloading {name}"))?;
    fsutil::run(Command::new("tar").arg("-xf").arg(&archive).arg("-C").arg(&out))
        .with_context(|| format!("unpacking {name}"))?;
    let _ = std::fs::remove_file(&archive);
    Ok(out)
}

fn github_asset(repo: &str, want: &dyn Fn(&str) -> bool) -> Result<(String, String)> {
    let out = Command::new("curl")
        .args(["-fsSL", "-H", "Accept: application/vnd.github+json"])
        .arg(format!("https://api.github.com/repos/{repo}/releases?per_page=30"))
        .output()
        .context("could not run curl")?;
    if !out.status.success() {
        bail!("couldn't reach GitHub (check your internet connection)");
    }
    let releases: Vec<Release> = serde_json::from_slice(&out.stdout).context("unexpected reply from GitHub")?;
    // Stable releases first, then pre-releases.
    for allow_pre in [false, true] {
        for r in releases.iter().filter(|r| !r.draft && (allow_pre || !r.prerelease)) {
            if let Some(a) = r.assets.iter().find(|a| want(&a.name)) {
                return Ok((a.name.clone(), a.browser_download_url.clone()));
            }
        }
    }
    bail!("no matching download found on github.com/{repo}")
}

/// A mounted Game Porting Toolkit disk image, or a GPTK `.dmg` in Downloads/Desktop.
fn find_gptk_source() -> Option<PathBuf> {
    if let Some(p) = components::detect_gptk() {
        return Some(p);
    }
    find_gptk_dmg()
}

fn find_gptk_dmg() -> Option<PathBuf> {
    let home = paths::home();
    let mut dmgs: Vec<PathBuf> = [home.join("Downloads"), home.join("Desktop")]
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten().map(|e| e.path()))
        .filter(|p| {
            let n = p.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_lowercase();
            n.ends_with(".dmg") && n.contains("porting") && n.contains("toolkit")
        })
        .collect();
    // Newest first.
    dmgs.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    dmgs.pop()
}

/// Import D3DMetal from a mounted disk image or by mounting a downloaded .dmg.
fn import_gptk() -> Result<Option<PathBuf>> {
    if let Some(mounted) = components::detect_gptk() {
        return components::import(Component::Gptk, &mounted).map(Some);
    }
    let Some(dmg) = find_gptk_dmg() else { return Ok(None) };
    let mount = paths::cache_dir().join(format!("gptk-mount-{}", fsutil::unix_time()));
    std::fs::create_dir_all(&mount)?;
    fsutil::run(
        Command::new("/usr/bin/hdiutil")
            .args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"])
            .arg(&mount)
            .arg(&dmg),
    )
    .with_context(|| format!("opening {}", dmg.display()))?;
    let result = components::import(Component::Gptk, &mount);
    let _ = Command::new("/usr/bin/hdiutil").arg("detach").arg(&mount).output();
    let _ = std::fs::remove_dir(&mount);
    result.map(Some)
}
