//! Self-update: versions, the update manifest of a release and where to find it, and preparing and installing a
//! downloaded package. Downloading itself is the platform's job (`System::download`); file sources (shares) are
//! read with `std::fs`.
//!
//! Every release publishes one manifest per target (`filemar-update-<os>-<arch>.json`, written by
//! `scripts/deploy.*`) listing its packages: `zip` (Windows), `tarball` and `appimage` (Linux), each with size and
//! SHA-256 of the package and of the program file inside it. Package addresses are relative to the manifest. The
//! manifest names its target too, and a manifest of another target is refused: a validly signed manifest of another
//! architecture would install a program that cannot run here.

mod error;
mod install;
mod release;
mod signature;
mod tar;

pub use error::UpdateError;
pub use install::{
    Leftovers, START_MARKER_ENV, cleanup, confirm_start, download_file, new_program, prepare, rollback, sibling,
    started_marker, swap,
};
pub use release::{Package, PackageKind, Version};

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Built-in update source: the latest release on Codeberg (Forgejo API).
pub const CODEBERG_LATEST: &str = "https://codeberg.org/api/v1/repos/dahead/FileMar/releases/latest";
/// Web page of the releases (for installs a package manager updates).
pub const RELEASES_PAGE: &str = "https://codeberg.org/dahead/FileMar/releases";
/// How long after the start the first automatic check runs, and how often it repeats.
pub const FIRST_CHECK_DELAY_SECS: u64 = 20;
pub const CHECK_INTERVAL_SECS: u64 = 4 * 60 * 60;
/// Largest package that is downloaded when the update file names no size.
pub(crate) const MAX_PACKAGE_BYTES: u64 = 1 << 30;

/// Target key of this build: `windows-x86_64`, `linux-x86_64`, `linux-aarch64` …
pub fn target() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// File name of the manifest of `target`.
pub fn manifest_name(target: &str) -> String {
    format!("filemar-update-{target}.json")
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Manifest {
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
) -> Result<Option<Release>, UpdateError> {
    let manifest: Manifest = serde_json::from_str(text).map_err(UpdateError::Damaged)?;
    let version = Version::parse(&manifest.version).ok_or_else(|| UpdateError::BadVersion(manifest.version.clone()))?;
    if version <= current {
        return Ok(None);
    }
    if manifest.target != target {
        return Err(UpdateError::OtherTarget(manifest.target, target.to_owned()));
    }
    let mut package = manifest.packages.get(kind.key()).cloned().ok_or(UpdateError::NoPackage(version))?;
    if package.url.trim().is_empty() || package.sha256.trim().is_empty() || package.exe_sha256.trim().is_empty() {
        return Err(UpdateError::Incomplete);
    }
    if kind != PackageKind::AppImage && package.exe.trim().is_empty() {
        return Err(UpdateError::NoProgramName);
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
pub fn check_address(location: &str) -> Result<(), UpdateError> {
    if is_web(location) && !is_https(location) {
        return Err(UpdateError::NotHttps(location.to_owned()));
    }
    Ok(())
}

/// A package named by the update file at `location` must come over https; only an update file on a share or
/// disk may name a file path. A file from the web that sends filemar to a local or network path is refused (a
/// path like `\\server\share` would send the user's login to that server).
pub(crate) fn check_package_address(location: &str, package: &str) -> Result<(), UpdateError> {
    if is_web(location) && !is_web(package) {
        return Err(UpdateError::NotHttps(package.to_owned()));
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
pub fn release_asset(json: &str, name: &str) -> Result<Option<String>, UpdateError> {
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
    let release: ReleaseJson = serde_json::from_str(json).map_err(UpdateError::ReleaseJson)?;
    Ok(release.assets.into_iter().find(|a| a.name == name).map(|a| a.browser_download_url))
}
pub use signature::{PublicKey, SUFFIX as SIGNATURE_SUFFIX, SignatureError, release_keys, verify as verify_signature};
