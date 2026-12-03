//! The process as the windows see it: the runner's side of `crate::window_list::Process`, forwarding to the parts of
//! the process level (opening windows, the other processes, the tray, quitting).

use crate::app_state::session_store::SessionStore;
use crate::tabs::TabId;
use crate::window_list::{GroupCmd, PeerWindow, Process, TabBundle, TabHere};
use crate::window_ref::WindowRef;
use filemar_core::session::{WindowId, WindowSession};
use filemar_fs::ids::Pid;
use gpui::{AnyWindowHandle, App, Pixels, Point};

/// This process, installed for the windows at the start.
pub(crate) struct ThisProcess;

impl Process for ThisProcess {
    fn windows_changed(&self, cx: &mut App) {
        super::state::windows_changed(cx);
    }

    fn focus_changed(&self, cx: &mut App) {
        super::state::refresh_peers(cx);
    }

    fn peer_windows(&self, cx: &App) -> Vec<PeerWindow> {
        super::state::peer_windows(cx).to_vec()
    }

    fn save_session(&self, cx: &mut App) {
        crate::windows::session::collect(super::state::hidden_sessions(cx), cx);
        SessionStore::save(cx);
    }

    fn open_bundle(&self, bundle: TabBundle, near: Option<&WindowId>, at: Option<Point<Pixels>>, cx: &mut App) {
        crate::windows::open_bundle(bundle, near, at, cx);
    }

    fn give_tabs(&self, target: AnyWindowHandle, bundle: TabBundle, x: Option<f32>, cx: &mut App) {
        if let Some(target) = crate::windows::root(target) {
            crate::windows::open::give_tabs(target, bundle, x, cx);
        }
    }

    fn reopen_closed(&self, cx: &mut App) {
        crate::windows::reopen_closed(cx);
    }

    fn peer_at(&self, p: (f32, f32), cx: &App) -> Option<Pid> {
        super::peer_answers::peer_at(p, cx)
    }

    fn hover_peer(&self, screen: Option<(f32, f32)>, count: usize, cx: &mut App) {
        super::peer_answers::hover_peer(screen, count, cx);
    }

    fn drop_on_peer(&self, p: Option<(f32, f32)>, bundle: TabBundle, cx: &mut App) -> Option<TabBundle> {
        super::peer_answers::drop_on_peer(p, bundle, cx)
    }

    fn give_to_peer(&self, window: &WindowRef, bundle: TabBundle, x: Option<f32>, cx: &mut App) -> Option<TabBundle> {
        super::peer_answers::give_to_peer(window, bundle, x, cx)
    }

    fn peer_of(&self, window: &WindowRef, cx: &App) -> Option<Pid> {
        super::peer_answers::peer_of(window, cx)
    }

    fn group_cmd_to_peer(&self, window: &WindowRef, cmd: GroupCmd, cx: &App) {
        super::peer_answers::group_cmd_to_peer(window, cmd, cx);
    }

    fn take_from_peer(&self, pid: Pid, window: WindowId, ids: Vec<TabId>, to: WindowId, x: f32, cx: &App) {
        super::peer_answers::take_from_peer(pid, window, ids, to, x, cx);
    }

    fn runs_in_background(&self, cx: &App) -> bool {
        super::tray::runs_in_background(cx)
    }

    fn hide_window(&self, session: WindowSession, here: Vec<TabHere>, id: &WindowId, cx: &mut App) {
        super::tray::hide_window(session, here, id, cx);
    }

    fn exit_when_done(&self, cx: &mut App) {
        super::exit::exit_when_done(cx);
    }

    fn cancel_and_quit(&self, cx: &mut App) {
        super::exit::cancel_and_quit(cx);
    }

    fn quit(&self, cx: &mut App) {
        super::exit::quit(cx);
    }

    fn restart_elevated(&self, cx: &mut App) {
        super::exit::restart_elevated(cx);
    }

    fn install_update(&self, cx: &mut App) {
        super::exit::install_update(cx);
    }
}
