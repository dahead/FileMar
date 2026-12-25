//! Everything at process level: command lines of later instances ([`outside`]), the tray icon and windows waiting in it ([`tray`]), windows of other filemar processes
//! ([`peers`], [`peer_answers`]) and quitting ([`exit`]). Background threads (single instance, tray, peers) never
//! touch GPUI state: they send an `Inbound` message ([`state`]) that a foreground task handles.

mod exit;
pub(crate) mod link;
mod outside;
mod peer_answers;
mod peers;
mod state;
mod tray;

use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use crate::window_list::OpenWindow;
use filemar_core::launch::Target;
use filemar_core::session::WindowSession;
use filemar_platform::TrayEvent;
use filemar_platform::instance::Primary;
use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use gpui::App;
pub(crate) use outside::on_reopen;
use state::{Inbound, Runner};
use std::sync::Arc;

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
    /// What the system asks the running process to show (macOS).
    pub(crate) shown: UnboundedReceiver<Target>,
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
    let tray_setting = SettingsStore::read(cx).windows.tray_icon();
    cx.set_global(Runner::new(inbox.clone(), tray_setting));
    // GPUI would quit with the last window, also when it only goes into the tray: filemar decides itself.
    cx.set_quit_mode(gpui::QuitMode::Explicit);
    cx.on_window_closed(|cx, _| exit::last_window_gone(cx)).detach();
    // Quitting writes the session with every window and says goodbye to the other processes.
    cx.on_app_quit(|cx| {
        exit::exiting(cx);
        async {}
    })
    .detach();
    let opening: Vec<_> = if startup.visible {
        startup
            .windows
            .into_iter()
            .map(|window| crate::windows::open::open_window_task(OpenWindow::saved(window), cx))
            .collect()
    } else {
        cx.global_mut::<Runner>().set_hidden(startup.windows);
        Vec::new()
    };
    // GPUI creates windows on a later turn of the event loop: the command line's folder goes into the most recently
    // used of them once they exist, and the tray icon follows its setting once the first one's first frame is on
    // screen, which does not wait for it (~10 ms on Windows).
    let (target, mut shown, tray_after_first) = (startup.target, startup.shown, startup.visible && tray_setting);
    cx.spawn(async move |cx| {
        let mut first_window = None;
        for window in opening {
            first_window = first_window.or(window.await);
        }
        cx.update(|cx| {
            if target != Target::None {
                outside::on_launch(target, false, cx);
            }
            if tray_after_first {
                after_first_frame(first_window, cx, tray::sync);
            }
        });
        while let Some(target) = shown.next().await {
            cx.update(|cx| outside::on_launch(target, false, cx));
        }
    })
    .detach();
    if let Some(primary) = startup.instance {
        let inbox = inbox.clone();
        primary.serve(move |args| {
            let _ = inbox.unbounded_send(Inbound::Args(args));
        });
    }
    // Started minimized, the windows wait in the tray: its icon is there for this start whatever the settings say.
    if !startup.visible {
        tray::create(cx);
    }
    let sink: peers::PeerSink = Arc::new(move |event| {
        let _ = inbox.unbounded_send(Inbound::Peer(event));
    });
    let peers = peers::Peers::start(Discovery::get(cx).config_dir(), sink);
    if let Some(peers) = &peers {
        peers.refresh();
        peers.announce();
    }
    cx.global_mut::<Runner>().set_peers(peers);
    // Windows started hidden (minimized to the tray) must not stay invisible without a tray icon.
    if !cx.global::<Runner>().has_tray() {
        tray::show_hidden(cx);
    }
    // The tray icon follows its setting.
    cx.observe_global::<SettingsStore>(|cx| {
        let wanted = SettingsStore::read(cx).windows.tray_icon();
        if cx.global::<Runner>().tray_setting() != wanted {
            cx.global_mut::<Runner>().set_tray_setting(wanted);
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

fn handle(message: Inbound, cx: &mut App) {
    match message {
        Inbound::Args(args) => outside::on_args(args, cx),
        Inbound::Tray(event) => on_tray(event, cx),
        Inbound::Peer(event) => peer_answers::on_peer(event, cx),
    }
}

/// A click on the tray icon brings the windows back; its menu opens a new window or quits.
fn on_tray(event: TrayEvent, cx: &mut App) {
    let command = match event {
        TrayEvent::Activate => return tray::activate(cx),
        TrayEvent::Menu(id) => tray::TrayCommand::of(id),
    };
    match command {
        Some(tray::TrayCommand::NewWindow) => crate::windows::open_bundle(outside::home_bundle(), None, None, cx),
        Some(tray::TrayCommand::Exit) => exit::try_exit(None, cx),
        None => {}
    }
}
