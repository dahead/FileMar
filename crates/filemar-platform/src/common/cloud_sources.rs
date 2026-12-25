//! Where a system finds the folders sync clients keep: one [`CloudSource`] per place that knows of some (a client's
//! configuration file, a registry key, a folder of the system), and [`CloudSources`], the ones of a system in their
//! order.

use crate::types::Location;
use filemar_fs::path::{LocalPath, PathCase};

/// A place that knows folders of sync clients.
pub(crate) trait CloudSource: Send + Sync {
    /// The folders it knows that exist, as the navigation pane lists them. Fast: never waits for a server.
    fn folders(&self) -> Vec<Location>;

    /// Whether all that lies below its folders is its own as well, so that no later source lists a folder in there.
    fn owns_subfolders(&self) -> bool {
        false
    }
}

/// The cloud sources of a system. A folder several of them know keeps its first entry.
pub struct CloudSources {
    case: PathCase,
    sources: Vec<Box<dyn CloudSource>>,
}

impl CloudSources {
    /// `sources` in their order; `case`: how the system compares paths.
    pub(crate) fn new(case: PathCase, sources: Vec<Box<dyn CloudSource>>) -> CloudSources {
        CloudSources { case, sources }
    }

    /// The folders of all sources, each once.
    pub fn folders(&self) -> Vec<Location> {
        let mut result: Vec<Location> = Vec::new();
        let mut owned: Vec<LocalPath> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for source in &self.sources {
            let mut folders = source.folders();
            folders.retain(|f| {
                !owned.iter().any(|o| self.case.is_under(&f.path, o)) && seen.insert(self.case.path_key(&f.path))
            });
            if source.owns_subfolders() {
                owned.extend(folders.iter().map(|f| f.path.clone()));
            }
            result.extend(folders);
        }
        result
    }
}
