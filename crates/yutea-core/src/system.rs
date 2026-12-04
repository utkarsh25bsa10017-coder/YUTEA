//! What Mac we are running on.

use std::process::Command;

#[derive(Clone, Debug)]
pub struct SystemInfo {
    pub is_macos: bool,
    /// (major, minor), e.g. (14, 5) for Sonoma 14.5.
    pub macos: (u32, u32),
    pub macos_string: String,
    pub apple_silicon: bool,
    pub chip: String,
    /// Rosetta 2 is needed to run Wine on Apple Silicon.
    pub rosetta_installed: bool,
}

fn output(prog: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(prog).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

impl SystemInfo {
    pub fn detect() -> Self {
        let is_macos = cfg!(target_os = "macos");
        let macos_string = if is_macos {
            output("sw_vers", &["-productVersion"]).unwrap_or_default()
        } else {
            String::new()
        };
        let mut parts = macos_string.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        let macos = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
        let apple_silicon = is_macos
            && (std::env::consts::ARCH == "aarch64"
                || output("sysctl", &["-n", "hw.optional.arm64"]).as_deref() == Some("1"));
        let chip = if is_macos {
            output("sysctl", &["-n", "machdep.cpu.brand_string"]).unwrap_or_default()
        } else {
            std::env::consts::ARCH.to_string()
        };
        let rosetta_installed = !apple_silicon
            || std::path::Path::new("/Library/Apple/usr/share/rosetta/rosetta").exists();
        Self {
            is_macos,
            macos,
            macos_string,
            apple_silicon,
            chip,
            rosetta_installed,
        }
    }

    pub fn at_least(&self, major: u32, minor: u32) -> bool {
        self.is_macos && self.macos >= (major, minor)
    }

    pub fn macos_name(&self) -> &'static str {
        match self.macos.0 {
            13 => "Ventura",
            14 => "Sonoma",
            15 => "Sequoia",
            26 => "Tahoe",
            v if v > 26 => "macOS",
            _ => "unsupported macOS",
        }
    }

    pub fn summary(&self) -> String {
        if !self.is_macos {
            return format!("not macOS ({})", self.chip);
        }
        format!(
            "macOS {} {} · {} · {}",
            self.macos_name(),
            self.macos_string,
            if self.chip.is_empty() { "Mac" } else { &self.chip },
            if self.apple_silicon { "Apple Silicon" } else { "Intel" }
        )
    }
}
