//! Loading a plugin library and finding its entry points.

use filemar_plugin_api::abi::{self, INIT_SYMBOL, InitFn, VERSION_SYMBOL, VersionFn};
use std::path::Path;
use std::sync::Arc;

/// A loaded plugin library (or, in tests, a plugin compiled into the host).
pub struct Module {
    pub init: InitFn,
    /// Packed API version the plugin was built against.
    pub api_version: u32,
    /// Keeps the library mapped while `init` and the plugin's tables are in use; dropped last.
    _library: Option<libloading::Library>,
}

impl Module {
    /// A plugin linked into this process (tests).
    pub fn linked(init: InitFn) -> Module {
        Module { init, api_version: abi::API_VERSION, _library: None }
    }

    /// A plugin linked into this process that says it was built for minor version `minor` (tests).
    #[cfg(test)]
    pub fn linked_as(init: InitFn, minor: u16) -> Module {
        Module { init, api_version: abi::pack_version(abi::API_MAJOR, minor), _library: None }
    }

    /// Whether this host can run a plugin built for the module's API version.
    pub fn check_version(&self) -> Result<(), String> {
        let (major, minor) = abi::unpack_version(self.api_version);
        if abi::host_runs(major, minor) {
            Ok(())
        } else {
            Err(format!("built for plugin API {major}.{minor}, this filemar has {}.{}", abi::API_MAJOR, abi::API_MINOR))
        }
    }
}

/// Turns a library path into a [`Module`].
pub type Loader = Arc<dyn Fn(&Path) -> Result<Module, String> + Send + Sync>;

/// The real loader: maps the library with the OS loader.
pub fn library_loader() -> Loader {
    Arc::new(load_library)
}

fn load_library(path: &Path) -> Result<Module, String> {
    // SAFETY: mapping the library runs its initializers. Plugins are native code the user chose to install and run
    // with full rights by design; a crash here takes down only this host process.
    let library = unsafe { libloading::Library::new(path) }.map_err(|e| e.to_string())?;
    // SAFETY: the symbols are declared with these signatures by the plugin ABI; the pointers are only used while
    // `library` stays loaded (it is kept in the module).
    let (version, init) = unsafe {
        let version = *library.get::<VersionFn>(VERSION_SYMBOL).map_err(|e| e.to_string())?;
        let init = *library.get::<InitFn>(INIT_SYMBOL).map_err(|e| e.to_string())?;
        (version, init)
    };
    // SAFETY: an exported function without arguments, see above.
    let api_version = unsafe { version() };
    Ok(Module { init, api_version, _library: Some(library) })
}
