//! Export a bottle to a single file and restore it later or on another Mac.

use crate::{bottle::{Bottle, CONFIG_FILE}, fsutil, paths};
use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::Command;

pub const EXTENSION: &str = "yuteabottle";

/// Write the bottle as a gzipped tar archive.
pub fn export(b: &Bottle, dest: &Path) -> Result<()> {
    let parent = b.dir.parent().context("bottle has no parent folder")?;
    let name = b.dir.file_name().context("bottle has no folder name")?;
    fsutil::run(
        Command::new("tar")
            .arg("-czf")
            .arg(dest)
            .arg("--exclude")
            .arg(".yutea/logs")
            .arg("-C")
            .arg(parent)
            .arg(name),
    )
}

/// Unpack an archive into the bottles folder.
pub fn restore(archive: &Path) -> Result<Bottle> {
    let bottles = paths::bottles_dir();
    let tmp = bottles.join(format!(".restore-{}", fsutil::unix_time()));
    std::fs::create_dir_all(&tmp)?;
    let result = (|| {
        fsutil::run(Command::new("tar").arg("-xzf").arg(archive).arg("-C").arg(&tmp))?;
        let inner = std::fs::read_dir(&tmp)?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.join(CONFIG_FILE).exists());
        let Some(inner) = inner else {
            bail!("{} is not a YUTEA bottle archive", archive.display());
        };
        let name = inner.file_name().unwrap().to_string_lossy().to_string();
        let target = fsutil::unique_dir(&bottles, &name);
        std::fs::rename(&inner, &target)?;
        Bottle::load(&target)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}
