//! Requests about nodes (API 0.9) and their answers; see `filemar_plugin_api::abi::request`.

use serde::{Deserialize, Serialize};

/// What filemar asks a plugin about the node `chain` of its root `root`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Ask {
    /// Id of the root.
    pub root: String,
    /// The ids from the root's children down to the node; empty: the root itself.
    pub chain: Vec<String>,
    pub what: AskWhat,
}

/// The request; each takes the answers its documentation names, and [`Answer::Error`].
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum AskWhat {
    /// The children of the container: [`Answer::Nodes`] in batches or [`Answer::Message`]. `refresh`: the list
    /// shows them already.
    Children { refresh: bool },
    /// What the node says about itself: [`Answer::Description`].
    #[default]
    Describe,
    /// The node that `text` names, typed while the children of this node are shown: [`Answer::Address`].
    Resolve { text: String },
    /// The node as it is now: [`Answer::Nodes`] with that one node.
    Stat,
    /// Up to `length` bytes of what the node holds from `offset`: [`Answer::Bytes`].
    Read { offset: u64, length: u64 },
    /// Takes `bytes` into the node at `offset`, as the `WRITE_*` flags say: [`Answer::Done`].
    Write { offset: u64, bytes: super::Blob, flags: u32 },
}

/// A plugin's answer to an [`Ask`].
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
    /// The root and chain of the node an address names.
    Address {
        root: String,
        chain: Vec<String>,
    },
    /// Bytes of what a node holds; `end`: it ends with them.
    Bytes {
        bytes: super::Blob,
        end: bool,
    },
    /// The bytes of a write were taken.
    Done,
    /// The request failed: why, in filemar's language.
    Error(String),
}

impl std::fmt::Debug for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Answer::Nodes(n) => write!(f, "Nodes({} nodes)", n.len()),
            Answer::Message { text, command } => write!(f, "Message({text:?}, {command:?})"),
            Answer::Description(d) => write!(f, "Description({:?}, profile {:?})", d.title, d.profile),
            Answer::Address { root, chain } => write!(f, "Address({root:?}, {chain:?})"),
            Answer::Bytes { bytes, end } => write!(f, "Bytes({bytes:?}, end: {end})"),
            Answer::Done => write!(f, "Done"),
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
            Answer::Address { root, chain } => root.len() + strings(chain) + 15,
            Answer::Bytes { bytes, .. } => bytes.0.len() + 16,
            Answer::Done => 5,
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
            Answer::Address { root: "r".into(), chain: vec![long.clone(); 40] },
            Answer::Bytes { bytes: vec![7; 70_000].into(), end: true },
            Answer::Done,
            Answer::Error(long),
        ];
        for answer in &answers {
            let encoded = postcard::to_allocvec(answer).unwrap().len();
            assert!(answer.wire_size() >= encoded, "{answer:?}: {} < {encoded}", answer.wire_size());
        }
    }
}
