//! Drive letters inside a bottle (`dosdevices/x:` symlinks).
//!
//! By default every bottle gets:
//! * `C:` its own Windows drive (`drive_c`)
//! * `X:` the local Mac folder `~/YUTEA`, so Steam can install games there
//! * `Z:` the whole Mac disk (`/`), like stock Wine

use crate::bottle::Bottle;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DriveMapping {
    pub letter: char,
    pub path: PathBuf,
    #[serde(default)]
    pub label: String,
}

pub const LIBRARY_LETTER: char = 'x';

pub fn defaults(library_dir: &Path) -> Vec<DriveMapping> {
    vec![
        DriveMapping {
            letter: LIBRARY_LETTER,
            path: library_dir.to_path_buf(),
            label: "YUTEA (Mac)".into(),
        },
        DriveMapping {
            letter: 'z',
            path: PathBuf::from("/"),
            label: "Mac disk".into(),
        },
    ]
}

fn is_drive_link(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 2 && b[1] == b':' && b[0].is_ascii_lowercase()
}

/// Make the bottle's dosdevices match its config.
pub fn apply(bottle: &Bottle) -> Result<()> {
    let dd = bottle.dosdevices();
    std::fs::create_dir_all(&dd)?;
    let c = dd.join("c:");
    if std::fs::symlink_metadata(&c).is_err() {
        symlink(Path::new("../drive_c"), &c)?;
    }
    let wanted: Vec<char> = bottle
        .config
        .drives
        .iter()
        .map(|d| d.letter.to_ascii_lowercase())
        .collect();
    for entry in std::fs::read_dir(&dd)?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if is_drive_link(&name) && name != "c:" && !wanted.contains(&name.as_bytes()[0].into()) {
            std::fs::remove_file(entry.path())?;
        }
    }
    for d in &bottle.config.drives {
        let letter = d.letter.to_ascii_lowercase();
        if letter == 'c' || !letter.is_ascii_lowercase() {
            continue;
        }
        if !d.path.exists() && can_create(&d.path) {
            // Create the game library folder on first use. If that fails, the
            // drive just shows up empty instead of blocking every launch.
            let _ = std::fs::create_dir_all(&d.path);
        }
        let link = dd.join(format!("{letter}:"));
        if std::fs::read_link(&link).ok().as_deref() != Some(d.path.as_path()) {
            let _ = std::fs::remove_file(&link);
            symlink(&d.path, &link)?;
        }
    }
    Ok(())
}

/// Only create a missing drive folder when its parent exists and it is not on
/// an external disk. Creating `/Volumes/SSD/Games` while the SSD is unplugged
/// would make a stray folder (or fail) instead of waiting for the disk.
fn can_create(path: &Path) -> bool {
    !path.starts_with("/Volumes") && path.parent().is_some_and(Path::exists)
}

#[cfg(unix)]
fn symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(not(unix))]
fn symlink(_target: &Path, _link: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other("drive links need macOS"))
}

/// Convert `C:\Program Files\x.exe` to the Mac path inside the bottle.
pub fn to_unix(bottle: &Bottle, win_path: &str) -> Option<PathBuf> {
    if win_path.starts_with('/') {
        return Some(PathBuf::from(win_path));
    }
    let mut chars = win_path.chars();
    let letter = chars.next()?.to_ascii_lowercase();
    if chars.next()? != ':' || !letter.is_ascii_lowercase() {
        return None;
    }
    let dd = bottle.dosdevices();
    let target = if letter == 'c' {
        bottle.drive_c()
    } else {
        let t = std::fs::read_link(dd.join(format!("{letter}:"))).ok()?;
        if t.is_absolute() { t } else { dd.join(t) }
    };
    let rest = win_path[2..].trim_start_matches(['\\', '/']).replace('\\', "/");
    Some(if rest.is_empty() { target } else { target.join(rest) })
}

/// Convert a Mac path to a Windows path through the bottle's drives, if one covers it.
pub fn to_windows(bottle: &Bottle, unix: &Path) -> Option<String> {
    let mut best: Option<(char, PathBuf)> = None;
    let mut roots = vec![('c', bottle.drive_c())];
    roots.extend(bottle.config.drives.iter().map(|d| (d.letter, d.path.clone())));
    for (letter, root) in roots {
        if unix.starts_with(&root)
            && best.as_ref().is_none_or(|(_, b)| root.components().count() > b.components().count())
        {
            best = Some((letter, root));
        }
    }
    let (letter, root) = best?;
    let rest = unix.strip_prefix(&root).ok()?;
    let rest = rest.to_string_lossy().replace('/', "\\");
    Some(format!("{}:\\{}", letter.to_ascii_uppercase(), rest))
}

/// Drive letters not in use yet (D..Y).
pub fn free_letters(bottle: &Bottle) -> Vec<char> {
    ('d'..='y')
        .filter(|l| !bottle.config.drives.iter().any(|d| d.letter.to_ascii_lowercase() == *l))
        .collect()
}
