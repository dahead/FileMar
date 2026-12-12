//! Thumbnails made ahead: with the setting on, a list that shows thumbnails has those of all its files made, not
//! only of the ones in view, so they are there when the user scrolls to them. The list only names its files after
//! each paint; the icon cache knows the sizes its view asked at and what is made already.

use super::FileList;
use super::list_info::list_info;
use crate::app_state::settings_store::SettingsStore;
use crate::icons::Icons;
use filemar_view::icon::ThumbStamp;
use gpui::{App, BorrowAppContext as _, Context};

impl FileList {
    /// The size in pixels the list's view shows thumbnails at; `None` while it has shown none.
    pub(crate) fn thumbnail_px(&self, cx: &App) -> Option<u32> {
        cx.global::<Icons>().thumbnail_px(self.core.content().icon_id()?)
    }

    /// After a paint: has the thumbnails of the shown items made ahead, in the order they are shown, or stops that
    /// when the setting or the thumbnails were switched off.
    pub(super) fn thumbnails_ahead(&self, cx: &mut Context<Self>) {
        let Some(generation) = self.core.content().icon_id() else { return };
        let prefs = &SettingsStore::read(cx).list;
        let on = prefs.show_thumbnails && prefs.thumbnails_ahead;
        cx.update_global::<Icons, _>(|icons, _| {
            icons.thumbnails_ahead(generation, on, || {
                let info = list_info!(self);
                let listing = self.core.listing();
                let shown = self.core.shown().view().iter();
                let files = shown.filter(|&&i| ThumbStamp::for_thumbnail(&listing[i]).is_some());
                files.filter_map(|&i| Some(info.local_item(&self.core, i)?.path())).collect()
            });
        });
    }
}
