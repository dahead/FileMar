//! Process-wide actions started from a window: put a downloaded update in place and restart into it.

use crate::shared::Shared;
use gpui::{App, BorrowAppContext as _};

/// Puts the downloaded update in place of the program, starts it (it waits for this process to quit, then restores
/// the saved windows and tabs) and quits. On failure the old program stays and the updates page says why.
pub fn install_update(cx: &mut App) {
    use filemar_core::update;
    let Some((exe, new_exe)) = Shared::get(cx).update.ready() else { return };
    let shared = Shared::get(cx);
    // Written right here, once: the new process reads it as soon as this one has quit.
    if let Err(e) = shared.session.save(&shared.config_dir) {
        shared.update.install_failed(filemar_core::tf!("Cannot save the open tabs: {}", e));
        return;
    }
    if let Err(e) = update::swap(&exe, &new_exe) {
        shared.update.install_failed(filemar_core::tf!("Cannot replace the program: {}", e));
        return;
    }
    match std::process::Command::new(&exe).arg(filemar_platform::RESTART_SWITCH).spawn() {
        Ok(_) => {
            cx.update_global::<Shared, _>(|s, _| s.finish());
            cx.quit();
        }
        Err(e) => {
            let _ = update::rollback(&exe, &new_exe);
            Shared::get(cx).update.install_failed(filemar_core::tf!("Cannot start the new version: {}", e));
        }
    }
}
