//! Reads the folders the start windows show first while GPUI is still setting up the windows and their renderer
//! (tens of milliseconds), so the first frame already has their items. A list showing one of these folders for the
//! first time takes the running read over instead of starting its own; reads nobody took are cancelled once the
//! start windows are open.

use super::loader::{Loader, Wake};
use filemar_core::session::WindowSession;
use filemar_core::settings::LearnedFolders;
use filemar_fs::path::{LocalPath, PathCase, Place};
use std::sync::{Arc, Mutex};

/// The waker a read calls: none until a list takes the read over.
type WakeSlot = Arc<Mutex<Option<Wake>>>;

struct Prefetch {
    folder: LocalPath,
    loader: Loader,
    wake: WakeSlot,
}

/// A static, not a GPUI global: `main` starts the reads before GPUI runs. Bounded by the start windows (at most two
/// reads each) and emptied once they are open ([`clear`]).
static PREFETCHED: Mutex<Vec<Prefetch>> = Mutex::new(Vec::new());

/// Starts reading the shown tab of each start window and the other half of its split view. Only plain local
/// folders: virtual folders, archives and servers need the running app.
pub(crate) fn start(windows: &[WindowSession], learned: LearnedFolders) {
    let platform = filemar_platform::current();
    let Ok(mut prefetched) = PREFETCHED.lock() else { return };
    for window in windows {
        let tabs = &window.strip.tabs;
        let active = window.strip.active_index();
        let partner = match tabs.get(active) {
            Some(tab) if tab.split.is_some() => Some(active + 1),
            _ => active.checked_sub(1).filter(|&left| tabs[left].split.is_some()),
        };
        for tab in [Some(active), partner].into_iter().flatten().filter_map(|i| tabs.get(i)) {
            let Some(Place::Folder(folder)) = &tab.place else { continue };
            if tab.content.is_shells_only() || !worth_reading(folder) || prefetched.iter().any(|p| p.folder == *folder)
            {
                continue;
            }
            let wake = WakeSlot::default();
            let slot = wake.clone();
            let call: Wake = Arc::new(move || {
                let waker = slot.lock().ok().and_then(|w| w.clone());
                if let Some(waker) = waker {
                    waker();
                }
            });
            // Before the app's lanes exist: a thread of its own (at most two reads per start window).
            let own = |job| filemar_ui_base::worker::start("list-folder", job).map(drop);
            let place = Place::Folder(folder.clone());
            let loader = Loader::start(place, platform.dir_reader(), call, None, learned, own);
            prefetched.push(Prefetch { folder: folder.clone(), loader, wake });
        }
    }
}

fn worth_reading(folder: &LocalPath) -> bool {
    // Not even a real folder named like an archive (`backup.zip/`): only the read tells it from an archive.
    folder.is_absolute() && !Place::Folder(folder.clone()).named_like_archive()
}

/// The running read of `folder`, now waking the list through `wake`; `None` if it was not read ahead.
pub(crate) fn take(folder: &LocalPath, case: PathCase, wake: Wake) -> Option<Loader> {
    let mut prefetched = PREFETCHED.lock().ok()?;
    let index = prefetched.iter().position(|p| p.folder.same(folder, case))?;
    let prefetch = prefetched.swap_remove(index);
    if let Ok(mut slot) = prefetch.wake.lock() {
        *slot = Some(wake.clone());
    }
    // What the read sent before it had a waker is taken on this wake (or at once by the caller).
    wake();
    Some(prefetch.loader)
}

/// Cancels the reads no list took over (their tabs were not shown after all).
pub(crate) fn clear() {
    if let Ok(mut prefetched) = PREFETCHED.lock() {
        prefetched.clear();
    }
}
