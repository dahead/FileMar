//! A server file opened through a local copy was saved with changes (`remote_files`): the window asks whether to
//! upload it; "Upload" replaces the file on the server, as a job of the operations panel.

use super::Root;
use crate::dialogs::confirm::Confirm;
use crate::ops;
use filemar_core::file_ops::{ConflictPolicy, OpKind, Resolution};
use filemar_core::i18n::t;
use gpui::{AppContext as _, Context, Window};
use std::path::PathBuf;

impl Root {
    /// Asks whether to upload the saved copy `local` over the server file `remote`.
    pub(crate) fn ask_upload(&mut self, local: PathBuf, remote: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = filemar_core::place::Place::parent_of(&remote, false, &filemar_platform::place_rules())
        else {
            return;
        };
        let name = remote.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let title = filemar_core::tf!("remote.upload_changed", name);
        let text = filemar_core::tf!("remote.upload_changed_text", folder.display());
        let buttons = vec![t("remote.upload").into(), t("remote.not_now").into()];
        let confirm = cx.new(|cx| Confirm::new(title, text, buttons, cx));
        let answer = move |root: &mut Root, chosen, _: &mut Window, cx: &mut Context<Root>| {
            if chosen == 0 {
                let spec = ops::JobSpec::Transfer {
                    kind: OpKind::Copy,
                    sources: vec![local.clone()],
                    target: Some(folder.clone()),
                };
                ops::start_job(spec, ConflictPolicy::Fixed(Resolution::Replace), &root.id, cx);
            }
        };
        self.open_confirm(confirm, answer, window, cx);
    }
}
