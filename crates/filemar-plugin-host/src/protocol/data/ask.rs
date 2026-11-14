//! Requests about nodes and files (API 0.9) and their answers; see `filemar_plugin_api::abi::request` and
//! `filemar_plugin_api::abi::file`.

use serde::{Deserialize, Serialize};

/// A value a write sets (the SDK's owned value; [`super::Value`] is one borrowed from a [`super::NodeList`]).
pub use filemar_plugin_api::Value as OwnedValue;
/// A node's root and the ids down to it, the text of a file for its tab and a value a write sets: the SDK's types as
/// they are.
pub use filemar_plugin_api::{Address, Text};

/// What filemar asks a plugin about the node `node`, or to do with it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Ask {
    /// The node asked about; for a request that names its nodes itself ([`AskWhat::Activate`],
    /// [`AskWhat::Delete`]) their root.
    pub node: Address,
    pub what: AskWhat,
}

/// The request; each takes the answers its documentation names, and [`Answer::Error`].
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum AskWhat {
    /// The children of the node: [`Answer::Nodes`] in batches or [`Answer::Message`]. `refresh`: the list
    /// shows them already; `place`: where they are shown (`PLACE_*`).
    Children { refresh: bool, place: u32 },
    /// What the node says about itself: [`Answer::Description`].
    #[default]
    Describe,
    /// The node that `text` names, typed while the children of this node are shown: [`Answer::Address`].
    Resolve { text: String },
    /// The node as it is now: [`Answer::Nodes`] with that one node.
    Stat,
    /// Up to `length` bytes of what the node holds from `offset`: [`Answer::Bytes`].
    Read { offset: u64, length: u64 },
    /// Takes `bytes` into the node at `offset`, as the `WRITE_*` flags say, and with the last write the
    /// `values` (following the fields of its container's profile): [`Answer::Done`].
    Write { offset: u64, bytes: super::Blob, flags: u32, values: Vec<OwnedValue> },
    /// The user activated `nodes` (`target`: `ACTIVATE_*`): [`Answer::Done`].
    Activate { nodes: Vec<Address>, target: u32 },
    /// The nodes below the node that match `query`: [`Answer::Nodes`] in batches.
    Search { query: String },
    /// Names the node `name`: [`Answer::Address`], the node as it is named now.
    Rename { name: String },
    /// Removes `nodes` (`trash`: into the plugin's trash): [`Answer::Done`].
    Delete { nodes: Vec<Address>, trash: bool },
    /// Makes a node of the type `node_type` named `name` in the node: [`Answer::Address`], the new node.
    Create { node_type: String, name: String },
    /// Copies or moves (`moving`) `sources` into the node: [`Answer::Done`].
    Transfer { sources: Vec<Address>, moving: bool },
}

/// What filemar asks a plugin about a file of a type one of its providers is registered for; `provider` is that
/// provider's id. Each takes the answers its documentation names, and [`Answer::Error`].
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum FileAsk {
    /// The icon of the file type `extension` at `pixels`: [`Answer::Image`].
    Icon { provider: String, extension: String, pixels: u32 },
    /// The thumbnail of the file `path` at `pixels`: [`Answer::Image`].
    Thumbnail { provider: String, path: String, pixels: u32 },
    /// The preview of `path`: [`Answer::Image`] or [`Answer::Document`].
    Preview { provider: String, path: String },
    /// The rows of the Properties section for `path`, one of the dialog's `paths`: [`Answer::Rows`].
    Properties { provider: String, path: String, paths: Vec<String> },
    /// What the tab of the file `path` shows: [`Answer::Text`] or [`Answer::Document`]. `refresh`: the user
    /// reloads it.
    Viewer { provider: String, path: String, refresh: bool },
    /// Writes `text` to the file `path`: [`Answer::Done`].
    Save { provider: String, path: String, text: String },
}

impl FileAsk {
    /// The id of the provider asked.
    pub fn provider(&self) -> &str {
        match self {
            FileAsk::Icon { provider, .. }
            | FileAsk::Thumbnail { provider, .. }
            | FileAsk::Preview { provider, .. }
            | FileAsk::Properties { provider, .. }
            | FileAsk::Viewer { provider, .. }
            | FileAsk::Save { provider, .. } => provider,
        }
    }
}

impl std::fmt::Debug for FileAsk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileAsk::Icon { provider, extension, pixels } => write!(f, "Icon({provider:?}, {extension:?}, {pixels})"),
            FileAsk::Thumbnail { provider, path, pixels } => write!(f, "Thumbnail({provider:?}, {path:?}, {pixels})"),
            FileAsk::Preview { provider, path } => write!(f, "Preview({provider:?}, {path:?})"),
            FileAsk::Properties { provider, path, paths } => {
                write!(f, "Properties({provider:?}, {path:?}, {} paths)", paths.len())
            }
            FileAsk::Viewer { provider, path, refresh } => write!(f, "Viewer({provider:?}, {path:?}, {refresh})"),
            FileAsk::Save { provider, path, text } => write!(f, "Save({provider:?}, {path:?}, {} bytes)", text.len()),
        }
    }
}

/// A plugin's answer to an [`Ask`] or a [`FileAsk`].
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Answer {
    /// Nodes; boxed, so the other answers stay small.
    Nodes(Box<super::NodeList>),
    /// A message instead of children, with the id of a command of the plugin as its button.
    Message {
        text: String,
        command: String,
    },
    Description(Box<super::Description>),
    /// The node an address names.
    Address(Address),
    /// Bytes of what a node holds; `end`: it ends with them.
    Bytes {
        bytes: super::Blob,
        end: bool,
    },
    /// The bytes of a write were taken, or the text of a save written.
    Done,
    /// An image: straight RGBA, `width * height * 4` bytes.
    Image {
        width: u32,
        height: u32,
        rgba: super::Blob,
    },
    /// A styled document with the text shown beside it.
    Document {
        lines: Vec<super::DocLine>,
        wrap: bool,
        caption: String,
    },
    /// Label / value rows of a Properties section.
    Rows(Vec<(String, String)>),
    /// A file's text for its tab.
    Text(Text),
    /// The request failed: why, in filemar's language.
    Error(String),
}

impl std::fmt::Debug for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Answer::Nodes(n) => write!(f, "Nodes({} nodes)", n.len()),
            Answer::Message { text, command } => write!(f, "Message({text:?}, {command:?})"),
            Answer::Description(d) => write!(f, "Description({:?}, profile {:?})", d.title, d.profile),
            Answer::Address(node) => write!(f, "Address({:?}, {:?})", node.root, node.chain),
            Answer::Bytes { bytes, end } => write!(f, "Bytes({bytes:?}, end: {end})"),
            Answer::Done => write!(f, "Done"),
            Answer::Image { width, height, .. } => write!(f, "Image({width}x{height})"),
            Answer::Document { lines, .. } => write!(f, "Document({} lines)", lines.len()),
            Answer::Rows(rows) => write!(f, "Rows({} rows)", rows.len()),
            Answer::Text(t) => write!(f, "Text({} bytes, editable: {})", t.text.len(), t.editable),
            Answer::Error(reason) => write!(f, "Error({reason:?})"),
        }
    }
}

impl Answer {
    /// Bytes a message takes for the answer, a little more rather than less (a length prefix counts 5 bytes).
    pub fn wire_size(&self) -> usize {
        let strings = |list: &[String]| list.iter().map(|s| s.len() + 5).sum::<usize>();
        match self {
            Answer::Nodes(n) => n.wire_size() + 10,
            Answer::Message { text, command } => text.len() + command.len() + 15,
            Answer::Description(d) => {
                strings(&d.selected) + d.title.len() + d.address.len() + d.status.len() + d.profile.len() + 30
            }
            Answer::Address(node) => node.root.len() + strings(&node.chain) + 15,
            Answer::Bytes { bytes, .. } => bytes.0.len() + 16,
            Answer::Done => 5,
            Answer::Image { rgba, .. } => rgba.0.len() + 21,
            Answer::Document { lines, caption, .. } => {
                let spans = |l: &super::DocLine| l.spans.iter().map(|(text, _)| text.len() + 10).sum::<usize>();
                let image = |l: &super::DocLine| l.image.as_ref().map_or(1, |i| i.rgba.0.len() + 16);
                lines.iter().map(|l| spans(l) + image(l) + 15).sum::<usize>() + caption.len() + 15
            }
            Answer::Rows(rows) => rows.iter().map(|(label, value)| label.len() + value.len() + 10).sum::<usize>() + 10,
            Answer::Text(t) => t.text.len() + t.caption.len() + 15,
            Answer::Error(reason) => reason.len() + 10,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_size_is_not_less_than_the_encoded_size() {
        let long = "/home/user/".repeat(300);
        let answers = [
            Answer::Message { text: long.clone(), command: "connect".into() },
            Answer::Description(Box::new(crate::protocol::Description {
                title: long.clone(),
                selected: vec![long.clone(); 3],
                ..Default::default()
            })),
            Answer::Address(Address { root: "r".into(), chain: vec![long.clone(); 40] }),
            Answer::Bytes { bytes: vec![7; 70_000].into(), end: true },
            Answer::Done,
            Answer::Image { width: 64, height: 64, rgba: vec![7; 64 * 64 * 4].into() },
            Answer::Document {
                lines: vec![
                    crate::protocol::DocLine {
                        style: 1,
                        level: 2,
                        spans: vec![(long.clone(), 3), ("x".into(), 1)],
                        image: Some(crate::protocol::DocImage { width: 3, height: 2, rgba: vec![9; 24].into() }),
                    };
                    50
                ],
                wrap: true,
                caption: "c".into(),
            },
            Answer::Rows(vec![(long.clone(), "v".into()); 20]),
            Answer::Text(Text { text: long.repeat(40), editable: true, caption: "UTF-8".into() }),
            Answer::Error(long),
        ];
        for answer in &answers {
            let encoded = postcard::to_allocvec(answer).unwrap().len();
            assert!(answer.wire_size() >= encoded, "{answer:?}: {} < {encoded}", answer.wire_size());
        }
    }
}
