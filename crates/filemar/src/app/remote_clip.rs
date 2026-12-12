//! Items on a server on the clipboard. Other programs cannot read them, so the system clipboard gets their
//! addresses as text and filemar remembers the items; a paste in filemar while that text is still on the clipboard
//! copies (or, after a cut, moves) them. Anything else copied meanwhile replaces the text and so ends it.

use filemar_platform::{ClipboardFiles, ClipboardIntent};
use gpui::{App, ClipboardItem, Global};
use std::path::PathBuf;

#[derive(Default)]
struct RemoteClip {
    text: String,
    /// The items and what they are for; `None` once forgotten.
    files: Option<ClipboardFiles>,
}

impl Global for RemoteClip {}

/// Puts `paths` (on a server) on the clipboard.
pub(super) fn put(paths: Vec<PathBuf>, intent: ClipboardIntent, cx: &mut App) {
    let text = paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n");
    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
    let files = (!paths.is_empty()).then_some(ClipboardFiles { paths, intent });
    cx.set_global(RemoteClip { text, files });
}

/// The server items on the clipboard and what they are for, while their text is still there.
pub(super) fn current(cx: &App) -> Option<ClipboardFiles> {
    let clip = cx.try_global::<RemoteClip>()?;
    let files = clip.files.as_ref()?;
    let text = cx.read_from_clipboard()?.text()?;
    (text == clip.text).then(|| files.clone())
}

/// Esc: takes the items off the clipboard while their text is still there (the text goes as well); what they
/// were for, `None` when they are not there.
pub(super) fn cancel(cx: &mut App) -> Option<ClipboardIntent> {
    let files = current(cx)?;
    cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
    clear(cx);
    Some(files.intent)
}

/// Forgets the items (pasted after a cut).
pub(super) fn clear(cx: &mut App) {
    cx.set_global(RemoteClip::default());
}
