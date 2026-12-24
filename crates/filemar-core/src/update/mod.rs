//! Self-update: versions, the update manifest of a release and where to find it, and preparing and installing a
//! downloaded package. Downloading itself is the platform's job (`System::download`); file sources (shares) are
//! read with `std::fs`.
//!
//! Every release publishes one manifest per target (`filemar-update-<os>-<arch>.json`)
//! listing its packages: `zip` (Windows), `tarball` and `appimage` (Linux), `app` (macOS), each with size and
//! SHA-256 of the package and of the program file inside it. Package addresses are relative to the manifest. The
//! manifest names its target too, and a manifest of another target is refused: a validly signed manifest of another
//! architecture would install a program that cannot run here.

mod download;
mod error;
mod install;
mod installation;
mod location;
mod release;
mod signature;
mod tar;

pub use download::DownloadError;
pub use error::UpdateError;
pub use install::{START_MARKER_ENV, UpdateFile, confirm_start, prepare};
pub use installation::{Installation, NoSelfUpdate};
pub use location::{HttpsUrl, UpdateLocation, UpdateSource, WebAddress};
pub use release::{NotAVersion, Package, PackageContent, PackageKind, Target, Version};
pub use tar::TarError;

use chrono::NaiveDate;
use release::PackageEntry;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::time::Duration;

/// Built-in update source: the latest release on GitHub (REST API), read with [`github_latest`].
const GITHUB_LATEST: &str = "https://api.github.com/repos/dahead/FileMar/releases/latest";
/// Web page of the releases (for installs a package manager updates), read with [`releases_page`].
const RELEASES_PAGE: &str = "https://github.com/dahead/FileMar/releases";
/// How long after the start the first automatic check runs, and how often it repeats.
pub const FIRST_CHECK_DELAY: Duration = Duration::from_secs(20);
pub const CHECK_INTERVAL: Duration = Duration::from_secs(4 * 60 * 60);
/// Largest package that is downloaded when the update file names no size.
const MAX_PACKAGE_BYTES: u64 = 1 << 30;

impl Package {
    /// The most bytes this package may have: its announced size, or a limit when it has none.
    pub fn download_limit(&self) -> u64 {
        self.size.unwrap_or(MAX_PACKAGE_BYTES)
    }
}

/// A manifest as written; [`parse_manifest`] checks it.
#[derive(Clone, Debug, Default, Deserialize)]
struct Manifest {
    pub version: String,
    /// The target the packages are built for ([`Target`]).
    #[serde(default)]
    pub target: String,
    /// The release day as `YYYY-MM-DD`.
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub packages: BTreeMap<String, PackageEntry>,
}

/// The web page of the releases (for installs a package manager updates).
pub fn releases_page() -> HttpsUrl {
    HttpsUrl::parse(RELEASES_PAGE).expect("an https address")
}

/// Where the description of the latest release on GitHub is.
pub fn github_latest() -> UpdateLocation {
    UpdateLocation::Web(HttpsUrl::parse(GITHUB_LATEST).expect("an https address"))
}

/// A newer release found at a source, with the package for this install and where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// The release day; `None` when the manifest names none or not as `YYYY-MM-DD`.
    pub date: Option<NaiveDate>,
    pub notes: String,
    pub package: Package,
    /// The package's address, resolved against the manifest's.
    pub location: UpdateLocation,
}

/// Reads a manifest found at `location`, for this build's `target`. `Ok(None)`: the release is not newer than
/// `current`.
pub fn parse_manifest(
    text: &str,
    location: &UpdateLocation,
    target: &Target,
    kind: PackageKind,
    current: Version,
) -> Result<Option<Release>, UpdateError> {
    let manifest: Manifest = serde_json::from_str(text).map_err(UpdateError::Damaged)?;
    let version = Version::parse(&manifest.version).ok_or_else(|| UpdateError::BadVersion(manifest.version.clone()))?;
    if version <= current {
        return Ok(None);
    }
    if Target::parse(&manifest.target).as_ref() != Some(target) {
        return Err(UpdateError::OtherTarget(manifest.target, target.clone()));
    }
    let mut packages = manifest.packages;
    let entry = packages.remove(kind.key()).ok_or(UpdateError::NoPackage(version))?;
    let (package, url) = entry.check(kind)?;
    let package_location = location.resolve(&url)?;
    let date = NaiveDate::parse_from_str(manifest.date.trim(), "%Y-%m-%d").ok();
    Ok(Some(Release { version, date, notes: manifest.notes, package, location: package_location }))
}

/// The newest of several releases (`None` if there is none).
pub fn newest(releases: impl IntoIterator<Item = Release>) -> Option<Release> {
    releases.into_iter().max_by_key(|r| r.version)
}

/// Download address of the asset `name` in a GitHub release (JSON of `releases/latest`).
pub fn release_asset(json: &str, name: &str) -> Result<Option<UpdateLocation>, UpdateError> {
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
    release
        .assets
        .into_iter()
        .find(|a| a.name == name)
        .map(|a| UpdateLocation::web(&a.browser_download_url))
        .transpose()
}
pub use signature::{PublicKey, SUFFIX as SIGNATURE_SUFFIX, SignatureError, release_keys, verify as verify_signature};
