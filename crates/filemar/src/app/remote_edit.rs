//! A server file opened through a local copy was saved with changes (`remote_files`): the window asks whether to
//! upload it; "Upload" replaces the file on the server, as a job of the operations panel.

use super::Root;
use super::dialog::Ask;
use super::file_ops;
use super::file_ops::Transfers;
use super::part::{WinCx, WindowRequest};
use crate::dialogs::confirm::Confirm;
use crate::ops;
use filemar_fs::transfer::{ConflictPolicy, OpKind, Resolution};
use filemar_i18n::t;
use gpui::{AppContext as _, Context, Window};
use std::path::PathBuf;

/// Asks whether to upload the saved copy `local` over the server file `remote` (the window's entry for
/// `remote_files`, through `windows::ask_upload`); the answer goes to the transfers part.
pub(crate) fn ask_upload(
    root: &mut Root,
    local: PathBuf,
    remote: PathBuf,
    window: &mut Window,
    cx: &mut Context<Root>,
) {
    root.with_part(file_ops::at, window, cx, |_, wcx| ask(local, remote, wcx));
}

/// The same from inside the window (a list's `RemoteEdited`).
pub(super) fn ask(local: PathBuf, remote: PathBuf, wcx: &mut WinCx<'_, '_>) {
    let Some(folder) = filemar_fs::path::Place::parent_of(&remote, false, &filemar_platform::place_rules()) else {
        return;
    };
    let name = remote.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let title = filemar_i18n::tf!("remote.upload_changed", name);
    let text = filemar_i18n::tf!("remote.upload_changed_text", folder.display());
    let buttons = vec![t("remote.upload").into(), t("remote.not_now").into()];
    let confirm = wcx.cx.new(|cx| Confirm::new(title, text, buttons, cx));
    let answer = move |_: &mut Transfers, chosen, wcx: &mut WinCx<'_, '_>| {
        if chosen == 0 {
            let (sources, target, replace) = (vec![local.clone()], Some(folder.clone()), Resolution::Replace);
            let policy = ConflictPolicy::Fixed(replace);
            ops::start_transfer(OpKind::Copy, sources, target, policy, wcx.read.id(), wcx.cx);
        }
    };
    wcx.request(WindowRequest::Dialog(Ask::confirm(confirm, file_ops::at, answer)));
}
