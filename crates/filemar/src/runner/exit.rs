//! Quitting: asks first while file operations run ("Quit when finished" / "Cancel and quit"), restarting with
//! administrator rights, into a downloaded update or into a newer copy of filemar that was started (all save the
//! whole session first), and what happens at the
//! exit itself: the session and settings are written, the tray icon goes, the other processes are told.

use super::peers::Peers;
use super::state::{self, Runner};
use crate::app::Root;
use crate::app_state::discovery::Discovery;
use crate::app_state::session_store::SessionStore;
use crate::update::{InstallError, StartFailure, Updater};
use crate::window_list::Windows;
use crate::windows;
use filemar_core::launch::{Forwarded, ProgramCopy};
use filemar_core::store::{ConfigDir, StoredFile};
use filemar_core::update::{self, Installation, UpdateFile};
use filemar_fs::ids::Pid;
use gpui::{App, BorrowAppContext as _, WindowHandle};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often "Quit when finished" looks whether the file operations are done.
const EXIT_POLL: Duration = Duration::from_millis(250);
/// How long "Cancel and quit" waits for the cancelled operations to clean up (remove a partly written target).
const CANCEL_WAIT: Duration = Duration::from_secs(3);

/// Quits – unless file operations run: then window `from` (or the most recent one) asks what to do.
pub(super) fn try_exit(from: Option<WindowHandle<Root>>, cx: &mut App) {
    let running = crate::ops::Operations::get(cx).tasks().active_count();
    if running == 0 {
        quit(cx);
        return;
    }
    super::tray::show_hidden(cx);
    let recent =
        || Windows::get(cx).focus_order.last().and_then(|id| Windows::get(cx).handle_of(id)).and_then(windows::root);
    let Some(handle) = from.or_else(recent) else {
        quit(cx);
        return;
    };
    cx.defer(move |cx| {
        let _ = handle.update(cx, |root, window, cx| root.request_exit(window, cx));
        windows::open::activate(handle, cx);
    });
}

/// Cancels every file operation and quits once they have stopped: a cancelled copy removes its partly written
/// target on its own thread, which must not be cut off by the end of the process. Waits at most [`CANCEL_WAIT`]
/// (an operation stuck in a network call must not keep the process alive).
pub(super) fn cancel_and_quit(cx: &mut App) {
    cx.update_global::<crate::ops::Operations, _>(|ops, _| ops.cancel_all());
    let until = std::time::Instant::now() + CANCEL_WAIT;
    cx.spawn(async move |cx| {
        loop {
            let done = cx.update(|cx| crate::ops::Operations::get(cx).tasks().active_count() == 0);
            if done || std::time::Instant::now() >= until {
                cx.update(quit);
                return;
            }
            cx.background_executor().timer(EXIT_POLL / 5).await;
        }
    })
    .detach();
}

/// The process ends when its last window is gone (merged into another process' window) and none waits in the tray –
/// once the other process has the tabs (if they come back, they open here again), and after the file operations:
/// a copy cut off by the exit would leave a truncated file under its final name.
pub(super) fn last_window_gone(cx: &mut App) {
    let waiting = Runner::try_get(cx).is_some_and(|r| r.has_hidden() || r.peers().is_some_and(Peers::is_giving));
    if !cx.windows().is_empty() || waiting {
        return;
    }
    if crate::ops::Operations::get(cx).tasks().active_count() > 0 {
        exit_when_done(cx);
    } else {
        quit(cx);
    }
}

/// Quits as soon as no file operation runs any more. An operation that waits for the user (paused, held, a conflict)
/// never ends on its own: without any window (the last one went to another process) one opens with its card.
pub(super) fn exit_when_done(cx: &mut App) {
    let Some(runner) = Runner::try_get_mut(cx) else {
        return quit(cx);
    };
    if runner.begin_exit_when_done() {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            let (done, stalled) = cx.update(|cx| {
                let ops = crate::ops::Operations::get(cx);
                (ops.tasks().active_count() == 0, ops.tasks().stalled())
            });
            if done {
                cx.update(quit);
                return;
            }
            if stalled {
                cx.update(ask_in_window);
            }
            cx.background_executor().timer(EXIT_POLL).await;
        }
    })
    .detach();
}

/// No window is left to decide about operations that wait for the user: a window opens with their cards.
fn ask_in_window(cx: &mut App) {
    let hidden = Runner::try_get(cx).is_some_and(Runner::has_hidden);
    if !cx.windows().is_empty() || hidden {
        return;
    }
    windows::open_bundle(super::outside::home_bundle(), None, None, cx);
    cx.defer(|cx| cx.update_global::<crate::ops::Operations, _>(|ops, _| ops.want_stalled_cards()));
}

/// Quits the process; the session is written by [`exiting`].
pub(super) fn quit(cx: &mut App) {
    if let Some(runner) = Runner::try_get_mut(cx) {
        runner.quits();
    }
    cx.quit();
}

/// The exit itself (GPUI's quit observer): the session with every window and the settings are written, the tray
/// icon goes, the other filemar processes are told. A watchdog ends a hanging exit (`trace`).
pub(super) fn exiting(cx: &mut App) {
    let watch = filemar_ui_base::trace::ExitWatch::start();
    windows::session::collect(state::hidden_sessions(cx), cx);
    crate::app_state::startup::finish(cx);
    watch.step("session and settings saved");
    // Before the other processes are told: the one replacing this one registers itself once this one is gone.
    if let Some(end) = Runner::try_get(cx).map(Runner::end).filter(|_| !SessionStore::is_separate(cx)) {
        filemar_platform::current().system().settle_restart(end);
        watch.step("coming back after a system restart settled");
    }
    let (tray, peers) = match Runner::try_get_mut(cx) {
        Some(r) => (r.take_tray(), r.take_peers()),
        None => (None, None),
    };
    drop(tray);
    if let Some(peers) = peers {
        peers.leave(Discovery::get(cx).config_dir());
        watch.step("other filemar processes told");
    }
    filemar_platform::temp::remove();
    watch.step("temporary files removed");
}

/// The session with every window (open and in the tray), for a new process that reads it as soon as this one has
/// quit. A process that does not own the session hands over its windows in a file of its own instead, so the
/// owner's `session.json` stays.
enum Handoff {
    Session(Box<filemar_core::session::Session>, ConfigDir),
    Windows(Vec<filemar_core::session::WindowSession>, PathBuf),
}

impl Handoff {
    /// Collects every window's state now. Runs deferred (see [`restart_elevated`]), so no window is in the middle
    /// of an update and every one can be read.
    fn collect(cx: &mut App) -> Handoff {
        windows::session::collect(state::hidden_sessions(cx), cx);
        if SessionStore::is_separate(cx) {
            let path = Discovery::get(cx).config_dir().file(StoredFile::RestartHandoff(Pid::current()));
            return Handoff::Windows(SessionStore::read(cx).windows.clone(), path);
        }
        Handoff::Session(Box::new(SessionStore::read(cx).clone()), Discovery::get(cx).config_dir().clone())
    }

    /// Writes it (on a worker: never on the UI thread).
    fn write(&self) -> std::io::Result<()> {
        match self {
            Handoff::Session(session, dir) => session.save(dir),
            Handoff::Windows(windows, path) => filemar_core::store::save(path, windows),
        }
    }
}

/// Removes the windows handed to a restart that did not happen (no file: nothing to do).
fn remove_handoff(config_dir: &ConfigDir) {
    let _ = std::fs::remove_file(config_dir.file(StoredFile::RestartHandoff(Pid::current())));
}

/// The switches of the restarted process: it waits for this one (named by its process id) to quit.
fn restart_args() -> [String; 2] {
    use filemar_core::launch::Switch;
    [Switch::Restart.to_string(), Switch::FromPid(Pid::current()).to_string()]
}

/// Starts filemar again with administrator rights (the new process waits for this one to quit, then restores the
/// saved windows and tabs) and quits; stays when the user declines the prompt. Called from a window, it runs
/// after the window's update, so the session gets that window's state too.
pub(super) fn restart_elevated(cx: &mut App) {
    cx.defer(restart_elevated_now);
}

fn restart_elevated_now(cx: &mut App) {
    let handoff = Handoff::collect(cx);
    // `None`: the worker could not start (the user was told) or died; nothing happens.
    filemar_ui_base::worker::run_app(
        cx,
        "restart",
        move || handoff.write(),
        |result, cx| match result {
            Some(Ok(())) => launch_elevated(cx),
            Some(Err(e)) => filemar_ui_base::notice::error(filemar_i18n::tf!("app.not_restarted_open_tabs", e)),
            None => {}
        },
    );
}

/// The session is written: starts the new process with administrator rights and quits.
fn launch_elevated(cx: &mut App) {
    let Ok(exe) = std::env::current_exe() else { return };
    // In the program's own folder.
    let request = filemar_platform::LaunchRequest {
        program: exe.clone().into_os_string(),
        args: restart_args().map(Into::into).into(),
        dir: exe.parent().map(filemar_fs::path::LocalPath::from_system),
        run_as: filemar_platform::RunAs::Admin,
    };
    match filemar_platform::current().launcher().launch(&request) {
        Ok(filemar_platform::Started::Running) => quit(cx),
        Ok(filemar_platform::Started::Declined) => remove_handoff(Discovery::get(cx).config_dir()),
        Err(e) => {
            remove_handoff(Discovery::get(cx).config_dir());
            filemar_ui_base::notice::error(filemar_i18n::tf!("app.cannot_restart_administrator_rights", e));
        }
    }
}

/// Makes way for `newer`, a newer copy of filemar that handed over `forwarded`: the session is saved, that copy is
/// started with what was asked for (it waits for this process to quit, then restores the windows and tabs), the
/// system starts it from now on where it started this copy, and this process quits. When the copy cannot be
/// started, this process stays and shows what was asked for itself. Runs deferred like [`restart_elevated`].
pub(super) fn make_way(newer: ProgramCopy, forwarded: Forwarded, cx: &mut App) {
    cx.defer(move |cx| make_way_now(newer, forwarded, cx));
}

fn make_way_now(newer: ProgramCopy, forwarded: Forwarded, cx: &mut App) {
    let stays = |forwarded: Forwarded, cx: &mut App| {
        let new_window = forwarded.new_window();
        super::outside::on_launch(forwarded.target, new_window, cx);
    };
    // Until this process quits or stays: a second command line is shown here, as its windows are already saved.
    if Runner::try_get(cx).is_some_and(Runner::installing) {
        return stays(forwarded, cx);
    }
    set_installing(true, cx);
    let handoff = Handoff::collect(cx);
    let args: Vec<String> = restart_args().into_iter().chain(forwarded.to_command_line()).collect();
    // The session, the new process and the system's entries: never on the UI thread.
    let work = move || -> std::io::Result<()> {
        handoff.write()?;
        std::process::Command::new(newer.program()).args(args).spawn()?;
        start_from_now_on(newer.program());
        Ok(())
    };
    filemar_ui_base::worker::run_app(cx, "make-way", work, move |result, cx| match result {
        Some(Ok(())) => quit(cx),
        failed => {
            if let Some(Err(e)) = failed {
                filemar_ui_base::trace::log(&format!("cannot make way for a newer filemar: {e}"));
            }
            set_installing(false, cx);
            remove_handoff(Discovery::get(cx).config_dir());
            stays(forwarded, cx);
        }
    });
}

/// Where the system starts this copy of filemar, at login or for folders, it starts `program` from now on:
/// otherwise the older copy would come back with the next login or the next folder opened.
fn start_from_now_on(program: &Path) {
    let system = filemar_platform::current().system();
    let failed = |what: &str, e: std::io::Error| {
        filemar_ui_base::trace::log(&format!("cannot hand {what} to the newer filemar: {e}"));
    };
    if system.autostart_enabled()
        && let Err(e) = system.set_autostart(Some(program))
    {
        failed("the start at login", e);
    }
    let is_default = std::env::current_exe().is_ok_and(|own| system.default_file_manager(&own));
    if is_default && let Err(e) = system.set_default_file_manager(Some(program)) {
        failed("the default for folders", e);
    }
}

/// Puts the downloaded update in place of the program, starts it (it waits for this process to quit, then restores
/// the saved windows and tabs) and quits. On failure the old program stays and the settings' about page says why. Runs
/// deferred like [`restart_elevated`].
pub(super) fn install_update(cx: &mut App) {
    cx.defer(install_update_now);
}

fn install_update_now(cx: &mut App) {
    if Runner::try_get(cx).is_some_and(Runner::installing) {
        return;
    }
    let Some(installation) = Updater::get(cx).ready() else { return };
    // Until the new program runs or the installation failed: a second request is ignored.
    set_installing(true, cx);
    let handoff = Handoff::collect(cx);
    let replaced = installation.clone();
    // The session and the program file are written on a worker, never on the UI thread.
    let work = move || {
        handoff.write().map_err(InstallError::SaveTabs)?;
        replaced.install().map_err(InstallError::Replace)
    };
    filemar_ui_base::worker::run_app(cx, "update-install", work, move |result, cx| match result {
        Some(Ok(())) => start_update(installation, cx),
        failed => {
            set_installing(false, cx);
            remove_handoff(Discovery::get(cx).config_dir());
            Updater::get(cx).install_failed(failed.and_then(Result::err).unwrap_or(InstallError::Stopped));
        }
    });
}

/// An update is being installed (`on`) or not any more.
fn set_installing(on: bool, cx: &mut App) {
    if let Some(runner) = Runner::try_get_mut(cx) {
        runner.set_installing(on);
    }
}

/// The session is written and the new program is in place: starts it and waits for it to run.
fn start_update(installation: Installation, cx: &mut App) {
    let marker = installation.file(UpdateFile::Started);
    let _ = std::fs::remove_file(&marker);
    let spawned = std::process::Command::new(installation.program())
        .args(restart_args())
        .env(update::START_MARKER_ENV, &marker)
        .spawn();
    match spawned {
        Ok(child) => await_start(child, installation, cx),
        Err(e) => {
            set_installing(false, cx);
            let failure = InstallError::Start(e).roll_back(&installation);
            remove_handoff(Discovery::get(cx).config_dir());
            Updater::get(cx).install_failed(failure);
        }
    }
}

/// How long the new program has to confirm that it runs (it does so first thing, before it waits for this one).
const START_WAIT: Duration = Duration::from_secs(15);

/// Quits once the new program confirms that it runs. When it ends first (a library it needs is missing, it fails
/// at once) or stays silent, the update is rolled back and this process stays, with the reason on the settings'
/// updates page.
/// The waiting (file checks) runs on a worker thread.
fn await_start(mut child: std::process::Child, installation: Installation, cx: &mut App) {
    set_installing(true, cx);
    let work = move || -> Option<InstallError> {
        // Created by the new program first thing, before it removes any leftovers.
        let marker = installation.file(UpdateFile::Started);
        let until = Instant::now() + START_WAIT;
        let failure = loop {
            if marker.exists() {
                break None;
            }
            match child.try_wait() {
                Ok(Some(status)) => break Some(StartFailure::Exited(status)),
                Err(e) => break Some(StartFailure::Io(e)),
                Ok(None) if Instant::now() >= until => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Some(StartFailure::NoAnswer);
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            }
        };
        let failure = failure.map(|why| InstallError::DidNotStart(why).roll_back(&installation));
        // Removed here, never by the new program: its cleanup could take it away before this loop sees it.
        let _ = std::fs::remove_file(&marker);
        failure
    };
    filemar_ui_base::worker::run_app(cx, "update-start", work, |failure, cx| match failure.flatten() {
        None => quit(cx),
        Some(reason) => {
            set_installing(false, cx);
            remove_handoff(Discovery::get(cx).config_dir());
            Updater::get(cx).install_failed(reason);
            cx.refresh_windows();
        }
    });
}
