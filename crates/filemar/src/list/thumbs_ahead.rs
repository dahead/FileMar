//! Thumbnails made ahead: with the setting on, a list that shows thumbnails has those of all its files made, not
//! only of the ones in view, so they are there when the user scrolls to them; files that come later, or are
//! written again, too. The list only names its files after each paint; the icon cache knows the sizes its view
//! asked at and which files are sent to be made already. While some are still
//! being made, the list looks at how far they are a few times a second ([`AheadWatch`]) for its status bar text.

use super::FileList;
use super::list_info::list_info;
use crate::app_state::settings_store::SettingsStore;
use crate::icons::{AheadFile, AheadProgress, Icons, ShownFiles};
use filemar_i18n::tf;
use filemar_view::icon::ThumbStamp;
use gpui::{App, BorrowAppContext as _, Context};
use std::time::Duration;

/// How often the progress is looked at while thumbnails are made ahead.
const WATCH_EVERY: Duration = Duration::from_millis(250);

/// How far the list's thumbnails made ahead are, as last looked at.
#[derive(Default)]
pub(super) struct AheadWatch {
    /// What the status bar shows; `None` while nothing is being made.
    shown: Option<AheadProgress>,
    /// Whether a task looks at the progress.
    watching: bool,
}

impl AheadWatch {
    pub(super) fn stamp(&self, h: &mut impl std::hash::Hasher) {
        std::hash::Hash::hash(&self.shown, h);
    }

    /// The status bar's text: "Thumbnails ahead: 120 of 450"; `None` while nothing is being made.
    pub(super) fn status(&self) -> Option<String> {
        let AheadProgress { done, total } = self.shown?;
        let (mut done_text, mut total_text) = (String::new(), String::new());
        filemar_ui_base::format::thousands(done as u64, &mut done_text);
        filemar_ui_base::format::thousands(total as u64, &mut total_text);
        Some(tf!("list.thumbnails_ahead_progress", done_text, total_text))
    }
}

impl FileList {
    /// The size in pixels the list's view shows thumbnails at; `None` while it has shown none.
    pub(crate) fn thumbnail_px(&self, cx: &App) -> Option<u32> {
        cx.global::<Icons>().thumbnail_px(self.core.content().icon_id()?)
    }

    /// After a paint: has the thumbnails of the shown items made ahead, in the order they are shown, or stops that
    /// when the setting or the thumbnails were switched off.
    pub(super) fn thumbnails_ahead(&mut self, cx: &mut Context<Self>) {
        let Some(generation) = self.core.content().icon_id() else { return };
        let prefs = &SettingsStore::read(cx).list;
        let on = prefs.show_thumbnails && prefs.thumbnails_ahead;
        let shown = ShownFiles::new(self.core.content().listing_stamp(), self.core.shown().version());
        cx.update_global::<Icons, _>(|icons, _| {
            icons.thumbnails_ahead(generation, on, shown, || {
                let info = list_info!(self);
                let listing = self.core.listing();
                let shown = self.core.shown().view().iter();
                let files = shown.filter_map(|&i| Some((i, ThumbStamp::for_thumbnail(&listing[i])?)));
                files
                    .filter_map(|(i, stamp)| Some(AheadFile::new(info.local_item(&self.core, i)?.path(), stamp)))
                    .collect()
            });
        });
        self.watch_ahead(cx);
    }

    /// How far the shown folder's thumbnails made ahead are; `None` while nothing is being made.
    fn ahead_progress(&self, cx: &App) -> Option<AheadProgress> {
        cx.global::<Icons>().ahead_progress(self.core.content().icon_id()?)
    }

    /// Takes the progress into the status bar text and, while thumbnails are being made, looks again in a moment
    /// (once per list: a paint while it watches already starts nothing).
    fn watch_ahead(&mut self, cx: &mut Context<Self>) {
        let progress = self.ahead_progress(cx);
        if progress != self.ahead.shown {
            self.ahead.shown = progress;
            cx.notify();
        }
        if progress.is_none() || self.ahead.watching {
            return;
        }
        self.ahead.watching = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(WATCH_EVERY).await;
            let _ = this.update(cx, |list, cx| {
                list.ahead.watching = false;
                list.watch_ahead(cx);
            });
        })
        .detach();
    }
}
