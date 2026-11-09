//! The system's bookmarks (Linux: the GTK bookmarks) for the Bookmarks section and Settings → Bookmarks, where the
//! platform has them (`Capabilities::bookmarks`). Read on a worker at start, when the settings page opens and after
//! filemar changed them; the windows are repainted when a new list is there.

use crate::shared::Repaint;
use filemar_platform::{BookmarkEdit, Location, Platform};
use std::sync::{Arc, Mutex};

/// One reading of the bookmarks.
#[derive(Default)]
pub struct BookmarkState {
    pub entries: Vec<Location>,
    /// Bumped with every new reading (the navigation pane rebuilds its rows).
    pub version: u64,
    /// Why the last change failed.
    pub error: Option<String>,
}

pub struct SystemBookmarks {
    platform: &'static dyn Platform,
    state: Arc<Mutex<Arc<BookmarkState>>>,
    /// Held by a worker while it edits and reads the file, so quick changes in a row never interleave.
    file: Arc<Mutex<()>>,
    repaint: Repaint,
}

impl SystemBookmarks {
    pub fn start(platform: &'static dyn Platform, repaint: Repaint) -> Self {
        let bookmarks = Self { platform, state: Arc::default(), file: Arc::default(), repaint };
        bookmarks.refresh();
        bookmarks
    }

    /// Whether the platform has bookmarks filemar lists and edits.
    pub fn active(&self) -> bool {
        self.platform.capabilities().bookmarks
    }

    pub fn snapshot(&self) -> Arc<BookmarkState> {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Reads the bookmarks again (another program may have changed them).
    pub fn refresh(&self) {
        if self.active() {
            self.run(Vec::new());
        }
    }

    /// Applies `edits` in order (one worker, so they never overtake each other), then reads the bookmarks again.
    pub fn edit(&self, edits: Vec<BookmarkEdit>) {
        if self.active() {
            self.run(edits);
        }
    }

    fn run(&self, edits: Vec<BookmarkEdit>) {
        let (platform, state, repaint) = (self.platform, self.state.clone(), self.repaint.clone());
        let file = self.file.clone();
        let job = move || {
            let _file = file.lock();
            let error = edits.iter().find_map(|edit| {
                platform.edit_bookmarks(edit).err().map(|e| filemar_core::tf!("Cannot change the bookmarks: {}", e))
            });
            let entries = platform.bookmarks();
            if let Ok(mut s) = state.lock() {
                let version = s.version + 1;
                *s = Arc::new(BookmarkState { entries, version, error });
            }
            repaint();
        };
        if let Err(e) = std::thread::Builder::new().name("bookmarks".into()).spawn(job) {
            eprintln!("filemar: cannot start the bookmarks thread: {e}");
        }
    }
}
