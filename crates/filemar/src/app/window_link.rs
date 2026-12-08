//! The window part that links the window to the process: the subscriptions to the window's close, moves and
//! activation, the window's entry in the registry (under the session id the read carries) and its state for the
//! session file, and the commands that open, close or leave windows (New window, Open in new window,
//! Reopen closed window, Close window, Exit; going into the tray). Moving tabs between windows is the workspace's.

use super::Root;
use super::dialog::Ask;
use super::part::{CommandTarget, WinCx, WinLayout, WinRead, WindowRequest};
use super::window_link;
use super::workspace;
use crate::app_state::session_store::SessionStore;
use crate::commands::Cmd;
use crate::dialogs::confirm::{BusyExit, Confirm};
use crate::window_list::{self, OpenWindow, TabBundle, WindowInfo, Windows};
use filemar_core::session::{WindowId, WindowSession};
use filemar_fs::path::Place;
use filemar_fs::time::Timestamp;
use gpui::{App, AppContext as _, Context, Subscription, Window};

pub(super) struct WindowLink {
    /// Drops the popups when the window closes (`Root::window_closed`).
    closed: Option<Subscription>,
    /// The window's moves and resizes, its activation (`Root::init_chrome`).
    observers: Vec<Subscription>,
}

impl WindowLink {
    pub(super) fn new() -> Self {
        WindowLink { closed: None, observers: Vec::new() }
    }

    pub(super) fn set_closed(&mut self, closed: Option<Subscription>) {
        self.closed = closed;
    }

    pub(super) fn set_observers(&mut self, observers: Vec<Subscription>) {
        self.observers = observers;
    }

    /// Opens a new window showing `place`, placed after this one (`id`).
    fn open_new_window(place: Place, id: WindowId, cx: &mut App) {
        let bundle = TabBundle::single(place);
        cx.defer(move |cx| window_list::process(cx).open_bundle(bundle, Some(&id), None, cx));
    }

    /// Refreshes this window's entry in the registry.
    pub(super) fn publish(&self, wcx: &mut WinCx<'_, '_>) {
        let tabs = wcx.read.tabs();
        let info = WindowInfo {
            id: *wcx.read.id(),
            title: tabs.strip().active_tab().title(wcx.cx).into_owned(),
            tabs: tabs.strip().tabs().len(),
            groups: tabs.places().group_infos(),
            handle: wcx.window.window_handle(),
            bounds: wcx.window.bounds(),
        };
        window_list::publish(info, wcx.cx);
    }

    /// The window's state for the session file.
    pub(super) fn session(&self, read: WinRead<'_>, cx: &App) -> WindowSession {
        self.session_of(read.live_bundle(cx), read)
    }

    /// The window's state with the tabs of `bundle`.
    fn session_of(&self, bundle: TabBundle, read: WinRead<'_>) -> WindowSession {
        WindowSession { strip: bundle.into_strip(), ..Self::frame(read) }
    }

    /// The window's state without its tabs.
    fn frame(read: WinRead<'_>) -> WindowSession {
        let WinLayout { geometry, sidebar_width } = read.layout();
        WindowSession { id: Some(*read.id()), strip: Default::default(), geometry, sidebar_width, closed_at: None }
    }

    /// The window is asked to close (caption button, Alt+F4, the window manager): returns whether it may close now.
    /// The last window quits the app (asking first while file operations run) – or goes into the tray when filemar
    /// keeps running in the background.
    pub(super) fn close_requested(&mut self, wcx: &mut WinCx<'_, '_>) -> bool {
        if Windows::get(wcx.cx).list.len() <= 1 {
            if window_list::process(wcx.cx).runs_in_background(wcx.cx) {
                // The workspace parks every tab's shells, then the window's state goes to the process.
                wcx.later(workspace::at, |w, wcx| {
                    let bundle = w.moves().take_all_moving(wcx);
                    wcx.later(window_link::at, move |l, wcx| l.hide_to_tray(bundle, wcx));
                });
            } else {
                self.request_exit(wcx);
            }
            return false;
        }
        let closed = self.session(wcx.read, wcx.cx);
        SessionStore::change(wcx.cx, |s| s.close_window(closed, Timestamp::now()));
        window_list::forget(wcx.read.id(), wcx.cx);
        window_list::schedule_save(wcx.cx);
        true
    }

    /// Closes the window like its close button.
    pub(super) fn close(&mut self, wcx: &mut WinCx<'_, '_>) {
        if self.close_requested(wcx) {
            wcx.request(WindowRequest::RemoveWindow);
        }
    }

    /// The user wants to quit (menu, shortcut, last window closed): quits, or asks first while file operations run
    /// ("Quit when finished" or "Cancel and quit").
    pub(super) fn request_exit(&mut self, wcx: &mut WinCx<'_, '_>) {
        let running = crate::ops::Operations::get(wcx.cx).tasks().active_count();
        let process = window_list::process(wcx.cx);
        if running == 0 {
            process.quit(wcx.cx);
            return;
        }
        let confirm = wcx.cx.new(|cx| Confirm::exit_while_busy(running, cx));
        let ask = Ask::confirm(confirm, window_link::at, move |_, answer, wcx| match answer {
            BusyExit::WhenDone => process.exit_when_done(wcx.cx),
            BusyExit::CancelAndQuit => process.cancel_and_quit(wcx.cx),
            BusyExit::Stay => {}
        });
        wcx.request(WindowRequest::Dialog(ask));
    }

    /// The window goes into the tray with `bundle`, its tabs with their shells parked: it closes with its state kept
    /// and opens again from there.
    pub(super) fn hide_to_tray(&mut self, bundle: TabBundle, wcx: &mut WinCx<'_, '_>) {
        let window = OpenWindow::new(Self::frame(wcx.read), bundle);
        window_list::process(wcx.cx).hide_window(window, wcx.read.id(), wcx.cx);
        wcx.request(WindowRequest::RemoveWindow);
    }
}

impl CommandTarget for WindowLink {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        match cmd {
            Cmd::NewWindow => {
                let place = wcx.read.tabs().strip().active_tab().place().clone();
                Self::open_new_window(place, *wcx.read.id(), wcx.cx);
            }
            // The selected folders each in a new window, else the shown folder.
            Cmd::OpenInNewWindow => {
                let mut folders: Vec<Place> = wcx.read.target_folders(wcx.cx);
                if folders.is_empty() && wcx.read.pane_row().is_none() {
                    folders.push(wcx.read.tabs().strip().active_tab().place().clone());
                }
                for folder in folders {
                    Self::open_new_window(folder, *wcx.read.id(), wcx.cx);
                }
            }
            Cmd::ReopenClosedWindow => wcx.cx.defer(|cx| window_list::process(cx).reopen_closed(cx)),
            Cmd::CloseWindow => self.close(wcx),
            Cmd::Exit => self.request_exit(wcx),
            _ => return,
        }
        wcx.request(WindowRequest::Notify);
    }

    fn enabled(&self, cmd: Cmd, _: WinRead<'_>, cx: &App) -> Option<bool> {
        (cmd == Cmd::ReopenClosedWindow).then(|| !SessionStore::read(cx).closed_windows.is_empty())
    }

    fn checked(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }
}

impl Root {
    /// The window's state for the session file (the process level saves every window's).
    pub(crate) fn window_session(&self, cx: &App) -> WindowSession {
        self.link.session(self.win_read(), cx)
    }

    /// The process level asks the window to quit (see [`WindowLink::request_exit`]).
    pub(crate) fn request_exit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_part(window_link::at, window, cx, WindowLink::request_exit);
    }
}

/// The window link part, for [`Root::with_part`].
pub(super) fn at(root: &mut Root) -> (&mut WindowLink, WinRead<'_>) {
    let facts = root.facts();
    (&mut root.link, WinRead::new(&root.workspace.tabs, &root.id, root.panes.pane().pane_target(), facts))
}
