//! The process-level state (`Runner`, a GPUI global), the messages background threads send the UI thread, and what
//! the windows ask about the process.

use super::peers::{PeerEvent, Peers};
use crate::window_list::{OpenWindow, PeerWindow};
use filemar_core::session::WindowSession;
use filemar_platform::{ProcessEnd, TrayEvent, TrayHandle};
use futures::channel::mpsc::UnboundedSender;
use gpui::{App, Global, WindowHandle};

/// A message from a background thread for the UI thread.
pub(super) enum Inbound {
    /// The command line of a later instance.
    Args(Vec<String>),
    Tray(TrayEvent),
    Peer(PeerEvent),
}

/// Sends [`Inbound`] messages to the UI thread; callable from any thread.
pub(super) type Inbox = UnboundedSender<Inbound>;

/// The process-level state (a GPUI global).
pub(super) struct Runner {
    inbox: Inbox,
    tray: Option<Box<dyn TrayHandle>>,
    /// Tab exchange with other filemar processes.
    peers: Option<Peers>,
    /// Windows waiting in the tray (GPUI cannot hide a window: it is closed, its shells parked, and opened again).
    hidden: Vec<OpenWindow>,
    /// Quit once no file operation runs (the user chose "Quit when finished").
    exit_when_done: bool,
    /// The tray setting the icon was last made for.
    tray_setting: bool,
    /// The window showing the gap for tabs another process drags over it.
    peer_hover: Option<WindowHandle<crate::app::Root>>,
    /// An update is being installed: from the start of the installation until the new program confirms that it
    /// runs, or the installation failed.
    installing: bool,
    /// What ends the process, as far as is known: from outside until filemar quits by itself.
    end: ProcessEnd,
}

impl Global for Runner {}

impl Runner {
    pub(super) fn new(inbox: Inbox, tray_setting: bool) -> Self {
        Runner {
            inbox,
            tray: None,
            peers: None,
            hidden: Vec::new(),
            exit_when_done: false,
            tray_setting,
            peer_hover: None,
            installing: false,
            end: ProcessEnd::FromOutside,
        }
    }

    pub(super) fn try_get(cx: &App) -> Option<&Runner> {
        cx.try_global::<Runner>()
    }

    pub(super) fn try_get_mut(cx: &mut App) -> Option<&mut Runner> {
        cx.try_global::<Runner>().is_some().then(|| cx.global_mut::<Runner>())
    }

    pub(super) fn inbox(&self) -> &Inbox {
        &self.inbox
    }

    pub(super) fn has_tray(&self) -> bool {
        self.tray.is_some()
    }

    pub(super) fn set_tray(&mut self, tray: Option<Box<dyn TrayHandle>>) {
        self.tray = tray;
    }

    pub(super) fn take_tray(&mut self) -> Option<Box<dyn TrayHandle>> {
        self.tray.take()
    }

    pub(super) fn peers(&self) -> Option<&Peers> {
        self.peers.as_ref()
    }

    pub(super) fn peers_mut(&mut self) -> Option<&mut Peers> {
        self.peers.as_mut()
    }

    pub(super) fn set_peers(&mut self, peers: Option<Peers>) {
        self.peers = peers;
    }

    pub(super) fn take_peers(&mut self) -> Option<Peers> {
        self.peers.take()
    }

    /// Windows wait in the tray.
    pub(super) fn has_hidden(&self) -> bool {
        !self.hidden.is_empty()
    }

    /// The windows that wait in the tray from the start.
    pub(super) fn set_hidden(&mut self, hidden: Vec<WindowSession>) {
        self.hidden = hidden.into_iter().map(OpenWindow::saved).collect();
    }

    /// The windows waiting in the tray, which open again.
    pub(super) fn take_hidden(&mut self) -> Vec<OpenWindow> {
        std::mem::take(&mut self.hidden)
    }

    /// A window goes into the tray with its state.
    pub(super) fn hide(&mut self, window: OpenWindow) {
        self.hidden.push(window);
    }

    /// The process quits once no file operation runs; true when it was already waiting for that.
    pub(super) fn begin_exit_when_done(&mut self) -> bool {
        std::mem::replace(&mut self.exit_when_done, true)
    }

    pub(super) fn tray_setting(&self) -> bool {
        self.tray_setting
    }

    pub(super) fn set_tray_setting(&mut self, on: bool) {
        self.tray_setting = on;
    }

    pub(super) fn installing(&self) -> bool {
        self.installing
    }

    pub(super) fn set_installing(&mut self, on: bool) {
        self.installing = on;
    }

    /// filemar quits by itself.
    pub(super) fn quits(&mut self) {
        self.end = ProcessEnd::Quit;
    }

    pub(super) fn end(&self) -> ProcessEnd {
        self.end
    }

    /// `window` shows the gap for another process' tab drag now; the one that showed it before.
    pub(super) fn swap_peer_hover(
        &mut self,
        window: Option<WindowHandle<crate::app::Root>>,
    ) -> Option<WindowHandle<crate::app::Root>> {
        std::mem::replace(&mut self.peer_hover, window)
    }
}

/// The windows of this process changed (one opened or closed): the other processes learn it.
pub(super) fn windows_changed(cx: &App) {
    if let Some(peers) = Runner::try_get(cx).and_then(Runner::peers) {
        peers.announce();
    }
}

/// A window got the focus: coming from another process' window, its windows may have changed.
pub(super) fn refresh_peers(cx: &App) {
    if let Some(peers) = Runner::try_get(cx).and_then(Runner::peers) {
        peers.refresh();
    }
}

/// The sessions of the windows waiting in the tray (they are saved with the open ones).
pub(super) fn hidden_sessions(cx: &App) -> Vec<WindowSession> {
    Runner::try_get(cx).map(|r| r.hidden.iter().map(OpenWindow::session).collect()).unwrap_or_default()
}

/// The windows of other filemar processes ("Move to window" menus, tab drags).
pub(super) fn peer_windows(cx: &App) -> &[PeerWindow] {
    Runner::try_get(cx).and_then(Runner::peers).map_or(&[], Peers::windows)
}
