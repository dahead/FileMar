//! What the opened copies tell the user, brought to the UI thread: a write-back that failed shows in the status
//! bar of the window the user works in, and a copy saved while its node changed in its plugin asks there whether
//! the copy replaces the node.

use crate::dialogs::confirm::Confirm;
use crate::shared::Shared;
use filemar_core::i18n::t;
use filemar_core::tf;
use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{App, AppContext as _};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

/// Something for the user.
pub enum Msg {
    /// A write-back failed: why.
    Error(String),
    /// The copy of `node` was saved, but the node changed in `plugin` since it was opened.
    Ask { node: PathBuf, label: String, plugin: String },
}

static SENDER: Mutex<Option<UnboundedSender<Msg>>> = Mutex::new(None);

/// Hands `msg` to the UI thread; callable from any thread. Lost before [`start`].
pub fn send(msg: Msg) {
    if let Some(sender) = &*SENDER.lock().unwrap_or_else(PoisonError::into_inner) {
        let _ = sender.unbounded_send(msg);
    }
}

/// Starts taking the messages on the UI thread.
pub fn start(cx: &mut App) {
    let (tx, mut rx) = unbounded();
    *SENDER.lock().unwrap_or_else(PoisonError::into_inner) = Some(tx);
    cx.spawn(async move |cx| {
        while let Some(msg) = rx.next().await {
            cx.update(|cx| show(msg, cx));
        }
    })
    .detach();
}

fn show(msg: Msg, cx: &mut App) {
    match msg {
        Msg::Error(text) => crate::plugins::actions::on_window(cx, |root, _, cx| root.show_message(text, true, cx)),
        Msg::Ask { node, label, plugin } => ask(node, label, plugin, cx),
    }
}

/// "“report.pdf” changed in SFTP": the copy replaces the node, or the node stays as it is (also Esc, and the answer
/// when another dialog is open).
fn ask(node: PathBuf, label: String, plugin: String, cx: &mut App) {
    let plugin = Shared::get(cx).plugins.name(&plugin);
    let mut asked = false;
    crate::plugins::actions::on_window(cx, |root, window, cx| {
        asked = true;
        let title = tf!("“{}” changed in {} after you opened it", label, plugin);
        let text = t("Your program saved changes to the copy. They can replace the item, or the item stays as it is.");
        let buttons = vec![t("Replace the item").into(), t("Keep the item").into()];
        let confirm = cx.new(|cx| Confirm::new(title, text, buttons, cx));
        let node = node.clone();
        root.open_confirm(
            confirm,
            move |_, chosen, _, _| {
                let node = node.clone();
                crate::dialogs::spawn_worker("save opened item", move || super::answer(&node, chosen == 0));
            },
            window,
            cx,
        );
    });
    if !asked {
        crate::dialogs::spawn_worker("save opened item", move || super::answer(&node, false));
    }
}
