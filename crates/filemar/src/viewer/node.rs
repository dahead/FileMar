//! The tab of a plugin's node with contents, on the tab's worker: the plugins that show files in tabs are asked by
//! the rule for real files (the extension of the node's label); where none shows the node's type and the type
//! allows reading, filemar's own text viewer works on what the node holds – the whole text, editable where the
//! type allows writing, saved by writing the node anew.

use super::Answer;
use crate::plugins::providers::{self, About};
use crate::plugins::vfs::contents::{self, Subject};
use filemar_core::i18n::t;
use filemar_plugin_host::client::{Answer as PluginAnswer, Text};
use filemar_plugin_host::protocol::kinds::PROVIDER_VIEWER;
use std::path::Path;

/// Whether `path` names a node of a plugin (nothing on the disk).
pub(super) fn is_node(path: &Path) -> bool {
    filemar_core::virtual_folder::vfs_level(path).is_some()
}

fn failed(reason: String) -> Answer {
    Answer::Plugin(PluginAnswer::Error(reason))
}

/// What the tab of the node `path` shows; `refresh`: the user reloads it; `closed`: the tab is gone.
pub(super) fn load(path: &Path, refresh: bool, closed: &dyn Fn() -> bool) -> Answer {
    let subject = match Subject::of(path, closed) {
        Ok(subject) => subject,
        Err(e) => return failed(e.text()),
    };
    let about = About::node(path, &subject.ext);
    if providers::has(PROVIDER_VIEWER, &about) {
        return providers::viewer(&about, refresh, closed).map_or(Answer::Nothing, Answer::Plugin);
    }
    if !subject.can_read() {
        return failed(t("This item holds nothing that can be shown.").to_owned());
    }
    match contents::whole_text(path, closed) {
        Ok(text) => {
            Answer::Plugin(PluginAnswer::Text(Text { text, editable: subject.can_write(), caption: String::new() }))
        }
        Err(e) => failed(e.text()),
    }
}

/// Writes `text`, edited in the tab of the node `path`: through the plugin that shows it, else to the node.
pub(super) fn save(path: &Path, text: String) -> Answer {
    let subject = match Subject::of(path, &|| false) {
        Ok(subject) => subject,
        Err(e) => return failed(e.text()),
    };
    let about = About::node(path, &subject.ext);
    if providers::has(PROVIDER_VIEWER, &about) {
        return providers::save(&about, text).map_or(Answer::Nothing, Answer::Plugin);
    }
    match contents::write_text(path, subject.stat.node_type(), &text) {
        Ok(()) => Answer::Plugin(PluginAnswer::Done),
        Err(e) => failed(e.text()),
    }
}
