//! The preview of a plugin's node with contents, on the preview worker: its plugin states what the node is, the
//! plugins that provide previews are asked by the rule for real files (the extension of the node's label), and
//! where none answers and the node's type allows reading, filemar's own previews work on what the node holds –
//! an image decoded from filemar's copy of the node (up to a size limit), a text read only as far as shown.

use super::doc;
use super::load::{self, Loaded};
use crate::plugins::providers::About;
use crate::plugins::vfs::contents::{self, Subject};
use crate::theme::metrics as m;
use filemar_core::i18n::t;
use std::path::Path;

/// Loads the preview of the node `path` (blocking); `stop`: the selection moved on.
pub fn load(path: &Path, stop: &dyn Fn() -> bool) -> Loaded {
    let subject = match Subject::of(path, stop) {
        Ok(subject) => subject,
        Err(e) => return Loaded::Message(e.text()),
    };
    let about = About { path, ext: &subject.ext, dir: subject.stat.is_container(), node: true };
    if let Some(loaded) = super::plugin::load(&about, stop) {
        return loaded;
    }
    if !subject.can_read() {
        return Loaded::Message(t("No preview for this item").into());
    }
    let ext = subject.ext.as_str();
    if filemar_platform::thumbnail::is_image_ext(ext) {
        match contents::local(path, contents::PREVIEW_MAX, stop) {
            Ok(Some(copy)) => {
                if let Some(image) = filemar_platform::thumbnail::image_thumbnail_as(&copy.file(), ext, load::IMAGE_MAX)
                {
                    return load::image_loaded(image, None);
                }
            }
            Ok(None) => return Loaded::Message(t("This item is too large for a preview").into()),
            Err(e) => return Loaded::Message(e.text()),
        }
    }
    let known_text = load::is_text_ext(ext);
    match contents::text(path, m::PREVIEW_MAX_TEXT, stop) {
        Ok(Some((text, truncated))) if known_text || !text.is_empty() => {
            let (text, cut) = load::limit_lines(text);
            Loaded::Text { doc: doc::plain(&text), truncated: truncated || cut, caption: None }
        }
        Ok(_) => Loaded::Message(t("No preview for this file type").into()),
        Err(e) => Loaded::Message(e.text()),
    }
}
