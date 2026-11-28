//! Everything at process level: command lines of later instances ([`outside`]), the tray icon and windows waiting in it ([`tray`]), windows of other filemar processes
//! ([`peers`], [`peer_answers`]) and quitting ([`exit`]). Background threads (single instance, tray, peers) never
//! touch GPUI state: they send an [`Inbound`] message that a foreground task handles.
#![allow(clippy::print_stderr, reason = "migrated in M5")]
#![allow(clippy::partial_pub_fields, reason = "migrated in M8")]

mod exit;
pub(crate) mod link;
mod outside;
pub(crate) mod peer_answers;
pub(crate) mod peers;
mod tray;

use filemar_core::launch::Target;
use filemar_core::session::WindowSession;
use filemar_platform::instance::Primary;
use filemar_platform::{TrayEvent, TrayHandle};
use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{App, Global};

/// What the process starts with.
pub(crate) struct Startup {
    /// This process is the single instance: later instances hand their command line to it.
    pub(crate) instance: Option<Primary>,
    /// Windows to open at start.
    pub(crate) windows: Vec<WindowSession>,
    /// The windows open visible (not when started minimized into the tray).
    pub(crate) visible: bool,
    /// What the command line asks to show, once the windows are open.
    pub(crate) target: Target,
}

/// A message from a background thread for the UI thread.
pub(crate) enum Inbound {
    /// The command line of a later instance.
    Args(Vec<String>),
    Tray(TrayEvent),
    Peer(peers::PeerEvent),
}

/// Sends [`Inbound`] messages to the UI thread; callable from any thread.
pub(crate) type Inbox = UnboundedSender<Inbound>;

/// The process-level state (a GPUI global).
pub(crate) struct Runner {
    inbox: Inbox,
    tray: Option<Box<dyn TrayHandle>>,
    /// Tab exchange with other filemar processes.
    peers: Option<peers::Peers>,
    /// Windows waiting in the tray (GPUI cannot hide a window: it is closed, its shells parked, and opened again).
    hidden: Vec<WindowSession>,
    /// Quit once no file operation runs (the user chose "Quit when finished").
    exit_when_done: bool,
    /// The tray setting the icon was last made for.
    tray_setting: bool,
    /// The window showing the gap for tabs another process drags over it.
    peer_hover: Option<gpui::WindowHandle<crate::app::Root>>,
}

impl Global for Runner {}

impl Runner {
    pub(crate) fn try_get(cx: &App) -> Option<&Runner> {
        cx.try_global::<Runner>()
    }
}

/// Starts the process level: opens the windows, serves later instances, shows the tray icon, joins the other
/// filemar processes and shows what the command line asked for.
pub(crate) fn start(startup: Startup, cx: &mut App) {
    let (inbox, mut rx) = unbounded::<Inbound>();
    cx.spawn(async move |cx| {
        while let Some(message) = rx.next().await {
            cx.update(|cx| handle(message, cx));
        }
    })
    .detach();
    let tray_setting = crate::shared::Shared::get(cx).settings().tray_icon();
    cx.set_global(Runner {
        inbox: inbox.clone(),
        tray: None,
        peers: None,
        hidden: Vec::new(),
        exit_when_done: false,
        tray_setting,
        peer_hover: None,
    });
    // GPUI would quit with the last window, also when it only goes into the tray: filemar decides itself.
    cx.set_quit_mode(gpui::QuitMode::Explicit);
    cx.on_window_closed(|cx, _| last_window_gone(cx)).detach();
    // Quitting writes the session with every window and says goodbye to the other processes.
    cx.on_app_quit(|cx| {
        exit::exiting(cx);
        async {}
    })
    .detach();
    let mut first_window = None;
    if startup.visible {
        for window in startup.windows {
            let opened = crate::windows::open_window(window, cx);
            first_window = first_window.or(opened);
        }
    } else {
        cx.global_mut::<Runner>().hidden = startup.windows;
    }
    if startup.target != Target::None {
        outside::on_launch(startup.target, false, cx);
    }
    if let Some(primary) = startup.instance {
        let inbox = inbox.clone();
        primary.serve(move |args| {
            let _ = inbox.unbounded_send(Inbound::Args(args));
        });
    }
    // Started minimized, the windows wait in the tray: its icon is there for this start whatever the settings say.
    // Otherwise it follows its setting once the first frame is on screen, which does not wait for it (~10 ms on
    // Windows).
    if !startup.visible {
        tray::create(cx);
    } else if tray_setting {
        after_first_frame(first_window, cx, tray::sync);
    }
    let config_dir = crate::shared::Shared::get(cx).config_dir().to_path_buf();
    let peers = peers::Peers::start(config_dir, inbox);
    if let Some(peers) = &peers {
        peers.refresh();
        peers.announce();
    }
    cx.global_mut::<Runner>().peers = peers;
    // Windows started hidden (minimized to the tray) must not stay invisible without a tray icon.
    if cx.global::<Runner>().tray.is_none() {
        tray::show_hidden(cx);
    }
    // The tray icon follows its setting.
    cx.observe_global::<crate::shared::Shared>(|cx| {
        let wanted = crate::shared::Shared::get(cx).settings().tray_icon();
        if cx.global::<Runner>().tray_setting != wanted {
            cx.global_mut::<Runner>().tray_setting = wanted;
            tray::sync(cx);
        }
    })
    .detach();
}

/// Runs `f` once the first frame of `window` is on screen, or at once without a window. GPUI runs next-frame
/// callbacks before it draws that frame, so `f` waits for the one after.
fn after_first_frame(window: Option<gpui::WindowHandle<crate::app::Root>>, cx: &mut App, f: fn(&mut App)) {
    let scheduled = window.and_then(|window| {
        window
            .update(cx, |_, window, _| {
                window.on_next_frame(move |window, _| window.on_next_frame(move |_, cx| f(cx)));
            })
            .ok()
    });
    if scheduled.is_none() {
        f(cx);
    }
}

/// The process ends when its last window is gone (merged into another process' window) and none waits in the tray –
/// once the other process has the tabs (if they come back, they open here again), and after the file operations:
/// a copy cut off by the exit would leave a truncated file under its final name.
fn last_window_gone(cx: &mut App) {
    let waiting =
        Runner::try_get(cx).is_some_and(|r| !r.hidden.is_empty() || r.peers.as_ref().is_some_and(|p| p.giving > 0));
    if !cx.windows().is_empty() || waiting {
        return;
    }
    if crate::ops::Operations::get(cx).active_count() > 0 {
        exit::exit_when_done(cx);
    } else {
        exit::quit(cx);
    }
}

fn handle(message: Inbound, cx: &mut App) {
    match message {
        Inbound::Args(args) => outside::on_args(args, cx),
        Inbound::Tray(event) => tray::on_event(event, cx),
        Inbound::Peer(event) => peer_answers::on_peer(event, cx),
    }
}

/// The windows of this process changed (one opened or closed): the other processes learn it.
pub(crate) fn windows_changed(cx: &App) {
    if let Some(peers) = Runner::try_get(cx).and_then(|r| r.peers.as_ref()) {
        peers.announce();
    }
}

/// A window got the focus: coming from another process' window, its windows may have changed.
pub(crate) fn refresh_peers(cx: &App) {
    if let Some(peers) = Runner::try_get(cx).and_then(|r| r.peers.as_ref()) {
        peers.refresh();
    }
}

/// The sessions of the windows waiting in the tray (they are saved with the open ones).
pub(crate) fn hidden_sessions(cx: &App) -> Vec<WindowSession> {
    Runner::try_get(cx).map(|r| r.hidden.clone()).unwrap_or_default()
}

/// The windows of other filemar processes ("Move to window" menus, tab drags).
pub(crate) fn peer_windows(cx: &App) -> &[crate::window_list::PeerWindow] {
    Runner::try_get(cx).and_then(|r| r.peers.as_ref()).map_or(&[], |p| p.windows.as_slice())
}
