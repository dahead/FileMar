//! Plugins in the self-test: only for the group `plugins` (`FILEMAR_BENCH_ONLY=plugins`), and only the fault plugin
//! (`crates/filemar-plugin-host/tests/fault-plugin`). It is installed into a plugin folder of its own below the
//! temp folder, so the user's plugins and their data stay untouched; the configuration's plugin settings are only
//! read (nothing is saved in this mode).
//!
//! The library is `FILEMAR_BENCH_FAULT`, else `target/fault-plugin/debug/` next to the running build (`cargo build
//! --manifest-path crates/filemar-plugin-host/tests/fault-plugin/Cargo.toml --target-dir target/fault-plugin`).

use crate::shared::Shared;
use gpui::{App, BorrowAppContext as _};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The plugin id the fault plugin gets here.
pub const FAULT_ID: &str = "fault";

/// Why the fault plugin could not be installed (`None`: it was, or the group does not run).
static FAILED: OnceLock<String> = OnceLock::new();

/// Why the fault plugin is not there, for the check's log.
pub fn failed() -> Option<&'static str> {
    FAILED.get().map(String::as_str)
}

/// Whether the self-test runs the group `plugins`.
pub fn wanted() -> bool {
    let (groups, _) = super::scenarios::selected();
    groups.iter().any(|g| super::scenarios::NAMES.iter().any(|(n, x)| *n == "plugins" && x == g))
}

/// The fault plugin's library.
fn library() -> PathBuf {
    if let Some(path) = std::env::var_os("FILEMAR_BENCH_FAULT").filter(|v| !v.is_empty()) {
        return PathBuf::from(path);
    }
    use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
    let exe = std::env::current_exe().unwrap_or_default();
    // target/<profile>/filemar → target/fault-plugin/debug/
    let target = exe.parent().and_then(Path::parent).unwrap_or(Path::new("."));
    target.join("fault-plugin").join("debug").join(format!("{DLL_PREFIX}filemar_fault_plugin{DLL_SUFFIX}"))
}

/// Installs the fault plugin into `plugintest-config` in filemar's own temporary folder and points the plugins there; plugin updates
/// are not checked. Call before `plugins::pump::start`.
pub fn install(cx: &mut App) {
    let root = filemar_platform::temp::dir().unwrap_or_else(|_| std::env::temp_dir()).join("plugintest-config");
    match write_plugin(&root) {
        Ok(()) => cx.update_global::<Shared, _>(|s, _| {
            s.settings.check_plugin_updates = false;
            s.settings.plugins_off.remove(FAULT_ID);
            s.plugins.use_folders(root.join("plugins"), root.join("plugin-data"));
        }),
        Err(e) => {
            let _ = FAILED.set(e);
        }
    }
}

fn write_plugin(root: &Path) -> Result<(), String> {
    let library = library();
    if !library.is_file() {
        return Err(format!(
            "no fault plugin at {} (build it, or set FILEMAR_BENCH_FAULT; see docs/bench-mode.md)",
            library.display()
        ));
    }
    let _ = std::fs::remove_dir_all(root);
    let dir = root.join("plugins").join(FAULT_ID);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(root.join("plugin-data")).map_err(|e| e.to_string())?;
    let manifest = format!(
        "id = \"{FAULT_ID}\"\nname = \"Fault\"\nversion = \"0.0.0\"\napi = \"{}.{}\"\nlibrary = \
         \"filemar_fault_plugin\"\nplatforms = [\"linux\", \"windows\"]\n",
        filemar_plugin_api::abi::API_MAJOR,
        filemar_plugin_api::abi::API_MINOR
    );
    std::fs::write(dir.join(filemar_plugin_host::manifest::MANIFEST_FILE), manifest).map_err(|e| e.to_string())?;
    let name = library.file_name().ok_or("no library file name")?;
    std::fs::copy(&library, dir.join(name)).map_err(|e| format!("copying the fault plugin: {e}"))?;
    Ok(())
}
