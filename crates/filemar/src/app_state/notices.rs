//! Cards for stored files (settings, session, tag index) that could not be read in full at the start: one per
//! file, in every window, until it is closed.

use filemar_core::store::Report;
use gpui::{App, BorrowAppContext as _, Global};

/// A stored file whose reading at the start can leave a notice card.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Store {
    Settings,
    Session,
    TagIndex,
}

/// What a store's card says: that defaults are in use, and why and where the old file is kept.
pub(crate) struct StoreNotice {
    pub(crate) store: Store,
    pub(crate) title: String,
    pub(crate) text: String,
}

impl StoreNotice {
    /// The card for `store` after reading it gave `report`; `None` when it was read cleanly.
    pub(crate) fn of(store: Store, report: &Report) -> Option<Self> {
        use filemar_i18n::{t, tf};
        if report.is_clean() {
            return None;
        }
        let dropped = report.dropped.join(", ");
        let (title, what) = match (store, report.unreadable) {
            (Store::Settings, true) => (t("app.default_settings_loaded"), t("app.settings_unreadable").to_owned()),
            (Store::Settings, false) => (t("app.some_default_settings"), tf!("app.settings_partial", dropped)),
            (Store::Session, true) => (t("app.session_not_restored"), t("app.session_unreadable").to_owned()),
            (Store::Session, false) => (t("app.session_partly_restored"), tf!("app.session_partial", dropped)),
            (Store::TagIndex, true) => (t("app.tag_index_reset"), t("app.tag_index_unreadable").to_owned()),
            (Store::TagIndex, false) => (t("app.tag_index_partly_read"), tf!("app.tag_index_partial", dropped)),
        };
        let kept = match &report.copy {
            Some(copy) => tf!("app.store_file_kept", copy.display()),
            None => t("app.store_file_not_kept").to_owned(),
        };
        Some(Self { store, title: title.to_owned(), text: format!("{what} {kept}") })
    }
}

/// The open cards, oldest first.
#[derive(Default)]
pub(crate) struct StoreNotices(Vec<StoreNotice>);

impl Global for StoreNotices {}

impl StoreNotices {
    /// The cards of stored files that could not be read in full, oldest first.
    pub(crate) fn get(cx: &App) -> &[StoreNotice] {
        &cx.global::<Self>().0
    }

    /// Shows `notice` in every window (instead of an earlier one of the same store).
    pub(crate) fn show(notice: StoreNotice, cx: &mut App) {
        cx.update_global::<Self, _>(|s, _| {
            s.0.retain(|n| n.store != notice.store);
            s.0.push(notice);
        });
        cx.refresh_windows();
    }

    /// Closes the card of `store` in every window.
    pub(crate) fn close(store: Store, cx: &mut App) {
        cx.update_global::<Self, _>(|s, _| s.0.retain(|n| n.store != store));
        cx.refresh_windows();
    }
}
