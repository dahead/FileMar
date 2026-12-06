//! A release's version and its packages (program per target, AppImage, Debian package).

use serde::{Deserialize, Serialize};
use std::fmt;

/// "major.minor.patch"; "0.9" equals "0.9.0", a leading "v" is ignored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(pub [u32; 3]);

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        // Build metadata and pre-release suffixes ("0.2.0+abc", "0.2.0-beta") do not count.
        let core = text.split(['+', '-']).next()?;
        let mut parts = [0u32; 3];
        let mut count = 0;
        for part in core.split('.') {
            if count == 3 {
                return None;
            }
            parts[count] = part.parse().ok()?;
            count += 1;
        }
        (count >= 2).then_some(Version(parts))
    }

    /// The version of this build.
    pub fn current() -> Version {
        Version::parse(crate::VERSION).unwrap_or_default()
    }
}

/// A text that is no version ([`Version::parse`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAVersion;

impl std::str::FromStr for Version {
    type Err = NotAVersion;

    fn from_str(text: &str) -> Result<Version, NotAVersion> {
        Version::parse(text).ok_or(NotAVersion)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}

/// How this copy of filemar is installed, i.e. which package can replace it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageKind {
    /// Windows: `filemar.exe` from a ZIP.
    Zip,
    /// Linux: the program from a `.tar.gz`.
    Tarball,
    /// Linux: the AppImage file itself.
    AppImage,
}

impl PackageKind {
    /// Key of the package in the manifest.
    pub fn key(self) -> &'static str {
        match self {
            PackageKind::Zip => "zip",
            PackageKind::Tarball => "tarball",
            PackageKind::AppImage => "appimage",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Package {
    /// Address of the package, absolute or relative to the manifest.
    pub url: String,
    /// Size in bytes (for the progress bar).
    #[serde(default)]
    pub size: u64,
    /// SHA-256 of the package (lowercase hex; compared case-insensitively).
    pub sha256: String,
    /// Path of the program inside the package (empty for an AppImage, which is the program).
    #[serde(default)]
    pub exe: String,
    /// SHA-256 of the program file.
    pub exe_sha256: String,
}
