//! A release's version, the target it is built for, and its packages (program per target, AppImage, macOS app).

use super::UpdateError;
use super::installation::Swap;
use filemar_fs::usage::{Digest, HashAlgorithm};
use serde::Deserialize;
use std::fmt;
use std::path::{Path, PathBuf};

/// How far a version is: a pre-release on the way to its number, or the release itself. A development build after a
/// release carries the next number as a pre-release, so the release of that number counts as newer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Stage {
    Alpha,
    Beta,
    #[default]
    Release,
}

impl Stage {
    /// The stage a version's pre-release suffix names (`None`: the suffix is none of them).
    fn parse(suffix: Option<&str>) -> Option<Stage> {
        match suffix {
            None => Some(Stage::Release),
            Some("alpha") => Some(Stage::Alpha),
            Some("beta") => Some(Stage::Beta),
            Some(_) => None,
        }
    }
}

impl fmt::Display for Stage {
    /// The version's suffix: "-alpha", "-beta", nothing for a release.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stage::Alpha => f.write_str("-alpha"),
            Stage::Beta => f.write_str("-beta"),
            Stage::Release => Ok(()),
        }
    }
}

/// "major.minor.patch", for a pre-release followed by "-alpha" or "-beta"; "0.9" equals "0.9.0", a leading "v" and
/// build metadata ("+abc") are ignored. Versions compare by number, then by stage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    number: [u32; 3],
    stage: Stage,
}

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        let text = text.split('+').next()?;
        let (core, suffix) = match text.split_once('-') {
            Some((core, suffix)) => (core, Some(suffix)),
            None => (text, None),
        };
        let mut number = [0u32; 3];
        let mut count = 0;
        for part in core.split('.') {
            if count == 3 {
                return None;
            }
            number[count] = part.parse().ok()?;
            count += 1;
        }
        (count >= 2).then_some(Version { number, stage: Stage::parse(suffix)? })
    }

    /// Whether it is a release, not a pre-release on the way to one.
    pub fn is_release(self) -> bool {
        self.stage == Stage::Release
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
        let [a, b, c] = self.number;
        write!(f, "{a}.{b}.{c}{}", self.stage)
    }
}

/// The system a build runs on: `windows-x86_64`, `linux-x86_64`, `macos-aarch64` …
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
    /// macOS: the whole `filemar.app` from a ZIP. Its signature covers every file in it, so the program alone cannot
    /// be replaced.
    AppBundle,
}

/// Where the program is inside a macOS app.
const PROGRAM_IN_APP: &str = "Contents/MacOS/filemar";

impl PackageKind {
    /// Key of the package in the manifest.
    pub fn key(self) -> &'static str {
        match self {
            PackageKind::Zip => "zip",
            PackageKind::Tarball => "tarball",
            PackageKind::AppImage => "appimage",
            PackageKind::AppBundle => "app",
        }
    }

    /// The program file of the copy at `path`: the copy itself, or a file inside the app.
    pub(super) fn program_in(self, path: &Path) -> PathBuf {
        match self {
            PackageKind::Zip | PackageKind::Tarball | PackageKind::AppImage => path.to_path_buf(),
            PackageKind::AppBundle => path.join(PROGRAM_IN_APP),
        }
    }

    /// How a new copy takes the place of the running one: Windows renames a running program but does not replace it,
    /// and an app is a folder, which cannot be renamed over another one.
    pub(super) fn swap(self) -> Swap {
        match self {
            PackageKind::Tarball | PackageKind::AppImage => Swap::Replace,
            PackageKind::Zip | PackageKind::AppBundle => Swap::TwoRenames,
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
    Zip {
        exe: String,
    },
    Tarball {
        exe: String,
    },
    AppImage,
    /// The app's folder at the top of a ZIP.
    AppBundle {
        folder: String,
    },
}

impl PackageContent {
    /// The kind of package this is the content of.
    pub(super) fn kind(&self) -> PackageKind {
        match self {
            PackageContent::Zip { .. } => PackageKind::Zip,
            PackageContent::Tarball { .. } => PackageKind::Tarball,
            PackageContent::AppImage => PackageKind::AppImage,
            PackageContent::AppBundle { .. } => PackageKind::AppBundle,
        }
    }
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
            PackageKind::AppBundle => {
                let folder = exe.strip_suffix(PROGRAM_IN_APP).and_then(|rest| rest.strip_suffix('/'));
                let folder = folder.filter(|name| !name.is_empty() && !name.contains('/'));
                PackageContent::AppBundle { folder: folder.ok_or(UpdateError::NoProgramName)?.to_owned() }
            }
        };
        // A size of 0 is how older manifests say "not announced".
        let size = self.size.filter(|&size| size > 0);
        Ok((Package { content, size, sha256, exe_sha256 }, url.to_owned()))
    }
}
