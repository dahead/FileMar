//! Updates of plugins: a plugin's manifest names an `update_url`, a JSON file listing its newest version and one
//! package (a ZIP with the plugin's folder) per target (`docs/plugins.md`):
//!
//! ```json
//! { "version": "1.2.0", "notes": "…",
//!   "packages": { "linux-x86_64": { "url": "tags-1.2.0-linux-x86_64.zip", "sha256": "…", "size": 123 } } }
//! ```
//!
//! Package addresses are relative to the update file, like those of filemar's own releases.

use super::{Version, check_package_address, resolve};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct UpdateFile {
    version: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    packages: BTreeMap<String, PluginPackage>,
}

/// A plugin's package for one target.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct PluginPackage {
    /// Address of the ZIP, absolute or relative to the update file.
    pub url: String,
    /// SHA-256 of the ZIP (lowercase hex; compared case-insensitively).
    pub sha256: String,
    /// Size in bytes; a download that is larger is refused.
    #[serde(default)]
    pub size: u64,
}

/// A newer version of a plugin, with the package for this target (address already resolved).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginRelease {
    pub version: Version,
    pub notes: String,
    pub package: PluginPackage,
}

/// Reads a plugin's update file found at `location`. `Ok(None)`: not newer than `installed`, or no package for
/// `target` (a plugin need not support every platform).
pub fn parse(text: &str, location: &str, target: &str, installed: Version) -> Result<Option<PluginRelease>, String> {
    let file: UpdateFile =
        serde_json::from_str(text).map_err(|e| crate::tf!("The update information is damaged: {}", e))?;
    let version = Version::parse(&file.version)
        .ok_or_else(|| crate::tf!("Invalid version in the update information: “{}”", file.version))?;
    if version <= installed {
        return Ok(None);
    }
    let Some(mut package) = file.packages.get(target).cloned() else { return Ok(None) };
    if package.url.trim().is_empty() || package.sha256.trim().is_empty() {
        return Err(crate::i18n::t("The update information contains no download address or checksum.").to_owned());
    }
    package.url = resolve(location, package.url.trim());
    check_package_address(location, &package.url)?;
    Ok(Some(PluginRelease { version, notes: file.notes, package }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"{ "version": "1.2.0", "notes": "Faster",
        "packages": { "linux-x86_64": { "url": "tags-1.2.0.zip", "sha256": "AB12" } } }"#;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn newer_version_resolves_the_package_next_to_the_file() {
        let release = parse(FILE, "https://example.org/tags/update.json", "linux-x86_64", v("1.1")).unwrap().unwrap();
        assert_eq!(
            (release.version, release.package.url.as_str()),
            (v("1.2.0"), "https://example.org/tags/tags-1.2.0.zip")
        );
    }

    #[test]
    fn same_version_is_no_update() {
        assert_eq!(parse(FILE, "/srv/update.json", "linux-x86_64", v("1.2.0")), Ok(None));
    }

    #[test]
    fn other_target_is_no_update() {
        assert_eq!(parse(FILE, "/srv/update.json", "windows-x86_64", v("1.0")), Ok(None));
    }

    #[test]
    fn a_web_file_may_not_name_local_or_unencrypted_packages() {
        for url in ["http://example.org/t.zip", "/etc/t.zip", "\\\\server\\share\\t.zip", "file:///tmp/t.zip"] {
            let text = FILE.replace("tags-1.2.0.zip", &url.replace('\\', "\\\\"));
            assert!(parse(&text, "https://example.org/update.json", "linux-x86_64", v("1.0")).is_err(), "{url}");
        }
        // An update file on a share names the package next to it.
        let release = parse(FILE, "/srv/plugins/update.json", "linux-x86_64", v("1.0")).unwrap().unwrap();
        assert_eq!(std::path::Path::new(&release.package.url), std::path::Path::new("/srv/plugins/tags-1.2.0.zip"));
    }

    #[test]
    fn missing_checksum_is_refused() {
        let text = FILE.replace("\"AB12\"", "\"\"");
        assert!(parse(&text, "/srv/update.json", "linux-x86_64", v("1.0")).is_err());
    }
}
