//! A server file opened through a local copy was saved with changes (`remote_files`): the window asks whether to
//! upload it; "Upload" replaces the file on the server, as a job of the operations panel.

use super::Root;
use super::dialog::Ask;
use super::file_ops;
use super::file_ops::Transfers;
use super::part::{WinCx, WindowRequest};
use crate::dialogs::confirm::Confirm;
use crate::ops;
use crate::remote_files::RemoteCopy;
use filemar_fs::path::ItemPath;
use filemar_fs::transfer::{ConflictPolicy, Resolution, TransferMode};
use filemar_i18n::t;
use gpui::{AppContext as _, Context, Window};

/// Asks whether to upload the saved local copy over the server file it was made of (the window's entry for
/// `remote_files`, through `windows::ask_upload`); the answer goes to the transfers part.
pub(crate) fn ask_upload(root: &mut Root, copy: RemoteCopy, window: &mut Window, cx: &mut Context<Root>) {
    root.with_part(file_ops::at, window, cx, |_, wcx| ask(copy, wcx));
}

/// The same from inside the window (a list's `RemoteEdited`).
pub(super) fn ask(copy: RemoteCopy, wcx: &mut WinCx<'_, '_>) {
    let Some(folder) = copy.remote.parent() else { return };
    let title = filemar_i18n::tf!("remote.upload_changed", copy.remote.name());
    let text = filemar_i18n::tf!("remote.upload_changed_text", folder);
    let (local, folder) = (ItemPath::Local(copy.local), ItemPath::Remote(folder));
    let buttons = vec![t("remote.upload").into(), t("remote.not_now").into()];
    let confirm = wcx.cx.new(|cx| Confirm::new(title, text, buttons, cx));
    let answer = move |_: &mut Transfers, chosen, wcx: &mut WinCx<'_, '_>| {
        if chosen == 0 {
            let (sources, target, replace) = (vec![local.clone()], folder.clone(), Resolution::Replace);
            let policy = ConflictPolicy::Fixed(replace);
            ops::transfer_with(TransferMode::Copy, sources, target, policy, wcx.read.id(), wcx.cx);
        }
    };
    wcx.request(WindowRequest::Dialog(Ask::confirm(confirm, file_ops::at, answer)));
}
