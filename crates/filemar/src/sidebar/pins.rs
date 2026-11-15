//! The system's pinned folders (Windows: Explorer's Quick access) for the Pinned section, where the platform has
//! them (`Capabilities::system_pins`). They are read on a worker at start and after filemar pins or unpins a folder;
//! the windows are repainted when a new list is there. Elsewhere Pinned is filemar's own list in the settings.

use crate::shared::Repaint;
use filemar_platform::Platform;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// One reading of the pinned folders.
#[derive(Default)]
pub struct PinState {
    /// `None`: the platform has no system pins (or they are not read yet).
    pub folders: Option<Vec<PathBuf>>,
    /// Bumped with every new reading (the navigation pane rebuilds its rows).
    pub version: u64,
    /// Why the last pin or unpin failed.
    pub error: Option<String>,
}

pub struct SystemPins {
    platform: &'static dyn Platform,
    state: Arc<Mutex<Arc<PinState>>>,
    repaint: Repaint,
}

impl SystemPins {
    pub fn start(platform: &'static dyn Platform, repaint: Repaint) -> Self {
        let pins = Self { platform, state: Arc::default(), repaint };
        if platform.capabilities().system_pins {
            pins.read(Vec::new(), true);
        }
        pins
    }

    /// Whether Pinned shows the system's pinned folders.
    pub fn active(&self) -> bool {
        self.platform.capabilities().system_pins
    }

    pub fn snapshot(&self) -> Arc<PinState> {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Whether `path` is among the pinned folders (`case`: how paths compare on this platform).
    pub fn contains(&self, path: &Path, case: filemar_core::paths::PathCase) -> bool {
        let key = case.path_key(path);
        self.snapshot().folders.as_ref().is_some_and(|f| f.iter().any(|p| case.path_key(p) == key))
    }

    /// Pins or unpins `path` in the system's file manager, then reads the list again.
    pub fn set(&self, path: PathBuf, pin: bool) {
        self.read(vec![path], pin);
    }

    /// Pins or unpins every folder of `paths` (an import), then reads the list again.
    pub fn set_many(&self, paths: Vec<PathBuf>, pin: bool) {
        self.read(paths, pin);
    }

    /// Reads the pinned folders on a worker (after pinning / unpinning `change`; the first error is kept).
    fn read(&self, change: Vec<PathBuf>, pin: bool) {
        let (platform, state, repaint) = (self.platform, self.state.clone(), self.repaint.clone());
        let job = move || {
            let mut error = None;
            for path in change {
                if let Err(e) = platform.set_system_pinned(&path, pin) {
                    let name = path.to_string_lossy().into_owned();
                    error.get_or_insert(if pin {
                        filemar_core::tf!("Cannot pin {}: {}", name, e)
                    } else {
                        filemar_core::tf!("Cannot unpin {}: {}", name, e)
                    });
                }
            }
            let folders = platform.system_pinned_folders();
            if let Ok(mut s) = state.lock() {
                let version = s.version + 1;
                *s = Arc::new(PinState { folders: Some(folders), version, error });
            }
            repaint();
        };
        if let Err(e) = std::thread::Builder::new().name("system-pins".into()).spawn(job) {
            eprintln!("filemar: cannot start the system-pins thread: {e}");
        }
    }
}
