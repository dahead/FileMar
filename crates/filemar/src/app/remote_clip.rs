//! Items on a server on the clipboard. Other programs cannot read them, so the system clipboard gets their
//! addresses as text and filemar remembers the items; a paste in filemar while that text is still on the clipboard
//! copies (or, after a cut, moves) them. Anything else copied meanwhile replaces the text and so ends it.

use gpui::{App, ClipboardItem, Global};
use std::path::PathBuf;

#[derive(Default)]
struct RemoteClip {
    text: String,
    paths: Vec<PathBuf>,
    cut: bool,
}

impl Global for RemoteClip {}

/// Puts `paths` (on a server) on the clipboard.
pub(super) fn put(paths: Vec<PathBuf>, cut: bool, cx: &mut App) {
    let text = paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n");
    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
    cx.set_global(RemoteClip { text, paths, cut });
}

/// The server items on the clipboard and whether they were cut, while their text is still there.
pub(super) fn current(cx: &App) -> Option<(Vec<PathBuf>, bool)> {
    let clip = cx.try_global::<RemoteClip>().filter(|c| !c.paths.is_empty())?;
    let text = cx.read_from_clipboard()?.text()?;
    (text == clip.text).then(|| (clip.paths.clone(), clip.cut))
}

/// Forgets the items (pasted after a cut).
pub(super) fn clear(cx: &mut App) {
    cx.set_global(RemoteClip::default());
}
