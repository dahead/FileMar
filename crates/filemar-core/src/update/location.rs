//! Where update files are: the user's update sources as the settings keep them ([`UpdateSource`]), and the
//! locations an update is read from ([`UpdateLocation`]: an `https://` address or a file on a share or disk), made
//! once from a source or a manifest's package address, refusing every other web address at that point.

use super::UpdateError;
use filemar_fs::path::LocalPath;
use std::fmt;
use std::path::{Path, PathBuf};

const HTTPS: &str = "https://";

/// An `https://` address (the scheme in any case).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpsUrl(String);

impl HttpsUrl {
    /// `text` if it is an `https://` address; any other web address is refused.
    pub fn parse(text: &str) -> Result<HttpsUrl, UpdateError> {
        match text.get(..HTTPS.len()) {
            Some(scheme) if scheme.eq_ignore_ascii_case(HTTPS) => Ok(HttpsUrl(text.to_owned())),
            _ => Err(UpdateError::NotHttps(text.to_owned())),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The address without its query and fragment.
    fn base(&self) -> &str {
        self.0.split(['?', '#']).next().unwrap_or(&self.0)
    }

    /// `name` in the folder this address names (a folder address with or without its last `/`).
    fn in_folder(&self, name: &str) -> HttpsUrl {
        HttpsUrl(format!("{}/{name}", self.0.trim_end_matches('/')))
    }

    /// `relative` next to the file this address names.
    fn sibling(&self, relative: &str) -> HttpsUrl {
        let base = self.base();
        let dir = base.rfind('/').map_or(base, |i| &base[..=i]);
        let dir = if dir.ends_with('/') { dir.to_owned() } else { format!("{dir}/") };
        HttpsUrl(format!("{dir}{relative}"))
    }
}

impl fmt::Display for HttpsUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Whether `text` is a web address of any scheme (`scheme://…`), not a file path.
fn is_web(text: &str) -> bool {
    text.contains("://")
}

/// Where an update file, its signature or a package is read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateLocation {
    Web(HttpsUrl),
    /// A file on a share or disk (`\\server\share\…`, `/mnt/…`).
    File(PathBuf),
}

impl UpdateLocation {
    /// An address a release description names (always a web address): refused unless `https://`.
    pub fn web(text: &str) -> Result<UpdateLocation, UpdateError> {
        HttpsUrl::parse(text).map(UpdateLocation::Web)
    }

    /// The package address `relative` of the manifest found here: an absolute address or path as it is, a relative
    /// one next to the manifest. A manifest from the web may only name `https://` packages: one that sends filemar
    /// to a local or network path is refused (a path like `\\server\share` would send the user's login to that
    /// server).
    pub fn resolve(&self, relative: &str) -> Result<UpdateLocation, UpdateError> {
        let absolute_path =
            Path::new(relative).is_absolute() || relative.starts_with("\\\\") || relative.starts_with('/');
        if is_web(relative) {
            return UpdateLocation::web(relative);
        }
        match self {
            UpdateLocation::Web(_) if absolute_path => Err(UpdateError::NotHttps(relative.to_owned())),
            UpdateLocation::Web(url) => Ok(UpdateLocation::Web(url.sibling(relative))),
            UpdateLocation::File(_) if absolute_path => Ok(UpdateLocation::File(PathBuf::from(relative))),
            UpdateLocation::File(path) => {
                Ok(UpdateLocation::File(path.parent().unwrap_or(Path::new("")).join(relative)))
            }
        }
    }

    /// Where the signature of the file here lies: the same address with `.sig`.
    pub fn signature(&self) -> UpdateLocation {
        match self {
            UpdateLocation::Web(url) => {
                UpdateLocation::Web(HttpsUrl(format!("{}{}", url.base(), super::SIGNATURE_SUFFIX)))
            }
            UpdateLocation::File(path) => {
                let mut text = path.clone().into_os_string();
                text.push(super::SIGNATURE_SUFFIX);
                UpdateLocation::File(PathBuf::from(text))
            }
        }
    }
}

impl fmt::Display for UpdateLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpdateLocation::Web(url) => url.fmt(f),
            UpdateLocation::File(path) => write!(f, "{}", path.display()),
        }
    }
}

/// A web address as the user typed it as an update source (any scheme; only `https://` is read from).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebAddress(String);

/// One of the user's update sources: a folder holding the manifest (or the manifest itself, a `.json` address)
/// on a share or disk, or on the web. Stored as typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateSource {
    Share(LocalPath),
    Web(WebAddress),
}

impl UpdateSource {
    /// The source a typed or stored text names (trimmed, not empty).
    pub(crate) fn parse(text: &str) -> UpdateSource {
        if is_web(text) {
            UpdateSource::Web(WebAddress(text.to_owned()))
        } else {
            UpdateSource::Share(LocalPath::stored(text))
        }
    }

    /// Where the manifest of `target` is: a `.json` source itself, a folder's manifest by its name. A web source
    /// that is not `https://` is refused.
    pub fn manifest(&self, target: &super::Target) -> Result<UpdateLocation, UpdateError> {
        let name = target.manifest_name();
        let is_manifest = |text: &str| text.to_ascii_lowercase().ends_with(".json");
        match self {
            UpdateSource::Web(WebAddress(text)) => {
                let url = HttpsUrl::parse(text)?;
                Ok(UpdateLocation::Web(if is_manifest(text) { url } else { url.in_folder(&name) }))
            }
            UpdateSource::Share(path) if is_manifest(&path.to_string_lossy()) => {
                Ok(UpdateLocation::File(path.to_path_buf()))
            }
            UpdateSource::Share(path) => Ok(UpdateLocation::File(path.join(name).into_path_buf())),
        }
    }
}

impl fmt::Display for UpdateSource {
    /// The source as typed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpdateSource::Share(path) => write!(f, "{}", path.display()),
            UpdateSource::Web(WebAddress(text)) => f.write_str(text),
        }
    }
}
