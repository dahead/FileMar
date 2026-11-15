//! A plugin's manifest (`plugin.toml` in its folder) and the scan of the plugin folder.

use filemar_plugin_api::abi::{API_MAJOR, API_MINOR, host_runs};
use serde::Deserialize;
use std::fmt;
use std::path::{Path, PathBuf};

/// File name of the manifest inside a plugin's folder.
pub const MANIFEST_FILE: &str = "plugin.toml";

/// What `plugin.toml` says about a plugin. Fields this version does not know are ignored, so a manifest written for
/// a later filemar can still be read.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    /// Unique id (see [`crate::valid_plugin_id`]); also the prefix of the plugin's command ids in filemar and the
    /// name of its folders.
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    /// Home page.
    #[serde(default)]
    pub url: String,
    /// Where updates are looked up; none: no updates.
    #[serde(default)]
    pub update_url: Option<String>,
    /// The publisher's public key (`ssh-ed25519 …`, as in an OpenSSH `.pub` file; several: one per line). The
    /// update file must be signed with it; without a key the plugin takes no updates.
    #[serde(default)]
    pub update_key: Option<String>,
    /// Plugin API version the plugin needs, `"major.minor"`.
    pub api: String,
    /// Library file name without the platform's prefix and suffix (`tags` → `libtags.so` / `tags.dll`).
    pub library: String,
    /// `"windows"` and / or `"linux"`.
    pub platforms: Vec<String>,
    /// Which host process the plugin runs in.
    #[serde(default)]
    pub process: Process,
}

/// Which host process a plugin runs in (`process` in `plugin.toml`).
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Process {
    /// `"shared"`: in the one host process of every plugin that asks for nothing else.
    #[default]
    Shared,
    /// `"own"`: in a host process of its own (heavy libraries such as database drivers, SSH or 3D), so that its
    /// crash or hang takes down no other plugin.
    Own,
}

/// Why a manifest cannot be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    /// Not readable or not valid TOML / missing fields.
    Unreadable(String),
    InvalidId(String),
    InvalidApi(String),
    InvalidLibrary(String),
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManifestError::Unreadable(e) => write!(f, "{MANIFEST_FILE} is not readable: {e}"),
            ManifestError::InvalidId(id) => write!(f, "invalid plugin id {id:?}"),
            ManifestError::InvalidApi(api) => write!(f, "invalid API version {api:?} (expected \"major.minor\")"),
            ManifestError::InvalidLibrary(lib) => write!(f, "invalid library name {lib:?}"),
        }
    }
}

impl std::error::Error for ManifestError {}

/// Why a valid plugin cannot run in this filemar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Incompatible {
    /// Needs a newer filemar (a later minor of the same major, or a later major).
    NeedsNewerApi { major: u16, minor: u16 },
    /// Built for an older API this filemar no longer offers (an older major, or while the major is 0 an older
    /// minor).
    ApiTooOld { major: u16, minor: u16 },
    /// Not made for this operating system.
    Platform,
}

impl Manifest {
    /// Parses and validates a manifest.
    pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
        let manifest: Manifest = toml::from_str(text).map_err(|e| ManifestError::Unreadable(e.message().to_owned()))?;
        if !crate::valid_plugin_id(&manifest.id) {
            return Err(ManifestError::InvalidId(manifest.id));
        }
        if manifest.api_version().is_none() {
            return Err(ManifestError::InvalidApi(manifest.api));
        }
        let lib = &manifest.library;
        if lib.is_empty() || lib.contains(['/', '\\', ':']) || lib.starts_with('.') {
            return Err(ManifestError::InvalidLibrary(manifest.library));
        }
        Ok(manifest)
    }

    /// Reads `plugin.toml` from a plugin's folder.
    pub fn load(dir: &Path) -> Result<Manifest, ManifestError> {
        let text =
            std::fs::read_to_string(dir.join(MANIFEST_FILE)).map_err(|e| ManifestError::Unreadable(e.to_string()))?;
        Manifest::parse(&text)
    }

    /// The API version as `(major, minor)`.
    pub fn api_version(&self) -> Option<(u16, u16)> {
        let (major, minor) = self.api.split_once('.')?;
        Some((major.trim().parse().ok()?, minor.trim().parse().ok()?))
    }

    /// Whether this filemar can run the plugin.
    pub fn check_compatible(&self) -> Result<(), Incompatible> {
        let (major, minor) = self.api_version().unwrap_or((u16::MAX, 0));
        if major > API_MAJOR || (major == API_MAJOR && minor > API_MINOR) {
            return Err(Incompatible::NeedsNewerApi { major, minor });
        }
        if !host_runs(major, minor) {
            return Err(Incompatible::ApiTooOld { major, minor });
        }
        if !self.platforms.iter().any(|p| p.eq_ignore_ascii_case(std::env::consts::OS)) {
            return Err(Incompatible::Platform);
        }
        Ok(())
    }

    /// Path of the library inside the plugin's folder `dir`.
    pub fn library_path(&self, dir: &Path) -> PathBuf {
        use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
        dir.join(format!("{DLL_PREFIX}{}{DLL_SUFFIX}", self.library))
    }
}

/// One subfolder of the plugin folder.
#[derive(Clone, Debug)]
pub struct Installed {
    /// The plugin's folder.
    pub dir: PathBuf,
    pub manifest: Result<Manifest, ManifestError>,
}

/// Lists the plugin folders below `plugins_dir`, sorted by folder name; a missing folder means no plugins.
/// Folders whose names start with a dot are skipped (filemar's unfinished installs). Folders whose manifest repeats
/// an id seen before, in any case (the ids name folders, and Windows ignores case), get [`ManifestError::InvalidId`].
pub fn scan(plugins_dir: &Path) -> Vec<Installed> {
    let Ok(entries) = std::fs::read_dir(plugins_dir) else { return Vec::new() };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .collect();
    dirs.sort_unstable();
    let mut seen = std::collections::HashSet::new();
    dirs.into_iter()
        .map(|dir| {
            let manifest = Manifest::load(&dir).and_then(|m| {
                if seen.insert(m.id.to_ascii_lowercase()) { Ok(m) } else { Err(ManifestError::InvalidId(m.id)) }
            });
            Installed { dir, manifest }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_api::abi::API_MINOR_MIN;

    fn manifest(api: &str, platforms: &str) -> String {
        format!(
            "id = \"tags\"\nname = \"File tags\"\nversion = \"1.0.0\"\napi = \"{api}\"\nlibrary = \"tags\"\n\
             platforms = [{platforms}]\n"
        )
    }

    #[test]
    fn parse_accepts_a_minimal_manifest() {
        let m = Manifest::parse(&manifest("0.1", "\"linux\", \"windows\"")).expect("valid");
        assert_eq!((m.id.as_str(), m.api_version(), m.update_url), ("tags", Some((0, 1)), None));
        assert_eq!(m.update_key, None);
        let with_key = format!("{}update_key = \"ssh-ed25519 AAAA\"\n", manifest("0.1", "\"linux\""));
        assert_eq!(Manifest::parse(&with_key).expect("valid").update_key.as_deref(), Some("ssh-ed25519 AAAA"));
    }

    #[test]
    fn parse_ignores_unknown_fields_and_rejects_bad_ids() {
        let later = format!("{}extra = 1\n[future]\nkey = \"value\"\n", manifest("0.1", ""));
        assert_eq!(Manifest::parse(&later).map(|m| m.id), Ok("tags".into()));
        for id in ["no spaces", "..", ".hidden", "con"] {
            let bad_id = manifest("0.1", "").replace("\"tags\"\nname", &format!("\"{id}\"\nname"));
            assert_eq!(Manifest::parse(&bad_id), Err(ManifestError::InvalidId(id.into())));
        }
    }

    #[test]
    fn parse_reads_the_process_and_refuses_unknown_ones() {
        assert_eq!(Manifest::parse(&manifest("0.9", "")).map(|m| m.process), Ok(Process::Shared));
        let own = format!("{}process = \"own\"\n", manifest("0.9", ""));
        assert_eq!(Manifest::parse(&own).map(|m| m.process), Ok(Process::Own));
        let odd = format!("{}process = \"pool\"\n", manifest("0.9", ""));
        assert!(matches!(Manifest::parse(&odd), Err(ManifestError::Unreadable(_))));
    }

    #[test]
    fn parse_rejects_library_paths() {
        let text = manifest("0.1", "").replace("library = \"tags\"", "library = \"../evil\"");
        assert!(matches!(Manifest::parse(&text), Err(ManifestError::InvalidLibrary(_))));
    }

    #[test]
    fn newer_minor_is_incompatible() {
        let m =
            Manifest::parse(&manifest(&format!("{API_MAJOR}.{}", API_MINOR + 1), "\"linux\", \"windows\"")).unwrap();
        assert_eq!(m.check_compatible(), Err(Incompatible::NeedsNewerApi { major: API_MAJOR, minor: API_MINOR + 1 }));
    }

    #[test]
    fn minor_below_the_oldest_supported_is_incompatible() {
        let old = API_MINOR_MIN - 1;
        let m = Manifest::parse(&manifest(&format!("{API_MAJOR}.{old}"), "\"linux\", \"windows\"")).unwrap();
        assert_eq!(m.check_compatible(), Err(Incompatible::ApiTooOld { major: API_MAJOR, minor: old }));
    }

    #[test]
    fn every_minor_from_the_oldest_supported_on_is_compatible() {
        for minor in API_MINOR_MIN..=API_MINOR {
            let m = Manifest::parse(&manifest(&format!("{API_MAJOR}.{minor}"), "\"linux\", \"windows\"")).unwrap();
            assert_eq!(m.check_compatible(), Ok(()), "0.{minor}");
        }
    }

    #[test]
    fn other_platform_is_incompatible() {
        let m = Manifest::parse(&manifest(&format!("{API_MAJOR}.{API_MINOR}"), "\"plan9\"")).unwrap();
        assert_eq!(m.check_compatible(), Err(Incompatible::Platform));
    }

    #[test]
    fn scan_flags_duplicate_ids() {
        let root = tempfile::tempdir().unwrap();
        for name in ["a", "b"] {
            std::fs::create_dir(root.path().join(name)).unwrap();
            std::fs::write(root.path().join(name).join(MANIFEST_FILE), manifest("0.1", "\"linux\"")).unwrap();
        }
        let found = scan(root.path());
        assert!(found[0].manifest.is_ok() && found[1].manifest.is_err());
    }

    #[test]
    fn scan_flags_ids_that_differ_only_in_case() {
        let root = tempfile::tempdir().unwrap();
        for (name, id) in [("a", "tags"), ("b", "Tags")] {
            std::fs::create_dir(root.path().join(name)).unwrap();
            let text = manifest("0.1", "\"linux\"").replace("\"tags\"\nname", &format!("\"{id}\"\nname"));
            std::fs::write(root.path().join(name).join(MANIFEST_FILE), text).unwrap();
        }
        let found = scan(root.path());
        assert!(found[0].manifest.is_ok() && found[1].manifest.is_err());
    }

    #[test]
    fn scan_skips_hidden_folders() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join(".staging-1")).unwrap();
        assert!(scan(root.path()).is_empty());
    }
}
