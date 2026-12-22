//! Cards for stored files (settings, session, tag index, projects) that could not be read in full: one per file, in
//! every window, until it is closed.

use filemar_core::store::{FieldPath, LoadState, Report, StoredFile};
use gpui::{App, BorrowAppContext as _, Global};

/// What a stored file's card says: that defaults are in use, and why and where the old file is kept.
pub(crate) struct StoreNotice {
    pub(crate) file: StoredFile,
    pub(crate) title: String,
    pub(crate) text: String,
}

impl StoreNotice {
    /// The card for `file` after reading it gave `report`; `None` when it was read cleanly, and for the files the
    /// user loses nothing with (the machine cache is detected again, a restart's windows are only logged).
    pub(crate) fn of(file: StoredFile, report: &Report) -> Option<Self> {
        use filemar_i18n::{t, tf};
        let (title, what) = match (file, &report.state) {
            (_, LoadState::Clean) | (StoredFile::MachineCache | StoredFile::RestartHandoff(_), _) => return None,
            (StoredFile::Settings, LoadState::Unreadable) => {
                (t("app.default_settings_loaded"), t("app.settings_unreadable").to_owned())
            }
            (StoredFile::Session, LoadState::Unreadable) => {
                (t("app.session_not_restored"), t("app.session_unreadable").to_owned())
            }
            (StoredFile::TagIndex, LoadState::Unreadable) => {
                (t("app.tag_index_reset"), t("app.tag_index_unreadable").to_owned())
            }
            (StoredFile::Projects, LoadState::Unreadable) => {
                (t("app.projects_not_loaded"), t("app.projects_unreadable").to_owned())
            }
            (StoredFile::Settings, LoadState::Pruned(fields)) => {
                (t("app.some_default_settings"), tf!("app.settings_partial", FieldPath::list(fields)))
            }
            (StoredFile::Session, LoadState::Pruned(fields)) => {
                (t("app.session_partly_restored"), tf!("app.session_partial", FieldPath::list(fields)))
            }
            (StoredFile::TagIndex, LoadState::Pruned(fields)) => {
                (t("app.tag_index_partly_read"), tf!("app.tag_index_partial", FieldPath::list(fields)))
            }
            (StoredFile::Projects, LoadState::Pruned(fields)) => {
                (t("app.projects_partly_loaded"), tf!("app.projects_partial", FieldPath::list(fields)))
            }
        };
        let kept = match (&report.copy, file, &report.state) {
            (Some(copy), ..) => tf!("app.store_file_kept", copy.display()),
            (None, StoredFile::Projects, LoadState::Unreadable) => t("app.projects_untouched").to_owned(),
            (None, ..) => t("app.store_file_not_kept").to_owned(),
        };
        Some(Self { file, title: title.to_owned(), text: format!("{what} {kept}") })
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

    /// Shows the card for `file` after reading it gave `report`, if there is something to say.
    pub(crate) fn tell(file: StoredFile, report: &Report, cx: &mut App) {
        if let Some(notice) = StoreNotice::of(file, report) {
            Self::show(notice, cx);
        }
    }

    /// Shows `notice` in every window (instead of an earlier one of the same file).
    pub(crate) fn show(notice: StoreNotice, cx: &mut App) {
        cx.update_global::<Self, _>(|s, _| {
            s.0.retain(|n| n.file != notice.file);
            s.0.push(notice);
        });
        cx.refresh_windows();
    }

    /// Closes the card of `file` in every window.
    pub(crate) fn close(file: StoredFile, cx: &mut App) {
        cx.update_global::<Self, _>(|s, _| s.0.retain(|n| n.file != file));
        cx.refresh_windows();
    }
}
