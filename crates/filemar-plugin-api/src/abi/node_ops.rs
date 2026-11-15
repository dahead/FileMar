//! Operations on nodes (API 0.9): what filemar asks a plugin to do with the nodes of its roots when the user
//! activates, searches, renames, deletes, creates, copies or moves them.
//!
//! The capabilities of a node type ([`super::FmNodeType::capabilities`]) say which of them filemar offers for its
//! nodes: a command whose capability a selected node's type lacks is off. filemar asks the user (the inline name,
//! the confirmation of a delete) and the plugin does the work.
//!
//! Each operation is a function of its own in the plugin's table ([`super::FmPluginApi`]) with a struct of its own,
//! and a **job** like every request ([`super::request`]): the plugin answers during the call or later, from any
//! thread, and the answer ends the operation.
//!
//! | Operation | Does | Needs | Answer |
//! |---|---|---|---|
//! | `activate` ([`FmActivateRequest`]) | what a double click or Enter on the nodes means | [`CAN_ACTIVATE`] | [`super::FmHostApi::answer_done`] |
//! | `search` ([`FmSearchRequest`]) | finds the nodes below a container that match a text | [`CAN_SEARCH`] | [`super::FmHostApi::answer_nodes`], in any number of batches |
//! | `rename` ([`FmRenameRequest`]) | gives a node another name | [`CAN_RENAME`] | [`super::FmHostApi::answer_address`]: the node as it is named now |
//! | `delete` ([`FmDeleteRequest`]) | removes nodes with everything below them | [`CAN_DELETE`] | [`super::FmHostApi::answer_done`] |
//! | `create` ([`FmCreateRequest`]) | makes a new node in a container | [`super::FmNodeType::creates`] | [`super::FmHostApi::answer_address`]: the new node |
//! | `transfer` ([`FmTransferRequest`]) | copies or moves nodes into a container of the same root | [`CAN_COPY`], [`CAN_MOVE`] | [`super::FmHostApi::answer_done`] |
//!
//! Every operation can fail with [`super::FmHostApi::answer_error`]: filemar shows the text to the user. filemar
//! does not read the lists again after an operation: the plugin says what changed with
//! [`super::FmHostApi::nodes_changed`] for every container it touched. An operation that reports
//! [`super::FmHostApi::job_progress`] shows as a card among filemar's file operations, with Pause
//! ([`super::EVENT_JOB_PAUSED`], [`super::EVENT_JOB_RESUMED`]) and Cancel ([`super::EVENT_JOB_CANCELLED`]): a
//! cancelled operation stops and leaves what it did so far. filemar offers no undo for operations of a plugin.

use super::{FmAddress, FmStr};

/// [`super::FmNodeType::capabilities`]: a double click or Enter on a node of the type is the plugin's to carry out
/// ([`FmActivateRequest`]). Without it filemar enters a container and opens a node whose contents it can read.
pub const CAN_ACTIVATE: u32 = 1 << 3;
/// A node of the type can be renamed ([`FmRenameRequest`]). A node that stands for a real file (a value of a field
/// of the kind `FIELD_PATH`) is renamed by filemar on the disk, also with this flag only.
pub const CAN_RENAME: u32 = 1 << 4;
/// A node of the type can be deleted ([`FmDeleteRequest`]). A node that stands for a real file is deleted by filemar
/// (into the system's trash, undoable).
pub const CAN_DELETE: u32 = 1 << 5;
/// A node of the type can be copied into a container of its root ([`FmTransferRequest`]).
pub const CAN_COPY: u32 = 1 << 6;
/// A node of the type can be moved into a container of its root ([`FmTransferRequest`]). A node that stands for a
/// real file can be cut, and filemar moves the file where it is pasted.
pub const CAN_MOVE: u32 = 1 << 7;
/// A container of the type can be searched ([`FmSearchRequest`]): the search box offers it while its children
/// are shown.
pub const CAN_SEARCH: u32 = 1 << 8;
/// Nodes deleted from a container of the type can go to a trash the plugin keeps ([`FmDeleteRequest::trash`]).
/// Without it every delete is final and filemar asks the user first.
pub const HAS_TRASH: u32 = 1 << 9;

/// [`FmActivateRequest::target`]: where the user is (a double click, Enter, "Open").
pub const ACTIVATE_DEFAULT: u32 = 0;
/// "Open in new tab".
pub const ACTIVATE_NEW_TAB: u32 = 1;
/// "Open in new window".
pub const ACTIVATE_NEW_WINDOW: u32 = 2;

/// The user activated `nodes`: a double click or Enter in a list, "Open" in a context menu, a click on a node
/// that is no container in the navigation pane, or a typed address that names such a node. What that means is the
/// plugin's matter (run a tool, show a form, navigate somewhere).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmActivateRequest {
    pub size: usize,
    pub job: u64,
    /// The activated nodes, all of one root; `node_count` elements, walked by their `size`.
    pub nodes: *const FmAddress,
    pub node_count: usize,
    /// `ACTIVATE_*`: where the user wants the result. A target the plugin does not know is [`ACTIVATE_DEFAULT`].
    pub target: u32,
}

/// The nodes below the container `node` that match `query`, typed into the search box. What matches is the
/// plugin's matter (a server-side find, an SQL `LIKE`). A match that is no child of the container carries its
/// `chain`; the values follow the fields of the container's profile.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmSearchRequest {
    pub size: usize,
    pub job: u64,
    pub node: FmAddress,
    /// Never empty.
    pub query: FmStr,
}

/// Names `node` as the user typed: `name` is not empty and differs from the node's label; anything else about it
/// (characters, length, a name that is taken) is the plugin's to check and to refuse with an error.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmRenameRequest {
    pub size: usize,
    pub job: u64,
    pub node: FmAddress,
    pub name: FmStr,
}

/// Removes `nodes`, each with everything below it. The user confirmed a final delete.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmDeleteRequest {
    pub size: usize,
    pub job: u64,
    /// All of one root; `node_count` elements, walked by their `size`.
    pub nodes: *const FmAddress,
    pub node_count: usize,
    /// 1: the nodes go to the plugin's trash (only where their container's type has [`HAS_TRASH`]); 0: they are
    /// gone for good.
    pub trash: u32,
}

/// Makes a node of the type `node_type` named `name` in `container`. The type is one of those the container's
/// type lists ([`super::FmNodeType::creates`]); `name` is what the user typed, not empty.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCreateRequest {
    pub size: usize,
    pub job: u64,
    pub container: FmAddress,
    pub node_type: FmStr,
    pub name: FmStr,
}

/// [`FmTransferRequest::mode`]: the sources stay.
pub const TRANSFER_COPY: u32 = 0;
/// The sources leave their containers.
pub const TRANSFER_MOVE: u32 = 1;

/// Copies or moves `sources`, each with everything below it, into the container `target` of the same root (cut /
/// copy and paste, a drag inside filemar). What happens when the target holds a node of the same name is the
/// plugin's matter.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmTransferRequest {
    pub size: usize,
    pub job: u64,
    /// All of the target's root; `source_count` elements, walked by their `size`.
    pub sources: *const FmAddress,
    pub source_count: usize,
    pub target: FmAddress,
    /// `TRANSFER_COPY` or `TRANSFER_MOVE`.
    pub mode: u32,
}
