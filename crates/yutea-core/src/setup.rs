//! Automatic setup: find or download every component YUTEA needs, so there is
//! nothing to configure by hand.
//!
//! * Wine: an installed Wine app, otherwise Gcenx's Wine Staging build from
//!   GitHub. (The Game Porting Toolkit Wine is no longer used: current Steam
//!   crashes in its bcrypt.dll.)
//! * DXVK and DXMT: downloaded from their GitHub releases.
//! * D3DMetal: Apple only offers it behind an Apple ID sign-in, so it can't be
//!   downloaded for you. YUTEA imports it automatically from a mounted
//!   Game Porting Toolkit disk image or a `.dmg` in Downloads/Desktop, if the
//!   Wine in use can run it (Wine 11 and later can't).
//! * Rosetta 2 (Apple Silicon) and the YUTEA game folder.

use crate::{
    backend::Backend,
    bottle::Bottle,
    components::{self, Component},
    fsutil, paths, runtime,
    settings::Settings,
    system::SystemInfo,
};
use anyhow::{anyhow, bail, Context, Result};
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

/// Direct links to known-good releases. Tried first; the GitHub release list
/// is only used if one of these ever disappears.
const WINE_STAGING_URL: &str = "https://github.com/Gcenx/macOS_Wine_builds/releases/download/11.23/wine-staging-11.23-macos-x64.tar.xz";
const DXVK_URL: &str = "https://github.com/Gcenx/DXVK-macOS/releases/download/v1.10.3-20230507-repack/dxvk-macOS-async-v1.10.3-20230507-repack.tar.gz";
const DXMT_URL: &str = "https://github.com/3Shain/dxmt/releases/download/v0.80/dxmt-v0.80-builtin.tar.gz";

/// D3DMetal is only of use with a Wine that has the interface it needs.
fn wants_d3dmetal(s: &Settings, sys: &SystemInfo) -> bool {
    sys.apple_silicon
        && sys.at_least(14, 0)
        && s.wine_root.as_ref().is_some_and(|w| runtime::features(w).d3dmetal)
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
            || (wants_d3dmetal(s, sys)
                && !components::ok(Component::Gptk, s)
                && (wine_d3dmetal(s).is_some() || find_gptk_source().is_some()))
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
            None => download_wine(progress),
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
        match fetch_component(Component::Dxvk, "Gcenx/DXVK-macOS", DXVK_URL, |n| {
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
        match fetch_component(Component::Dxmt, "3Shain/dxmt", DXMT_URL, |n| {
            n.starts_with("dxmt-") && n.ends_with(".tar.gz")
        }) {
            Ok(p) => {
                s.dxmt_dir = Some(p);
                changed = true;
                steps.push(Step::done("DXMT installed"));
            }
            Err(e) => steps.push(Step::failed(format!("DXMT: {e:#}"))),
        }
    }

    if wants_d3dmetal(s, sys) && !components::ok(Component::Gptk, s) {
        progress("Looking for Apple's Game Porting Toolkit");
        let found = match wine_d3dmetal(s) {
            Some(wine) => Ok(Some(wine)),
            None => import_gptk(),
        };
        match found {
            Ok(Some(p)) => {
                s.gptk_dir = Some(p);
                changed = true;
                steps.push(Step::done(if s.gptk_dir == s.wine_root {
                    "D3DMetal: included in the Game Porting Toolkit Wine"
                } else {
                    "D3DMetal imported from Game Porting Toolkit"
                }));
            }
            Ok(None) => steps.push(Step::info(
                "D3DMetal (for DirectX 12 games like GTA V Enhanced and RDR2): download \"Game Porting Toolkit\" from developer.apple.com/games into your Downloads folder. YUTEA imports it automatically next time it opens.",
            )),
            Err(e) => steps.push(Step::failed(format!("D3DMetal: {e:#}"))),
        }
    }

    // Bottles set to D3DMetal can't start anything once D3DMetal is gone
    // (it came with the Game Porting Toolkit Wine): switch them to Auto.
    if Backend::D3DMetal.availability(s, sys).is_err() {
        for mut b in Bottle::all() {
            if b.config.graphics.backend == Backend::D3DMetal {
                b.config.graphics.backend = Backend::Auto;
                steps.push(match b.save() {
                    Ok(()) => Step::info(format!(
                        "Bottle \"{}\": graphics set to Auto (D3DMetal is not set up with this Wine)",
                        b.config.name
                    )),
                    Err(e) => Step::failed(format!("Bottle \"{}\": {e:#}", b.config.name)),
                });
            }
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

fn download_wine(progress: &mut dyn FnMut(&str)) -> Result<PathBuf> {
    let label = "Wine Staging";
    progress(&format!("Downloading {label} (about 250 MB)"));
    let extracted = fetch_extract("Gcenx/macOS_Wine_builds", WINE_STAGING_URL, |n| {
        n.starts_with("wine-staging") && n.ends_with("-macos-x64.tar.xz")
    })?;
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
fn fetch_component(kind: Component, repo: &str, pinned: &str, want: impl Fn(&str) -> bool) -> Result<PathBuf> {
    let extracted = fetch_extract(repo, pinned, want)?;
    let result = components::import(kind, &extracted);
    let _ = std::fs::remove_dir_all(extracted.parent().unwrap_or(&extracted));
    result
}

/// Download a release file and extract it: the known-good link first, then
/// the newest matching file from GitHub's release list. Returns the folder it
/// was extracted into.
fn fetch_extract(repo: &str, pinned: &str, want: impl Fn(&str) -> bool) -> Result<PathBuf> {
    match download_extract(pinned) {
        Ok(dir) => Ok(dir),
        Err(first) => {
            let (_, url) = github_asset(repo, &want)
                .map_err(|e| anyhow!("{first:#}\nAlso tried GitHub's release list: {e:#}"))?;
            download_extract(&url).map_err(|e| anyhow!("{first:#}\nAlso tried {url}: {e:#}"))
        }
    }
}

fn download_extract(url: &str) -> Result<PathBuf> {
    let name = url.rsplit('/').next().unwrap_or("download").to_string();
    let work = paths::cache_dir().join(format!("download-{}-{}", fsutil::unix_time(), fsutil::sanitize_name(&name)));
    let out = work.join("files");
    std::fs::create_dir_all(&out)?;
    let archive = work.join(&name);
    let result = (|| -> Result<()> {
        let mut cmd = curl();
        cmd.args(["-fL", "--retry", "3", "--retry-delay", "2", "-o"]).arg(&archive).arg(url);
        run_curl(&mut cmd).with_context(|| format!("downloading {name}"))?;
        fsutil::run(Command::new("/usr/bin/tar").arg("-xf").arg(&archive).arg("-C").arg(&out))
            .with_context(|| format!("unpacking {name}"))?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&archive);
    match result {
        Ok(()) => Ok(out),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&work);
            Err(e)
        }
    }
}

/// curl with a timeout and the Mac's proxy settings. Apps opened from Finder
/// don't get Terminal's proxy variables, so read System Settings' proxy.
pub(crate) fn curl() -> Command {
    let mut c = Command::new("/usr/bin/curl");
    c.args(["--silent", "--show-error", "--connect-timeout", "20"]);
    if let Some(proxy) = system_proxy() {
        c.arg("--proxy").arg(proxy);
    }
    c
}

pub(crate) fn run_curl(cmd: &mut Command) -> Result<Vec<u8>> {
    let out = cmd.output().context("could not run curl")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let hint = if err.contains("403") || err.contains("429") {
            " (GitHub is limiting downloads from your network; wait an hour or try another network)"
        } else if err.contains("resolve host") || err.contains("connect") || err.contains("timed out") {
            " (no connection to github.com; check Wi-Fi, VPN or proxy)"
        } else {
            ""
        };
        bail!("{}{hint}", if err.is_empty() { format!("curl exited with {}", out.status) } else { err });
    }
    Ok(out.stdout)
}

/// HTTPS proxy from System Settings → Network → Proxies, unless the
/// environment already sets one.
fn system_proxy() -> Option<String> {
    for var in ["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] {
        if std::env::var_os(var).is_some() {
            return None;
        }
    }
    let out = Command::new("/usr/sbin/scutil").arg("--proxy").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let value = |key: &str| -> Option<String> {
        text.lines()
            .map(str::trim)
            .find_map(|l| l.strip_prefix(key)?.trim().strip_prefix(':').map(|v| v.trim().to_string()))
    };
    for (enable, host, port) in [("HTTPSEnable", "HTTPSProxy", "HTTPSPort"), ("HTTPEnable", "HTTPProxy", "HTTPPort")] {
        if value(enable).as_deref() == Some("1") {
            let h = value(host)?;
            let p = value(port).unwrap_or_else(|| "80".into());
            return Some(format!("http://{h}:{p}"));
        }
    }
    None
}

fn github_asset(repo: &str, want: &dyn Fn(&str) -> bool) -> Result<(String, String)> {
    let mut cmd = curl();
    cmd.args(["-fL", "-H", "Accept: application/vnd.github+json"])
        .arg(format!("https://api.github.com/repos/{repo}/releases?per_page=30"));
    let body = run_curl(&mut cmd)?;
    let releases: Vec<Release> = serde_json::from_slice(&body).context("unexpected reply from GitHub")?;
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

/// The Wine YUTEA uses, if D3DMetal is built into it.
fn wine_d3dmetal(s: &Settings) -> Option<PathBuf> {
    s.wine_root.clone().filter(|w| components::wine_has_d3dmetal(w))
}

/// A mounted Game Porting Toolkit disk image, or a GPTK `.dmg` in Downloads/Desktop.
fn find_gptk_source() -> Option<PathBuf> {
    if let Some(p) = components::detect_gptk_volume() {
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
            n.ends_with(".dmg")
                && ((n.contains("porting") && n.contains("toolkit"))
                    || n.contains("gptk")
                    || n.starts_with("evaluation_environment")
                    || n.starts_with("evaluation environment"))
        })
        .collect();
    // Newest first.
    dmgs.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    dmgs.pop()
}

/// Import D3DMetal from a mounted disk image or by mounting a downloaded .dmg.
fn import_gptk() -> Result<Option<PathBuf>> {
    if let Some(mounted) = components::detect_gptk_volume() {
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
