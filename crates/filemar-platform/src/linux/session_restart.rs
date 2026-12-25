//! filemar comes back after a system restart: while it runs, `~/.config/autostart/filemar-restart.desktop`
//! (freedesktop autostart specification) starts it with its windows at the next login. Quitting removes the entry;
//! the end of the login session, which gives programs no notice of its own, leaves it.
//!
//! When filemar starts at login anyway, the entry is hidden, so it does not start twice; it still tells that start to
//! bring the windows back.

use super::{autostart, desktop_entry, installation, xdg};
use crate::types::ProcessEnd;
use filemar_core::launch::Switch;
use filemar_core::store::ConfigDir;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

/// How long Plasma's session manager has to answer: quitting waits for it.
const ANSWER_WAIT: Duration = Duration::from_millis(500);

fn entry_path() -> PathBuf {
    xdg::config_home().join("autostart").join("filemar-restart.desktop")
}

/// Whether the last filemar ended without quitting: with its login session, or in a crash.
pub(super) fn is_left() -> bool {
    !ConfigDir::is_overridden() && entry_path().is_file()
}

/// Writes the entry. The entry would start filemar with the usual config folder, so a process with one of its own
/// writes none.
pub(super) fn register() -> io::Result<()> {
    if ConfigDir::is_overridden() {
        return Ok(());
    }
    let program = match installation::installation() {
        Ok(installation) => installation.program().to_path_buf(),
        Err(_) => std::env::current_exe()?,
    };
    let exec = format!("{} {}", desktop_entry::exec_arg(&program.to_string_lossy()), Switch::Restart);
    let hidden = autostart::is_enabled();
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=filemar\nComment=Windows open at the last logout\nExec={exec}\n\
         Icon=filemar\nTerminal=false\nNoDisplay=true\nHidden={hidden}\n"
    );
    let file = entry_path();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(file, text)
}

/// Start at login was turned on or off: an entry that is there follows it.
pub(super) fn follow_autostart() -> io::Result<()> {
    if is_left() { register() } else { Ok(()) }
}

/// The process ends: the entry goes, unless the login session ends with it.
pub(super) fn settle(end: ProcessEnd) -> io::Result<()> {
    let stays = match end {
        // Plasma closes every window at logout, which looks like quitting.
        ProcessEnd::Quit => plasma_logs_out(),
        ProcessEnd::FromOutside => true,
    };
    if stays || ConfigDir::is_overridden() {
        return Ok(());
    }
    match std::fs::remove_file(entry_path()) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Whether Plasma's session manager is ending the session; `false` on other desktops.
fn plasma_logs_out() -> bool {
    let ask = || -> zbus::Result<bool> {
        let conn = zbus::blocking::connection::Builder::session()?.method_timeout(ANSWER_WAIT).build()?;
        let reply = conn.call_method(
            Some("org.kde.ksmserver"),
            "/KSMServer",
            Some("org.kde.KSMServerInterface"),
            "isShuttingDown",
            &(),
        )?;
        reply.body().deserialize()
    };
    ask().unwrap_or(false)
}
