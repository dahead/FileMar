//! What a node holds, for filemar's own previews, thumbnails and text viewer: where no plugin answers a request
//! about a node and its type allows reading, they work on its stream – through filemar's copy of the node
//! ([`super::cache`]), which reads only as far as they need. Everything here blocks: call it from a worker.

use super::cache::{self, Fetched};
use super::stream::{self, Stat, StreamError, Writer};
use filemar_plugin_api::abi::{CAN_READ, CAN_WRITE, TEXT_MAX_BYTES};
use std::path::Path;
use std::sync::Arc;

/// Most bytes of a node that a preview reads to show it whole (an image); a text is read only as far as shown.
pub const PREVIEW_MAX: u64 = 64 << 20;
/// Most bytes of a node that is read for its thumbnail.
pub const THUMBNAIL_MAX: u64 = 16 << 20;

/// A node as its plugin states it now, with what requests about it go by.
pub struct Subject {
    pub stat: Stat,
    /// `CAN_*` of its type.
    pub capabilities: u32,
    /// The lowercase extension of its label, without the dot: what providers and filemar's own previews go by.
    pub ext: String,
}

impl Subject {
    /// Asks the plugin of the node `path` for it; `stop` ends the wait.
    pub fn of(path: &Path, stop: &dyn Fn() -> bool) -> Result<Subject, StreamError> {
        let (stat, capabilities) = stream::node(path, stop)?;
        let ext = ext_of_label(stat.label());
        Ok(Subject { stat, capabilities, ext })
    }

    pub fn can_read(&self) -> bool {
        self.capabilities & CAN_READ != 0 && !self.stat.is_container()
    }

    pub fn can_write(&self) -> bool {
        self.capabilities & CAN_WRITE != 0 && !self.stat.is_container()
    }
}

/// The lowercase extension of a node's label, without the dot.
pub fn ext_of_label(label: &str) -> String {
    Path::new(label).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// The whole node `path` as a local file, if it holds at most `limit` bytes (`Ok(None)`: more). `stop` ends the
/// reading.
pub fn local(path: &Path, limit: u64, stop: &dyn Fn() -> bool) -> Result<Option<Arc<Fetched>>, StreamError> {
    // One byte beyond the limit: there is none when the node ends before.
    let (beyond, _) = cache::range(path, limit, 1, stop)?;
    if !beyond.is_empty() {
        return Ok(None);
    }
    cache::fetch(path, stop).map(Some)
}

/// The first `max` bytes of the node `path` as text and whether there is more; `Ok(None)` for what is no text
/// (NUL bytes, or no UTF-8).
pub fn text(path: &Path, max: usize, stop: &dyn Fn() -> bool) -> Result<Option<(String, bool)>, StreamError> {
    let (mut bytes, end) = cache::range(path, 0, max as u64, stop)?;
    if bytes.iter().take(8192).any(|&b| b == 0) {
        return Ok(None);
    }
    if !end {
        // A cut in the middle of a character is no reason to call it binary.
        let valid = match std::str::from_utf8(&bytes) {
            Ok(_) => bytes.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => return Ok(None),
        };
        bytes.truncate(valid);
    }
    Ok(String::from_utf8(bytes).ok().map(|text| (text, !end)))
}

/// The whole text of the node `path` for its tab; an error says why it cannot be shown as text.
pub fn whole_text(path: &Path, stop: &dyn Fn() -> bool) -> Result<String, StreamError> {
    use filemar_core::i18n::t;
    match text(path, TEXT_MAX_BYTES, stop)? {
        Some((text, false)) => Ok(text),
        Some((_, true)) => Err(StreamError::Failed(t("This item is too large to be shown as text.").to_owned())),
        None => Err(StreamError::Failed(t("This item holds no text.").to_owned())),
    }
}

/// Writes `text` as what the node `path` of the type `node_type` holds from now on.
pub fn write_text(path: &Path, node_type: &str, text: &str) -> Result<(), StreamError> {
    let mut writer = Writer::create(path, node_type, || false)?;
    for chunk in text.as_bytes().chunks(1 << 20) {
        writer.write_chunk(chunk)?;
    }
    writer.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_goes_by_the_extension_of_its_label() {
        assert_eq!(
            [ext_of_label("Report.PDF"), ext_of_label("notes"), ext_of_label(".hidden"), ext_of_label("a.b/c.Md")],
            ["pdf", "", "", "md"]
        );
    }
}
