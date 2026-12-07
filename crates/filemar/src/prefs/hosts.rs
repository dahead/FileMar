//! What the settings window needs from the window and the process (implemented by the window): the tab groups of all
//! windows, the self-update's state, renaming and deleting tags in the files, the saved search dialog and the rsync
//! pair dialogs.

use crate::window_ref::WindowRef;
use filemar_core::cloud::SyncPairId;
use filemar_core::update::Release;
use filemar_fs::search::SavedSearchId;
use filemar_fs::tags::TagId;
use gpui::{App, Window};
use std::rc::Rc;

pub(crate) use crate::window_list::{GroupCmd, GroupInfo};

/// One window of this or another filemar process.
#[derive(Clone, Debug)]
pub(crate) struct WindowInfo {
    pub(crate) id: WindowRef,
    /// Title of the window (its active tab).
    pub(crate) title: String,
    pub(crate) tabs: usize,
    /// Groups in tab bar order (empty for windows of other processes: groups can only move there).
    pub(crate) groups: Vec<GroupInfo>,
    /// The window the settings are open in.
    pub(crate) own: bool,
}

/// What the groups page needs from the windows. `windows` lists all windows (this one marked `own`); `apply` carries
/// out a command in window `window` (an id from `windows`).
pub(crate) trait GroupHost {
    fn windows(&self, cx: &App) -> Vec<WindowInfo>;
    fn apply(&self, window: &WindowRef, cmd: GroupCmd, cx: &mut App);
}

/// Where the update stands.
#[derive(Clone, Debug, Default)]
pub(crate) enum UpdatePhase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading {
        release: Release,
        done: u64,
        total: Option<u64>,
    },
    Ready {
        release: Release,
    },
    Failed {
        failure: std::sync::Arc<crate::update::UpdateFailure>,
        release: Option<Release>,
    },
}

#[derive(Clone, Debug, Default)]
pub(crate) struct UpdateState {
    pub(crate) phase: UpdatePhase,
    /// When the last check finished.
    pub(crate) checked_at: Option<filemar_fs::time::Timestamp>,
}

/// What the updates page needs from the self-update. The host refreshes the windows when its state changes
/// (download progress), so the page follows.
pub(crate) trait UpdateHost {
    fn state(&self, cx: &App) -> UpdateState;
    /// Installed by a package manager: filemar only points to the new version.
    fn managed(&self, cx: &App) -> bool;
    /// File operations are running (restarting waits for them).
    fn busy(&self, cx: &App) -> bool;
    fn check_now(&self, cx: &mut App);
    fn download(&self, cx: &mut App);
    fn cancel(&self, cx: &mut App);
    /// Skip the available version (stored in the settings).
    fn skip(&self, cx: &mut App);
    /// Restart into the downloaded version.
    fn install(&self, cx: &mut App);
}

/// What the tags page needs from the window: changes that reach the files.
pub(crate) trait TagHost {
    /// The tag `old` is called `new` now, in the list and in every file carrying it.
    fn rename(&self, old: &TagId, new: &filemar_fs::tags::TagName, window: &mut Window, cx: &mut App);
    /// The tag leaves the list and every file carrying it.
    fn delete(&self, tag: &TagId, window: &mut Window, cx: &mut App);
}

/// What the saved searches' list needs from the window.
pub(crate) trait SavedSearchHost {
    /// The dialog of the saved search `id`, or of a new one (`None`); the settings open again when it closes.
    fn edit(&self, id: Option<SavedSearchId>, window: &mut Window, cx: &mut App);
}

/// What the window does for the rsync part of the settings.
pub(crate) trait SyncHost {
    /// The pair dialog for the pair `id`, or a new pair.
    fn edit(&self, id: Option<SyncPairId>, window: &mut Window, cx: &mut App);
    /// Asks, then removes the pair `id`.
    fn remove(&self, id: SyncPairId, window: &mut Window, cx: &mut App);
}

/// The settings window's hosts: the tab groups and the update always, the rest once the window set them.
pub(crate) struct Hosts {
    pub(crate) group: Rc<dyn GroupHost>,
    pub(crate) update: Rc<dyn UpdateHost>,
    pub(crate) tag: Option<Rc<dyn TagHost>>,
    pub(crate) saved_search: Option<Rc<dyn SavedSearchHost>>,
    pub(crate) sync: Option<Rc<dyn SyncHost>>,
}
