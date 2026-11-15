//! Plugins in the self-test: only for the group `plugins` (`FILEMAR_BENCH_ONLY=plugins`), and only the test plugins
//! of the plugin host: the fault plugin (`crates/filemar-plugin-host/tests/fault-plugin`) and the fixture of API 0.9
//! (`tests/vfs-plugin`, in a host process of its own). They are installed into a plugin folder of their own below the temp folder, so the user's
//! plugins and their data stay untouched; the configuration's plugin settings are only read (nothing is saved in
//! this mode).
//!
//! Each library is `FILEMAR_BENCH_FAULT` / `FILEMAR_BENCH_VFS`, else `target/<fault|vfs>-plugin/debug/` next to the
//! running build (`cargo build --manifest-path crates/filemar-plugin-host/tests/<fault|vfs>-plugin/Cargo.toml
//! --target-dir target/<fault|vfs>-plugin`).

use crate::shared::Shared;
use gpui::{App, BorrowAppContext as _};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The plugin id the fault plugin gets here.
pub const FAULT_ID: &str = "fault";
/// The plugin id the fixture of API 0.9 gets here.
pub const VFS_ID: &str = "vfs";

/// A test plugin: its id, its name, its crate's folder below `tests/` (and its target folder), the variable that
/// names its library.
struct TestPlugin {
    id: &'static str,
    name: &'static str,
    folder: &'static str,
    variable: &'static str,
    /// The API minor its manifest declares: the fault plugin keeps the virtual folders of API 0.8 (no scheme).
    api_minor: u16,
    /// `process` of its manifest: the fixture runs in a host process of its own, the fault plugin in the shared one.
    process: &'static str,
}

const PLUGINS: [TestPlugin; 2] = [
    TestPlugin {
        id: FAULT_ID,
        name: "Fault",
        folder: "fault-plugin",
        variable: "FILEMAR_BENCH_FAULT",
        api_minor: filemar_plugin_api::abi::API_MINOR_MIN,
        process: "shared",
    },
    TestPlugin {
        id: VFS_ID,
        name: "VFS",
        folder: "vfs-plugin",
        variable: "FILEMAR_BENCH_VFS",
        api_minor: filemar_plugin_api::abi::API_MINOR,
        process: "own",
    },
];

/// Why the fault plugin and the fixture could not be installed (`None`: it was, or the group does not run).
static FAILED: [OnceLock<String>; 2] = [OnceLock::new(), OnceLock::new()];

/// Why the fault plugin is not there, for the check's log.
pub fn failed() -> Option<&'static str> {
    FAILED[0].get().map(String::as_str)
}

/// Why the fixture of API 0.9 is not there, for the check's log.
pub fn vfs_failed() -> Option<&'static str> {
    FAILED[1].get().map(String::as_str)
}

/// Whether the self-test runs the group `plugins`.
pub fn wanted() -> bool {
    let (groups, _) = super::scenarios::selected();
    groups.iter().any(|g| super::scenarios::NAMES.iter().any(|(n, x)| *n == "plugins" && x == g))
}

/// The library of the test plugin `p`.
fn library(p: &TestPlugin) -> PathBuf {
    if let Some(path) = std::env::var_os(p.variable).filter(|v| !v.is_empty()) {
        return PathBuf::from(path);
    }
    use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
    let exe = std::env::current_exe().unwrap_or_default();
    // target/<profile>/filemar → target/<folder>/debug/
    let target = exe.parent().and_then(Path::parent).unwrap_or(Path::new("."));
    target.join(p.folder).join("debug").join(format!("{DLL_PREFIX}{}{DLL_SUFFIX}", crate_library(p)))
}

/// The library's name without prefix and suffix: `filemar_fault_plugin`.
fn crate_library(p: &TestPlugin) -> String {
    format!("filemar_{}", p.folder.replace('-', "_"))
}

/// Installs the test plugins into `plugintest-config` in filemar's own temporary folder and points the plugins
/// there; plugin updates are not checked. Call before `plugins::pump::start`.
pub fn install(cx: &mut App) {
    let root = filemar_platform::temp::dir().unwrap_or_else(|_| std::env::temp_dir()).join("plugintest-config");
    let _ = std::fs::remove_dir_all(&root);
    for (p, failed) in PLUGINS.iter().zip(&FAILED) {
        if let Err(e) = write_plugin(&root, p) {
            let _ = failed.set(e);
        }
    }
    cx.update_global::<Shared, _>(|s, _| {
        s.settings.check_plugin_updates = false;
        for p in &PLUGINS {
            s.settings.plugins_off.remove(p.id);
        }
        s.plugins.use_folders(root.join("plugins"), root.join("plugin-data"));
    });
}

fn write_plugin(root: &Path, p: &TestPlugin) -> Result<(), String> {
    let library = library(p);
    if !library.is_file() {
        return Err(format!(
            "no {} plugin at {} (build it, or set {}; see docs/bench-mode.md)",
            p.folder,
            library.display(),
            p.variable
        ));
    }
    let dir = root.join("plugins").join(p.id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(root.join("plugin-data")).map_err(|e| e.to_string())?;
    let manifest = format!(
        "id = \"{}\"\nname = \"{}\"\nversion = \"0.0.0\"\napi = \"{}.{}\"\nlibrary = \"{}\"\nplatforms = \
         [\"linux\", \"windows\"]\nprocess = \"{}\"\n",
        p.id,
        p.name,
        filemar_plugin_api::abi::API_MAJOR,
        p.api_minor,
        crate_library(p),
        p.process
    );
    std::fs::write(dir.join(filemar_plugin_host::manifest::MANIFEST_FILE), manifest).map_err(|e| e.to_string())?;
    let name = library.file_name().ok_or("no library file name")?;
    std::fs::copy(&library, dir.join(name)).map_err(|e| format!("copying the {} plugin: {e}", p.folder))?;
    Ok(())
}
