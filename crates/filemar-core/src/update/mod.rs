//! Self-update: versions, the update manifest of a release and where to find it, and preparing and installing a
//! downloaded package. Downloading itself is the platform's job (`Platform::download`); file sources (shares) are
//! read with `std::fs`.
//!
//! Every release publishes one manifest per target (`filemar-update-<os>-<arch>.json`, written by
//! `scripts/deploy.*`) listing its packages: `zip` (Windows), `tarball` and `appimage` (Linux), each with size and
//! SHA-256 of the package and of the program file inside it. Package addresses are relative to the manifest. The
//! manifest names its target too, and a manifest of another target is refused: a validly signed manifest of another
//! architecture would install a program that cannot run here.

mod install;
pub mod signature;
mod tar;
#[cfg(test)]
mod tests;

pub use install::{
    Leftovers, START_MARKER_ENV, cleanup, confirm_start, download_file, new_program, prepare, rollback, sibling,
    started_marker, swap,
};

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

/// Built-in update source: the latest release on Codeberg (Forgejo API).
pub const CODEBERG_LATEST: &str = "https://codeberg.org/api/v1/repos/dahead/FileMar/releases/latest";
/// Web page of the releases (for installs a package manager updates).
pub const RELEASES_PAGE: &str = "https://codeberg.org/dahead/FileMar/releases";
/// How long after the start the first automatic check runs, and how often it repeats.
pub const FIRST_CHECK_DELAY_SECS: u64 = 20;
pub const CHECK_INTERVAL_SECS: u64 = 4 * 60 * 60;
/// Largest package that is downloaded when the update file names no size.
pub const MAX_PACKAGE_BYTES: u64 = 1 << 30;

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

/// Target key of this build: `windows-x86_64`, `linux-x86_64`, `linux-aarch64` …
pub fn target() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// File name of the manifest of `target`.
pub fn manifest_name(target: &str) -> String {
    format!("filemar-update-{target}.json")
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    /// The target the packages are built for ([`target`]: `windows-x86_64`, `linux-aarch64` …).
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub packages: BTreeMap<String, Package>,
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

/// A newer release found at a source, with the package for this install (address already resolved).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub date: String,
    pub notes: String,
    pub package: Package,
}

/// Reads a manifest found at `location`, for this build's `target`. `Ok(None)`: the release is not newer than
/// `current`.
pub fn parse_manifest(
    text: &str,
    location: &str,
    target: &str,
    kind: PackageKind,
    current: Version,
) -> Result<Option<Release>, String> {
    use crate::i18n::t;
    let manifest: Manifest = serde_json::from_str(text).map_err(|e| crate::tf!("update.release_notes_damaged", e))?;
    let version = Version::parse(&manifest.version)
        .ok_or_else(|| crate::tf!("update.invalid_version_release_notes", manifest.version))?;
    if version <= current {
        return Ok(None);
    }
    if manifest.target != target {
        return Err(crate::tf!("update.manifest_other_target", manifest.target, target));
    }
    let mut package = manifest
        .packages
        .get(kind.key())
        .cloned()
        .ok_or_else(|| crate::tf!("update.version_has_no_package", version))?;
    if package.url.trim().is_empty() || package.sha256.trim().is_empty() || package.exe_sha256.trim().is_empty() {
        return Err(t("update.release_notes_contain_no").to_owned());
    }
    if kind != PackageKind::AppImage && package.exe.trim().is_empty() {
        return Err(t("update.release_notes_do_not").to_owned());
    }
    package.url = resolve(location, package.url.trim());
    check_package_address(location, &package.url)?;
    Ok(Some(Release { version, date: manifest.date, notes: manifest.notes, package }))
}

/// The newest of several releases (`None` if there is none).
pub fn newest(releases: impl IntoIterator<Item = Release>) -> Option<Release> {
    releases.into_iter().max_by_key(|r| r.version)
}

/// Is `location` a web address (otherwise a file path)?
pub fn is_web(location: &str) -> bool {
    location.contains("://")
}

/// Is `location` an address filemar downloads from? Only encrypted ones are.
pub fn is_https(location: &str) -> bool {
    location.get(..8).is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
}

/// Refuses web addresses that are not `https://` (file paths pass).
pub fn check_address(location: &str) -> Result<(), String> {
    if is_web(location) && !is_https(location) {
        return Err(crate::tf!("update.updates_only_downloaded_over", location));
    }
    Ok(())
}

/// A package named by the update file at `location` must come over https; only an update file on a share or
/// disk may name a file path. A file from the web that sends filemar to a local or network path is refused (a
/// path like `\\server\share` would send the user's login to that server).
pub fn check_package_address(location: &str, package: &str) -> Result<(), String> {
    if is_web(location) && !is_web(package) {
        return Err(crate::tf!("update.updates_only_downloaded_over", package));
    }
    check_address(package)
}

/// The most bytes a package of the announced `size` may have (0: not announced).
pub fn size_limit(size: u64) -> u64 {
    if size == 0 { MAX_PACKAGE_BYTES } else { size }
}

/// Address of the manifest of `target` at a user source: a `.json` address is used as it is, a folder (share or
/// web folder) gets the manifest name appended.
pub fn manifest_location(source: &str, target: &str) -> String {
    let source = source.trim();
    if source.to_ascii_lowercase().ends_with(".json") {
        return source.to_owned();
    }
    let name = manifest_name(target);
    if is_web(source) {
        format!("{}/{name}", source.trim_end_matches('/'))
    } else {
        Path::new(source).join(name).to_string_lossy().into_owned()
    }
}

/// `url` relative to the manifest at `location` (absolute addresses and paths stay as they are).
pub fn resolve(location: &str, url: &str) -> String {
    if is_web(url) || Path::new(url).is_absolute() || url.starts_with("\\\\") || url.starts_with('/') {
        return url.to_owned();
    }
    if is_web(location) {
        let base = location.split(['?', '#']).next().unwrap_or(location);
        let dir = base.rfind('/').map_or(base, |i| &base[..=i]);
        let dir = if dir.ends_with('/') { dir.to_owned() } else { format!("{dir}/") };
        return format!("{dir}{url}");
    }
    let dir = Path::new(location).parent().unwrap_or(Path::new(""));
    dir.join(url).to_string_lossy().into_owned()
}

/// User update sources from the setting (separated by `;` or line breaks), without duplicates.
pub fn split_sources(setting: &str) -> Vec<String> {
    let mut sources: Vec<String> = Vec::new();
    for source in setting.split([';', '\n', '\r']).map(str::trim).filter(|s| !s.is_empty()) {
        if !sources.iter().any(|s| s.eq_ignore_ascii_case(source)) {
            sources.push(source.to_owned());
        }
    }
    sources
}

/// Download address of the asset `name` in a Forgejo/Gitea release (JSON of `releases/latest`).
pub fn release_asset(json: &str, name: &str) -> Result<Option<String>, String> {
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        browser_download_url: String,
    }
    #[derive(Deserialize)]
    struct ReleaseJson {
        #[serde(default)]
        assets: Vec<Asset>,
    }
    let release: ReleaseJson = serde_json::from_str(json).map_err(|e| e.to_string())?;
    Ok(release.assets.into_iter().find(|a| a.name == name).map(|a| a.browser_download_url))
}
