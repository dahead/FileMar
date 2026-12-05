//! What a tab shows once it was shown: its [`FileList`] with the [`ListPane`] that shows it (the per-tab cache:
//! switching tabs shows the list at once) or
//! the jobs view, a compare result moved here from another window, and the item to select once the list has read its
//! folder.

use crate::list::{FileList, ListPane};
use gpui::Entity;
use std::ffi::OsString;

#[derive(Default)]
pub(crate) struct TabContent {
    list: Option<Entity<FileList>>,
    /// The presentation of `list`, made with it.
    pane: Option<Entity<ListPane>>,
    /// The jobs view, in place of the list while the tab shows `::Jobs`.
    jobs: Option<Entity<crate::jobs::JobsView>>,
    /// The result of a compare view moved here from another window, held while the tab lives: its list is made
    /// only when the tab is first shown, and the result may have no other holder by then.
    compared: Option<crate::compared::SharedResult>,
    /// Item to select once the list exists and has read the folder (`/select` from the command line).
    pending_select: Option<OsString>,
}

impl TabContent {
    pub(crate) fn list(&self) -> Option<&Entity<FileList>> {
        self.list.as_ref()
    }

    pub(crate) fn pane(&self) -> Option<&Entity<ListPane>> {
        self.pane.as_ref()
    }

    pub(crate) fn set_list(&mut self, list: Entity<FileList>, pane: Entity<ListPane>) {
        (self.list, self.pane) = (Some(list), Some(pane));
    }

    pub(crate) fn jobs(&self) -> Option<&Entity<crate::jobs::JobsView>> {
        self.jobs.as_ref()
    }

    pub(crate) fn set_jobs(&mut self, jobs: Entity<crate::jobs::JobsView>) {
        self.jobs = Some(jobs);
    }

    /// Drops the list and the jobs view (the tab shows another place; they are made anew when it is shown).
    pub(crate) fn clear_views(&mut self) {
        (self.list, self.pane, self.jobs) = (None, None, None);
    }

    pub(crate) fn compared(&self) -> Option<&crate::compared::SharedResult> {
        self.compared.as_ref()
    }

    pub(crate) fn set_compared(&mut self, result: Option<crate::compared::SharedResult>) {
        self.compared = result;
    }

    pub(crate) fn set_pending_select(&mut self, name: Option<OsString>) {
        self.pending_select = name;
    }

    pub(crate) fn take_pending_select(&mut self) -> Option<OsString> {
        self.pending_select.take()
    }
}
