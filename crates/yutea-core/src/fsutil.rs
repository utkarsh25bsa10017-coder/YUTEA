//! Small filesystem and process helpers.

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Run a command to completion and fail with its stderr if it exits non-zero.
pub fn run(cmd: &mut Command) -> Result<()> {
    let out = cmd
        .output()
        .with_context(|| format!("failed to start {:?}", cmd.get_program()))?;
    if !out.status.success() {
        bail!(
            "{:?} failed: {}",
            cmd.get_program(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Copy directory `src` to a new directory `dst`. On macOS this uses APFS
/// clones (`cp -c`), so copying a multi-GB Wine runtime or bottle is instant
/// and takes no extra disk space until files change.
pub fn clone_tree(src: &Path, dst: &Path) -> Result<()> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if cfg!(target_os = "macos") {
        if run(Command::new("cp").arg("-cR").arg(src).arg(dst)).is_ok() {
            return Ok(());
        }
        let _ = std::fs::remove_dir_all(dst);
        return run(Command::new("ditto").arg(src).arg(dst));
    }
    run(Command::new("cp").arg("-a").arg(src).arg(dst))
}

/// Merge the contents of `src` into `dst`, overwriting files that exist.
pub fn merge_tree(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    if cfg!(target_os = "macos") {
        return run(Command::new("ditto").arg(src).arg(dst));
    }
    let mut from = src.as_os_str().to_owned();
    from.push("/.");
    run(Command::new("cp").arg("-a").arg(from).arg(dst))
}

/// Remove the "downloaded from the internet" flag so Gatekeeper does not
/// block Wine's helper binaries.
pub fn strip_quarantine(path: &Path) {
    if cfg!(target_os = "macos") {
        let _ = Command::new("xattr")
            .args(["-dr", "com.apple.quarantine"])
            .arg(path)
            .output();
    }
}

/// Turn a display name into a safe folder name.
pub fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('.').trim().to_string();
    if cleaned.is_empty() {
        "Bottle".into()
    } else {
        cleaned
    }
}

/// `parent/base`, or `parent/base 2`, `parent/base 3`... whichever is free.
pub fn unique_dir(parent: &Path, base: &str) -> PathBuf {
    let first = parent.join(base);
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| parent.join(format!("{base} {n}")))
        .find(|p| !p.exists())
        .expect("infinite iterator")
}

/// Reveal a folder or file in Finder.
pub fn open_path(path: &Path) -> Result<()> {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    Command::new(opener)
        .arg(path)
        .spawn()
        .with_context(|| format!("could not open {}", path.display()))?;
    Ok(())
}

/// Quote a string for a POSIX shell script.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Split a command line into arguments, honouring "double" and 'single' quotes.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                has_token = true;
            }
            (None, c) if c.is_whitespace() => {
                if has_token {
                    out.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            (None, c) => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        out.push(cur);
    }
    out
}

/// The last `n` non-empty lines of a text file (for error messages).
pub fn tail_lines(path: &Path, n: usize) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else {
        return "(log could not be opened)".into();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(64 * 1024)));
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return "(log is empty)".into();
    }
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Seconds since the Unix epoch, used for log and id names.
pub fn unix_time() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_args() {
        assert_eq!(
            split_args(r#"-applaunch 271590 "C:\Program Files\x" ''"#),
            vec!["-applaunch", "271590", r"C:\Program Files\x", ""]
        );
    }

    #[test]
    fn sanitizes() {
        assert_eq!(sanitize_name("GTA/V: Legacy"), "GTA_V_ Legacy");
        assert_eq!(sanitize_name("  "), "Bottle");
    }
}
