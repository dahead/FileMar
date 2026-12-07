//! A release's version, the target it is built for, and its packages (program per target, AppImage).

use super::UpdateError;
use filemar_fs::usage::{Digest, HashAlgorithm};
use serde::Deserialize;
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

/// The system a build runs on: `windows-x86_64`, `linux-x86_64`, `linux-aarch64` …
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Target {
    os: String,
    arch: String,
}

impl Target {
    /// The target of this build.
    pub fn current() -> Target {
        Target { os: std::env::consts::OS.to_owned(), arch: std::env::consts::ARCH.to_owned() }
    }

    /// `os-arch` as a manifest names it; `None` for other text.
    pub fn parse(text: &str) -> Option<Target> {
        let (os, arch) = text.trim().split_once('-')?;
        let part = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        (part(os) && part(arch)).then(|| Target { os: os.to_owned(), arch: arch.to_owned() })
    }

    /// File name of this target's manifest.
    pub fn manifest_name(&self) -> String {
        format!("filemar-update-{self}.json")
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.os, self.arch)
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

/// A release's package for one install kind, checked when the manifest is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub content: PackageContent,
    /// Size in bytes, if the manifest names it (the progress bar and the download limit).
    pub size: Option<u64>,
    /// SHA-256 of the package.
    pub sha256: Digest,
    /// SHA-256 of the program file.
    pub exe_sha256: Digest,
}

/// Where the program is in a package: a file inside an archive, or the package itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageContent {
    Zip { exe: String },
    Tarball { exe: String },
    AppImage,
}

/// A package as the manifest lists it.
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct PackageEntry {
    /// Address of the package, absolute or relative to the manifest.
    pub url: String,
    #[serde(default)]
    pub size: Option<u64>,
    /// Lowercase hex (read in any case).
    pub sha256: String,
    /// Path of the program inside the package (empty or missing for an AppImage, which is the program).
    #[serde(default)]
    pub exe: String,
    pub exe_sha256: String,
}

impl PackageEntry {
    /// The package for `kind` and its address as written; an entry without address, valid checksums or (for an
    /// archive) the program's path is refused.
    pub(crate) fn check(self, kind: PackageKind) -> Result<(Package, String), UpdateError> {
        let digest = |hex: &str| Digest::from_hex(HashAlgorithm::Sha256, hex).ok_or(UpdateError::Incomplete);
        let url = self.url.trim();
        if url.is_empty() {
            return Err(UpdateError::Incomplete);
        }
        let (sha256, exe_sha256) = (digest(&self.sha256)?, digest(&self.exe_sha256)?);
        let exe = self.exe.trim();
        let content = match kind {
            PackageKind::AppImage => PackageContent::AppImage,
            _ if exe.is_empty() => return Err(UpdateError::NoProgramName),
            PackageKind::Zip => PackageContent::Zip { exe: exe.to_owned() },
            PackageKind::Tarball => PackageContent::Tarball { exe: exe.to_owned() },
        };
        // A size of 0 is how older manifests say "not announced".
        let size = self.size.filter(|&size| size > 0);
        Ok((Package { content, size, sha256, exe_sha256 }, url.to_owned()))
    }
}
