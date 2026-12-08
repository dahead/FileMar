//! The session (closed windows, recent folders, tab sessions) and its saving on a background thread. A process
//! that does not own the session (single instance off) neither restores nor writes it.

use crate::persist::{self, Saver};
use filemar_core::session::Session;
use filemar_core::store::ConfigDir;
use filemar_fs::path::Place;
use gpui::{App, BorrowAppContext as _, Global};

pub(crate) struct SessionStore {
    /// Closed windows, recent folders and tab sessions; `windows` is filled when the session is saved.
    session: Session,
    saver: Saver<Session>,
    /// Another filemar process owns the session (single instance off): this one never writes `session.json`.
    separate: bool,
}

impl Global for SessionStore {}

impl SessionStore {
    /// Starts the saver thread for `config_dir`; a `separate` process gets one that writes nothing.
    pub(crate) fn new(session: Session, config_dir: ConfigDir, separate: bool) -> Self {
        let mut saver = persist::Saver::new(config_dir);
        if separate {
            saver.disable();
        }
        Self { session, saver, separate }
    }

    pub(crate) fn read(cx: &App) -> &Session {
        &cx.global::<Self>().session
    }

    /// Another filemar process owns the session (single instance off).
    pub(crate) fn is_separate(cx: &App) -> bool {
        cx.global::<Self>().separate
    }

    /// Changes the session with `f`. It is written with the next session save (`window_list::schedule_save`,
    /// [`Self::save`] or the exit).
    pub(crate) fn change<R>(cx: &mut App, f: impl FnOnce(&mut Session) -> R) -> R {
        cx.update_global::<Self, _>(|s, _| f(&mut s.session))
    }

    /// Records a visited place for the recent folders list.
    pub(crate) fn visited(place: Place, cx: &mut App) {
        let case = filemar_platform::current().path_case();
        Self::change(cx, |s| s.recent_folders.visit(place, case));
    }

    /// Writes the session in the background.
    pub(crate) fn save(cx: &mut App) {
        cx.update_global::<Self, _>(|s, _| s.saver.send(s.session.clone()));
    }

    /// Writes the session and stops the saver thread (at exit).
    pub(crate) fn finish(cx: &mut App) {
        cx.update_global::<Self, _>(|s, _| {
            s.saver.send(s.session.clone());
            s.saver.finish();
        });
    }
}
