//! The plugins that come with filemar. They live in the program's plugin folder
//! ([`filemar_core::update::bundled_plugins_dir`]: `plugins` next to the program, `<prefix>/lib/filemar/plugins` for
//! a program in a `bin` folder), are replaced together with the program (installers, self-update) and so always fit
//! its plugin API. They are off until the user turns them on – or the setup turned them all on: `setup.toml` in that
//! folder with `enabled = true` (written by `install.sh --enable-plugins` / `install.ps1 -EnablePlugins`). A copy of
//! one of them in the user's plugin folder (a plugin update, or added by the user) is used instead while it is at
//! least as new; like every plugin in the user's folder it runs unless turned off.

use filemar_core::update::Version;
use filemar_plugin_host::manifest::{self, Installed, MANIFEST_FILE};
use std::path::Path;

/// The file in the program's plugin folder that holds the setup's choice.
pub const SETUP_FILE: &str = "setup.toml";

/// Where an installed plugin comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Added by the user (the user's plugin folder).
    Added,
    /// Comes with filemar (the program's plugin folder): cannot be removed, off unless turned on.
    Bundled,
    /// A newer copy of a plugin that comes with filemar in the user's plugin folder (a plugin update): runs unless
    /// turned off; removing it brings back the one that comes with filemar.
    Update,
}

impl Source {
    /// Whether the plugin's id comes with filemar.
    pub fn ships(self) -> bool {
        self != Source::Added
    }
}

/// The plugins of both folders.
pub struct Scan {
    /// Sorted by folder name; one entry per plugin id.
    pub plugins: Vec<(Installed, Source)>,
    /// The setup turned the plugins that come with filemar on.
    pub bundled_on: bool,
}

impl Scan {
    /// Only plugins the user added.
    pub fn added(plugins: Vec<Installed>) -> Scan {
        Scan { plugins: plugins.into_iter().map(|p| (p, Source::Added)).collect(), bundled_on: false }
    }
}

/// Reads the user's plugin folder `user` and the program's plugin folder `bundled` (blocking: call on a worker).
pub fn scan(user: &Path, bundled: Option<&Path>) -> Scan {
    let mut out = Scan::added(manifest::scan(user));
    let Some(bundled) = bundled else { return out };
    out.bundled_on = setup_turns_on(bundled);
    for shipped in manifest::scan(bundled) {
        // A folder without a manifest is no plugin (a self-update writes a new plugin's files before it swaps them in).
        if !shipped.dir.join(MANIFEST_FILE).is_file() {
            continue;
        }
        let user_copy = shipped.manifest.as_ref().ok().and_then(|m| {
            out.plugins.iter().position(|(p, _)| p.manifest.as_ref().is_ok_and(|u| u.id.eq_ignore_ascii_case(&m.id)))
        });
        match user_copy {
            Some(i) if prefer_user(&out.plugins[i].0, &shipped) => out.plugins[i].1 = Source::Update,
            // An older update stays in the user's folder unused: the newer plugin that comes with filemar runs.
            Some(i) => out.plugins[i] = (shipped, Source::Bundled),
            None => out.plugins.push((shipped, Source::Bundled)),
        }
    }
    out.plugins.sort_by(|(a, _), (b, _)| a.dir.file_name().cmp(&b.dir.file_name()));
    out
}

/// Whether the user's copy of a plugin that comes with filemar runs instead of it: when it can run here and is at
/// least as new (or the one that comes with filemar cannot run).
fn prefer_user(user: &Installed, shipped: &Installed) -> bool {
    let (Ok(user), Ok(shipped)) = (&user.manifest, &shipped.manifest) else { return false };
    if user.check_compatible().is_err() {
        return false;
    }
    let version = |v: &str| Version::parse(v).unwrap_or_default();
    shipped.check_compatible().is_err() || version(&user.version) >= version(&shipped.version)
}

/// Whether `setup.toml` in the program's plugin folder says `enabled = true`.
fn setup_turns_on(bundled: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(bundled.join(SETUP_FILE)) else { return false };
    text.lines().any(|line| {
        let line = line.split('#').next().unwrap_or_default();
        line.split_once('=').is_some_and(|(key, value)| key.trim() == "enabled" && value.trim() == "true")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn plugin(root: &Path, folder: &str, id: &str, version: &str, api: &str) {
        let dir = root.join(folder);
        fs::create_dir_all(&dir).unwrap();
        let text = format!(
            "id = \"{id}\"\nname = \"{id}\"\nversion = \"{version}\"\napi = \"{api}\"\nlibrary = \"x\"\n\
             platforms = [\"linux\", \"windows\"]\n"
        );
        fs::write(dir.join(MANIFEST_FILE), text).unwrap();
    }

    fn api() -> String {
        format!("{}.{}", filemar_plugin_api::abi::API_MAJOR, filemar_plugin_api::abi::API_MINOR)
    }

    fn sources(scan: &Scan) -> Vec<(String, Source)> {
        let name = |p: &Installed| p.dir.parent().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        scan.plugins
            .iter()
            .map(|(p, s)| (format!("{}/{}", name(p), p.dir.file_name().unwrap().display()), *s))
            .collect()
    }

    #[test]
    fn bundled_plugins_join_the_users_and_a_newer_update_wins() {
        let root = tempfile::tempdir().unwrap();
        let (user, bundled) = (root.path().join("user"), root.path().join("bundled"));
        plugin(&user, "mine", "mine", "1.0.0", &api());
        plugin(&user, "git", "git", "1.4.0", &api());
        plugin(&user, "tags", "tags", "1.0.0", &api());
        plugin(&bundled, "git", "git", "1.3.0", &api());
        plugin(&bundled, "tags", "tags", "1.2.0", &api());
        plugin(&bundled, "dupes", "dupes", "1.0.0", &api());
        fs::create_dir_all(bundled.join("half-updated")).unwrap();
        let scan = scan(&user, Some(&bundled));
        let want = [
            ("bundled/dupes", Source::Bundled),
            ("user/git", Source::Update),
            ("user/mine", Source::Added),
            ("bundled/tags", Source::Bundled),
        ];
        assert_eq!(sources(&scan), want.map(|(n, s)| (n.to_owned(), s)));
        assert!(!scan.bundled_on);
    }

    #[test]
    fn an_update_that_cannot_run_leaves_the_bundled_plugin() {
        let root = tempfile::tempdir().unwrap();
        let (user, bundled) = (root.path().join("user"), root.path().join("bundled"));
        plugin(&user, "git", "git", "2.0.0", "0.1");
        plugin(&bundled, "git", "git", "1.3.0", &api());
        assert_eq!(sources(&scan(&user, Some(&bundled))), [("bundled/git".to_owned(), Source::Bundled)]);
    }

    #[test]
    fn the_setup_file_turns_the_bundled_plugins_on() {
        let root = tempfile::tempdir().unwrap();
        let bundled = root.path().join("bundled");
        plugin(&bundled, "git", "git", "1.3.0", &api());
        fs::write(bundled.join(SETUP_FILE), "# written by install.sh\nenabled = true\n").unwrap();
        assert!(scan(&root.path().join("user"), Some(&bundled)).bundled_on);
        fs::write(bundled.join(SETUP_FILE), "enabled = false\n").unwrap();
        assert!(!scan(&root.path().join("user"), Some(&bundled)).bundled_on);
    }
}
