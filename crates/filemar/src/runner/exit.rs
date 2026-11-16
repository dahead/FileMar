//! Quitting: asks first while file operations run ("Quit when finished" / "Cancel and quit"), restarting with
//! administrator rights or into a downloaded update (both save the whole session first), and what happens at the
//! exit itself: the session and settings are written, the tray icon goes, the other processes are told.

use super::Runner;
use crate::app::Root;
use crate::shared::Shared;
use crate::windows::{self, Windows};
use gpui::{App, AppContext as _, BorrowAppContext as _, Context, Window, WindowHandle};
use std::time::Duration;

/// How often "Quit when finished" looks whether the file operations are done.
const EXIT_POLL: Duration = Duration::from_millis(250);
/// How long "Cancel and quit" waits for the cancelled operations to clean up (remove a partly written target).
const CANCEL_WAIT: Duration = Duration::from_secs(3);

/// Quits – unless file operations run: then window `from` (or the most recent one) asks what to do.
pub(super) fn try_exit(from: Option<WindowHandle<Root>>, cx: &mut App) {
    let running = crate::ops::Operations::get(cx).active_count();
    if running == 0 {
        quit(cx);
        return;
    }
    super::tray::show_hidden(cx);
    let recent = || Windows::get(cx).focus_order.last().and_then(|id| Windows::get(cx).handle_of(id));
    let Some(handle) = from.or_else(recent) else {
        quit(cx);
        return;
    };
    cx.defer(move |cx| {
        let _ = handle.update(cx, |root, window, cx| ask_exit(root, running, window, cx));
        windows::open::activate(handle, cx);
    });
}

/// The user wants to quit from window `root` (menu, last window closed): quits, or asks first while file
/// operations run.
pub fn ask_exit(root: &mut Root, running: usize, window: &mut Window, cx: &mut Context<Root>) {
    if running == 0 {
        quit(cx);
        return;
    }
    let confirm = cx.new(|cx| crate::dialogs::confirm::Confirm::exit_while_busy(running, cx));
    root.open_confirm(
        confirm,
        |_, answer, _, cx| match answer {
            0 => exit_when_done(cx),
            1 => cancel_and_quit(cx),
            _ => {}
        },
        window,
        cx,
    );
}

/// Cancels every file operation and quits once they have stopped: a cancelled copy removes its partly written
/// target on its own thread, which must not be cut off by the end of the process. Waits at most [`CANCEL_WAIT`]
/// (an operation stuck in a network call must not keep the process alive).
fn cancel_and_quit(cx: &mut App) {
    cx.update_global::<crate::ops::Operations, _>(|ops, _| ops.cancel_all());
    let until = std::time::Instant::now() + CANCEL_WAIT;
    cx.spawn(async move |cx| {
        loop {
            let done = cx.update(|cx| crate::ops::Operations::get(cx).active_count() == 0);
            if done || std::time::Instant::now() >= until {
                cx.update(quit);
                return;
            }
            cx.background_executor().timer(EXIT_POLL / 5).await;
        }
    })
    .detach();
}

/// Quits as soon as no file operation runs any more.
pub(super) fn exit_when_done(cx: &mut App) {
    let Some(runner) = cx.try_global::<Runner>().is_some().then(|| cx.global_mut::<Runner>()) else {
        return quit(cx);
    };
    if std::mem::replace(&mut runner.exit_when_done, true) {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            let done = cx.update(|cx| crate::ops::Operations::get(cx).active_count() == 0);
            if done {
                cx.update(quit);
                return;
            }
            cx.background_executor().timer(EXIT_POLL).await;
        }
    })
    .detach();
}

/// Quits the process; the session is written by [`exiting`].
pub fn quit(cx: &mut App) {
    cx.quit();
}

/// The exit itself (GPUI's quit observer): the session with every window and the settings are written, the tray
/// icon goes, the other filemar processes are told. A watchdog ends a hanging exit (`trace`).
pub fn exiting(cx: &mut App) {
    let watch = crate::trace::ExitWatch::start();
    windows::session::collect(cx);
    cx.update_global::<Shared, _>(|s, _| s.finish());
    watch.step("session and settings saved");
    let (tray, peers) = match cx.try_global::<Runner>().is_some().then(|| cx.global_mut::<Runner>()) {
        Some(r) => (r.tray.take(), r.peers.take()),
        None => (None, None),
    };
    drop(tray);
    if let Some(peers) = peers {
        peers.leave(&Shared::get(cx).config_dir);
        watch.step("other filemar processes told");
    }
    filemar_platform::temp::remove();
    watch.step("temporary files removed");
}

/// Writes the session with every window (open and in the tray) right now, for a new process that reads it as
/// soon as this one has quit. Runs deferred (see [`restart_elevated`]), so no window is in the middle of an update
/// and every one can be read.
fn save_session_now(cx: &mut App) -> std::io::Result<()> {
    windows::session::collect(cx);
    let shared = Shared::get(cx);
    shared.session.save(&shared.config_dir)
}

/// Starts filemar again with administrator rights (the new process waits for this one to quit, then restores the
/// saved windows and tabs) and quits; stays when the user declines the prompt. Called from a window, it runs
/// after the window's update, so the session gets that window's state too.
pub fn restart_elevated(cx: &mut App) {
    cx.defer(restart_elevated_now);
}

fn restart_elevated_now(cx: &mut App) {
    if let Err(e) = save_session_now(cx) {
        crate::notice::error(filemar_core::tf!("app.not_restarted_open_tabs", e));
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    match Shared::get(cx).platform.run_elevated(&exe, filemar_platform::RESTART_SWITCH) {
        Ok(true) => quit(cx),
        Ok(false) => {} // the user declined
        Err(e) => crate::notice::error(filemar_core::tf!("app.cannot_restart_administrator_rights", e)),
    }
}

/// Puts the downloaded update in place of the program, starts it (it waits for this process to quit, then restores
/// the saved windows and tabs) and quits. On failure the old program stays and the updates page says why. Runs
/// deferred like [`restart_elevated`].
pub fn install_update(cx: &mut App) {
    cx.defer(install_update_now);
}

fn install_update_now(cx: &mut App) {
    use filemar_core::update;
    let Some((exe, new_exe)) = Shared::get(cx).update.ready() else { return };
    if let Err(e) = save_session_now(cx) {
        Shared::get(cx).update.install_failed(filemar_core::tf!("app.cannot_save_open_tabs", e));
        return;
    }
    if let Err(e) = update::swap(&exe, &new_exe) {
        Shared::get(cx).update.install_failed(filemar_core::tf!("app.cannot_replace_program", e));
        return;
    }
    match std::process::Command::new(&exe).arg(filemar_platform::RESTART_SWITCH).spawn() {
        Ok(_) => quit(cx),
        Err(e) => {
            let _ = update::rollback(&exe, &new_exe);
            Shared::get(cx).update.install_failed(filemar_core::tf!("app.cannot_start_new_version", e));
        }
    }
}
