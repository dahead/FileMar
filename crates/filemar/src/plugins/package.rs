//! Plugin files on disk (worker threads only): unpacking a plugin package into a staging folder inside the plugin
//! folder, swapping it in for the installed copy, downloading an update. Staging and leftover folders start with a
//! dot, which the folder scan skips; leftovers of an interrupted install are removed at the next start.
//!
//! A package is a ZIP holding the plugin's folder (`plugin.toml` and the library) at its root or in one folder, or
//! the `plugin.toml` of an unpacked plugin (its folder is copied).

use crate::update::fetch::Limited;
use filemar_core::control::Control;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_core::update;
use filemar_core::update::plugin::PluginRelease;
use filemar_platform::Platform;
use filemar_plugin_host::manifest::{MANIFEST_FILE, Manifest};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

const STAGING: &str = ".staging-";
const OLD: &str = ".old-";
const DOWNLOAD: &str = ".download-";

/// A plugin unpacked into the plugin folder, not installed yet.
#[derive(Debug)]
pub struct Staged {
    /// The staging folder (removed after installing or discarding).
    root: PathBuf,
    /// The folder holding `plugin.toml` (`root` or a folder in it).
    dir: PathBuf,
    pub manifest: Manifest,
}

impl Staged {
    /// Removes the staging folder (the user did not install it).
    pub fn discard(self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A new folder `<plugins>/<prefix><pid>-<n>` name (not created).
fn temp_path(plugins: &Path, prefix: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    plugins.join(format!("{prefix}{}-{n}", std::process::id()))
}

/// Unpacks `source` (a plugin ZIP or a `plugin.toml`) into a staging folder below `plugins` and checks that the
/// plugin can run here.
pub fn stage(source: &Path, plugins: &Path) -> Result<Staged, String> {
    let name = source.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let is_zip = name.ends_with(".zip");
    if !is_zip && name != MANIFEST_FILE {
        return Err(t("Choose the plugin's ZIP file or its plugin.toml.").to_owned());
    }
    fs::create_dir_all(plugins).map_err(|e| e.to_string())?;
    let root = temp_path(plugins, STAGING);
    let staged = if is_zip { unzip(source, &root) } else { copy_folder(source, &root) }.and_then(|()| check(&root));
    if staged.is_err() {
        let _ = fs::remove_dir_all(&root);
    }
    staged.map(|(dir, manifest)| Staged { root, dir, manifest })
}

fn unzip(zip: &Path, root: &Path) -> Result<(), String> {
    let files = filemar_platform::current().files();
    let result = filemar_core::archive::extract(zip, &[], root, false, &Control::new(), files.as_ref())
        .map_err(|e| e.to_string())?;
    match result.errors.first() {
        Some((path, e)) => Err(format!("{path}: {e}")),
        None => Ok(()),
    }
}

/// Copies the folder of `manifest` (files and subfolders, no links) to `root/plugin`.
fn copy_folder(manifest: &Path, root: &Path) -> Result<(), String> {
    let from = manifest.parent().ok_or_else(|| t("The plugin's folder cannot be read.").to_owned())?;
    copy_tree(from, &root.join("plugin")).map_err(|e| e.to_string())
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Finds `plugin.toml` in `root` or its only folder and checks the plugin.
fn check(root: &Path) -> Result<(PathBuf, Manifest), String> {
    let dir = if root.join(MANIFEST_FILE).is_file() {
        root.to_owned()
    } else {
        let folders: Vec<PathBuf> = fs::read_dir(root)
            .map_err(|e| e.to_string())?
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .collect();
        match &folders[..] {
            [only] if only.join(MANIFEST_FILE).is_file() => only.clone(),
            _ => return Err(t("This is not a filemar plugin: it has no plugin.toml.").to_owned()),
        }
    };
    let manifest = Manifest::load(&dir).map_err(|e| e.to_string())?;
    if let Err(why) = manifest.check_compatible() {
        return Err(super::incompatible_text(why));
    }
    let library = manifest.library_path(&dir);
    if !library.is_file() {
        let name = library.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        return Err(tf!("The plugin's library {} is missing.", name));
    }
    Ok((dir, manifest))
}

/// Puts `staged` in place at `target` (a plugin's folder), replacing what is there. The plugin host must not run.
pub fn install(staged: Staged, target: &Path) -> Result<(), String> {
    let plugins = target.parent().unwrap_or(target);
    let old = target.exists().then(|| temp_path(plugins, OLD));
    if let Some(old) = &old {
        fs::rename(target, old).map_err(|e| e.to_string())?;
    }
    if let Err(e) = fs::rename(&staged.dir, target) {
        if let Some(old) = &old {
            let _ = fs::rename(old, target);
        }
        staged.discard();
        return Err(e.to_string());
    }
    if let Some(old) = old {
        let _ = fs::remove_dir_all(old);
    }
    if staged.root != staged.dir {
        let _ = fs::remove_dir_all(&staged.root);
    }
    Ok(())
}

/// Moves an installed plugin's folder to the trash. The plugin host must not run.
pub fn remove(platform: &dyn Platform, dir: &Path) -> Result<(), String> {
    match platform.trash().trash(&[dir.to_owned()]).into_iter().next() {
        Some((_, e)) => Err(e),
        None => Ok(()),
    }
}

/// Removes what an interrupted install left behind in `plugins`.
pub fn clean_leftovers(plugins: &Path) {
    let Ok(entries) = fs::read_dir(plugins) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if [STAGING, OLD, DOWNLOAD].iter().any(|p| name.starts_with(p)) {
            let path = entry.path();
            let _ = if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) };
        }
    }
}

/// Downloads `release`'s package, checks its checksum and stages it; it must be plugin `id`.
pub fn fetch_update(
    platform: &dyn Platform,
    release: &PluginRelease,
    id: &str,
    plugins: &Path,
) -> Result<Staged, String> {
    fs::create_dir_all(plugins).map_err(|e| e.to_string())?;
    let zip = temp_path(plugins, DOWNLOAD).with_extension("zip");
    let staged = download(platform, &release.package.url, &zip, update::size_limit(release.package.size))
        .and_then(|()| verify(&zip, &release.package.sha256))
        .and_then(|()| stage(&zip, plugins));
    let _ = fs::remove_file(&zip);
    let staged = staged?;
    if staged.manifest.id != id {
        let other = staged.manifest.id.clone();
        staged.discard();
        return Err(tf!("The download is another plugin (“{}”).", other));
    }
    Ok(staged)
}

fn download(platform: &dyn Platform, url: &str, to: &Path, limit: u64) -> Result<(), String> {
    update::check_address(url)?;
    let file = fs::File::create(to).map_err(|e| e.to_string())?;
    let mut out = Limited::new(std::io::BufWriter::new(file), limit);
    if update::is_web(url) {
        platform.download(url, &mut out, &Control::new()).map_err(|e| e.to_string())?;
    } else {
        let mut from = fs::File::open(url).map_err(|e| e.to_string())?;
        std::io::copy(&mut from, &mut out).map_err(|e| e.to_string())?;
    }
    std::io::Write::flush(&mut out).map_err(|e| e.to_string())
}

fn verify(zip: &Path, sha256: &str) -> Result<(), String> {
    let actual = filemar_core::hash::sha256_file(zip, &Control::new(), &mut |_| {}).map_err(|e| e.to_string())?;
    if actual.eq_ignore_ascii_case(sha256.trim()) {
        Ok(())
    } else {
        Err(t("The download is damaged (wrong checksum) and was not installed.").to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_plugin(dir: &Path, id: &str, version: &str) {
        fs::create_dir_all(dir).unwrap();
        let api = format!("{}.{}", filemar_plugin_api::abi::API_MAJOR, filemar_plugin_api::abi::API_MINOR);
        let text = format!(
            "id = \"{id}\"\nname = \"Test\"\nversion = \"{version}\"\napi = \"{api}\"\nlibrary = \"t\"\n\
             platforms = [\"linux\", \"windows\"]\n"
        );
        fs::write(dir.join(MANIFEST_FILE), text).unwrap();
        let lib = format!("{}t{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
        fs::write(dir.join(lib), b"lib").unwrap();
    }

    #[test]
    fn staged_manifest_replaces_the_installed_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let plugins = tmp.path().join("plugins");
        write_plugin(&plugins.join("t"), "t", "1.0.0");
        write_plugin(&tmp.path().join("new"), "t", "2.0.0");
        let staged = stage(&tmp.path().join("new").join(MANIFEST_FILE), &plugins).unwrap();
        install(staged, &plugins.join("t")).unwrap();
        assert_eq!(Manifest::load(&plugins.join("t")).unwrap().version, "2.0.0");
        assert_eq!(fs::read_dir(&plugins).unwrap().count(), 1);
    }

    #[test]
    fn missing_library_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        write_plugin(&src, "t", "1.0.0");
        for entry in fs::read_dir(&src).unwrap().flatten() {
            if entry.file_name() != MANIFEST_FILE {
                fs::remove_file(entry.path()).unwrap();
            }
        }
        let plugins = tmp.path().join("plugins");
        assert!(stage(&src.join(MANIFEST_FILE), &plugins).is_err());
        assert_eq!(fs::read_dir(&plugins).unwrap().count(), 0);
    }

    #[test]
    fn other_files_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(stage(&tmp.path().join("libt.so"), &tmp.path().join("plugins")).is_err());
    }

    #[test]
    fn leftovers_are_cleaned() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join(".staging-1-1")).unwrap();
        fs::write(tmp.path().join(".download-1-2.zip"), b"").unwrap();
        fs::create_dir(tmp.path().join("kept")).unwrap();
        clean_leftovers(tmp.path());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }
}
