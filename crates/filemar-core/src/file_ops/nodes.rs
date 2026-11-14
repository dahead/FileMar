//! The nodes of plugins' roots as copy and move see them ([`Nodes`]): a container stands for a folder and a node
//! that holds bytes for a file; other nodes are neither a source nor a target. The binary puts the plugins behind
//! the trait (requests to the node's plugin, each answered as long as the plugin needs); core only knows the
//! paths of nodes (`virtual_folder::vfs_level`). Copies between two real folders never come here.

use crate::control::Control;
use std::path::{Path, PathBuf};

/// The times a copy carries over, seconds since the Unix epoch; `None` where unknown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Times {
    /// What the item holds last changed.
    pub changed: Option<i64>,
    /// The item was made.
    pub created: Option<i64>,
}

/// One node as its plugin states it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeMeta {
    pub path: PathBuf,
    /// Its shown name.
    pub label: String,
    /// Its id: the last segment of its path.
    pub id: String,
    pub container: bool,
    /// What it holds can be read.
    pub readable: bool,
    /// Reads and writes of it may start at an offset.
    pub can_seek: bool,
    /// The bytes it holds, where its values say.
    pub length: Option<u64>,
    pub times: Times,
}

/// What a container takes from a copy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Takes {
    /// Nodes that hold bytes can be written into it.
    pub written: bool,
    /// Those nodes can be written from an offset on (a copy that ended early continues).
    pub seek: bool,
    /// Containers can be made in it.
    pub containers: bool,
}

/// Why a request about a node failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeError {
    /// The operation was cancelled.
    Stopped,
    /// What the user reads.
    Failed(String),
}

impl NodeError {
    pub fn text(&self) -> &str {
        match self {
            NodeError::Stopped => "",
            NodeError::Failed(text) => text,
        }
    }
}

/// Reads what a node holds, chunk by chunk.
pub trait NodeRead: Send {
    /// The next bytes; `None` at the end.
    fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, NodeError>;
}

/// Writes what a node holds; dropped before [`NodeWrite::finish`], it gives the node up (a new one is gone, an
/// old one stays as it was where its plugin can do that).
pub trait NodeWrite: Send {
    fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), NodeError>;
    /// Commits what was written and gives the node `times`.
    fn finish(self: Box<Self>, times: Times) -> Result<(), NodeError>;
}

/// The plugins' nodes. Every call blocks until the plugin answered or `control` is cancelled: call it from the
/// operation's worker.
pub trait Nodes: Send + Sync {
    /// The node `path` as it is now.
    fn stat(&self, path: &Path, control: &Control) -> Result<NodeMeta, NodeError>;
    /// The children of the container `path`.
    fn children(&self, path: &Path, control: &Control) -> Result<Vec<NodeMeta>, NodeError>;
    /// What the container `path` takes.
    fn takes(&self, path: &Path, control: &Control) -> Result<Takes, NodeError>;
    /// Makes the container `name` in the container `path`; its path.
    fn create_container(&self, path: &Path, name: &str, control: &Control) -> Result<PathBuf, NodeError>;
    /// Reads `node` from `offset` (not 0 only where it can seek).
    fn read(&self, node: &NodeMeta, offset: u64, control: &Control) -> Result<Box<dyn NodeRead>, NodeError>;
    /// Writes the node `name` of the container `path`: anew, or on from `resume_at` (only where it takes seeks).
    fn write(
        &self,
        path: &Path,
        name: &str,
        resume_at: Option<u64>,
        control: &Control,
    ) -> Result<Box<dyn NodeWrite>, NodeError>;
    /// Removes `nodes` (all of one root) with everything below them, for good.
    fn delete(&self, nodes: &[PathBuf], control: &Control) -> Result<(), NodeError>;
}

/// No plugins: every request fails (tests, undo).
pub struct NoNodes;

impl NoNodes {
    fn none<T>() -> Result<T, NodeError> {
        Err(NodeError::Failed(crate::i18n::t("The plugin of this item is not running.").to_owned()))
    }
}

impl Nodes for NoNodes {
    fn stat(&self, _: &Path, _: &Control) -> Result<NodeMeta, NodeError> {
        Self::none()
    }

    fn children(&self, _: &Path, _: &Control) -> Result<Vec<NodeMeta>, NodeError> {
        Self::none()
    }

    fn takes(&self, _: &Path, _: &Control) -> Result<Takes, NodeError> {
        Self::none()
    }

    fn create_container(&self, _: &Path, _: &str, _: &Control) -> Result<PathBuf, NodeError> {
        Self::none()
    }

    fn read(&self, _: &NodeMeta, _: u64, _: &Control) -> Result<Box<dyn NodeRead>, NodeError> {
        Self::none()
    }

    fn write(&self, _: &Path, _: &str, _: Option<u64>, _: &Control) -> Result<Box<dyn NodeWrite>, NodeError> {
        Self::none()
    }

    fn delete(&self, _: &[PathBuf], _: &Control) -> Result<(), NodeError> {
        Self::none()
    }
}

/// Whether `path` names a plugin's node.
pub fn is_node(path: &Path) -> bool {
    crate::virtual_folder::vfs_level(path).is_some()
}
