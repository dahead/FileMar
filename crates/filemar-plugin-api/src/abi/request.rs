//! Requests about nodes (API 0.9): what filemar asks a plugin about the nodes of its roots, and how the plugin
//! answers.
//!
//! Each request is a function of its own in the plugin's table ([`super::FmPluginApi`]) with a struct of its own
//! that holds exactly what the request needs. Each is a **job**: its number is in the request, and the plugin
//! answers it with the host's answer function for that request – during the call or later, from any thread:
//!
//! | Request | Asks for | Answer |
//! |---|---|---|
//! | `children` ([`FmChildrenRequest`]) | the children of a container | [`super::FmHostApi::answer_nodes`], in any number of batches, or [`super::FmHostApi::answer_message`] |
//! | `describe` ([`FmDescribeRequest`]) | what a node says about itself | [`super::FmHostApi::answer_description`] |
//! | `resolve` ([`FmResolveRequest`]) | the node a typed address names | [`super::FmHostApi::answer_address`] |
//! | `stat` ([`FmStatRequest`]) | one node as it is now | [`super::FmHostApi::answer_nodes`] with that node |
//! | `read` ([`FmReadRequest`]) | bytes of what a node holds | [`super::FmHostApi::answer_bytes`] |
//! | `write` ([`FmWriteRequest`]) | to take bytes into a node | [`super::FmHostApi::answer_done`] |
//!
//! What filemar asks a plugin to do with its nodes – activate, search, rename, delete, create, copy and move – are
//! requests of the same kind, each with its function and struct ([`super::node_ops`]).
//!
//! Every request can fail with [`super::FmHostApi::answer_error`]. An answer of another request's kind is refused
//! (`INVALID_ARGUMENT`). The request function returns `OK` when the plugin took the request; any other status
//! ends the job without an answer. While a job is open the plugin reports with
//! [`super::FmHostApi::job_progress`] and hears [`super::EVENT_JOB_CANCELLED`] when nobody waits any more. No
//! request has a time limit.
//!
//! A function the plugin leaves null is a request it does not answer: `children` shows an empty list, `describe`
//! the defaults, the others fail.

use super::{FmAddress, FmStr};
use std::ffi::c_void;

/// [`super::FmNodeType::capabilities`]: what a node of the type holds can be read ([`FmStatRequest`],
/// [`FmReadRequest`]).
pub const CAN_READ: u32 = 1 << 0;
/// It can be written, and a node of the type created by writing ([`FmStatRequest`], [`FmWriteRequest`]).
pub const CAN_WRITE: u32 = 1 << 1;
/// Reads and writes may start at any offset. Without it filemar reads and writes a node only from its start to
/// its end.
pub const CAN_SEEK: u32 = 1 << 2;
/// All capabilities this API version knows: these and those of the operations on nodes ([`super::node_ops`]).
pub const CAN_ALL: u32 = CAN_READ
    | CAN_WRITE
    | CAN_SEEK
    | super::CAN_ACTIVATE
    | super::CAN_RENAME
    | super::CAN_DELETE
    | super::CAN_COPY
    | super::CAN_MOVE
    | super::CAN_SEARCH
    | super::HAS_TRASH;

/// Most bytes of one read's answer and of one write.
pub const STREAM_CHUNK_MAX: usize = 16 << 20;

/// [`FmChildrenRequest::place`]: a list shows the children.
pub const PLACE_LIST: u32 = 0;
/// The navigation pane shows them: under a section ([`super::FmNodeSection`]) or under a node the user expanded
/// there ([`super::NODE_HAS_CHILDREN`]).
pub const PLACE_NAVIGATION: u32 = 1;
/// A surface of the plugin shows them ([`super::FmNodeContent`]): its node's children, or those of a node
/// expanded in its tree.
pub const PLACE_PANE: u32 = 2;

/// The children of `node`: of a container for a list, of any node that says it has children for the navigation
/// pane. A plugin may answer each place differently – every table for the list, the pinned ones for the pane. A
/// place the plugin does not know is one it shows nothing in.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmChildrenRequest {
    pub size: usize,
    pub job: u64,
    pub node: FmAddress,
    /// 0: a list shows the children for the first time (navigating to the container, also back and forward);
    /// 1: it shows them already and reads them again (the user refreshed, the plugin called `refresh`).
    pub refresh: u32,
    /// `PLACE_*`: where the children are shown.
    pub place: u32,
}

/// What `node` says about itself: asked when a list visits a container (once per visit, not on a refresh), and
/// for any node whose address text filemar needs (Copy path).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmDescribeRequest {
    pub size: usize,
    pub job: u64,
    pub node: FmAddress,
}

/// The node that `text` names, typed into the address bar.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmResolveRequest {
    pub size: usize,
    pub job: u64,
    /// The container whose children are shown: the base of relative input (`..`, `a/b` are the plugin's to read).
    /// For an address typed with the root's scheme: the root itself.
    pub base: FmAddress,
    pub text: FmStr,
}

/// The one node `node` as it is now, with the values of its container's profile.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmStatRequest {
    pub size: usize,
    pub job: u64,
    pub node: FmAddress,
}

/// Up to `length` bytes of what `node` holds, from `offset`. Fewer bytes than asked are fine, filemar asks for the
/// rest. Without [`CAN_SEEK`] the reads of a node come in order: the first at 0, each next where the last answer
/// ended.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmReadRequest {
    pub size: usize,
    pub job: u64,
    pub node: FmAddress,
    pub offset: u64,
    /// At most [`STREAM_CHUNK_MAX`].
    pub length: u64,
}

/// [`FmWriteRequest::flags`]: the node may be missing: create it. Without it a missing node is an error.
pub const WRITE_CREATE: u32 = 1 << 0;
/// What the node held before goes: after this write it ends where the written bytes end.
pub const WRITE_TRUNCATE: u32 = 1 << 1;
/// The last write of the node: the plugin commits what was written (an upload ends, a transaction closes) and
/// takes the request's values.
pub const WRITE_FINISH: u32 = 1 << 2;
/// filemar gives the node up (the user cancelled, an error): the request has no bytes, and the plugin drops what
/// was written since the first write – a node created by it is gone, one that existed is as it was where the
/// plugin can do that.
pub const WRITE_DISCARD: u32 = 1 << 3;
/// All write flags this API version knows.
pub const WRITE_ALL: u32 = WRITE_CREATE | WRITE_TRUNCATE | WRITE_FINISH | WRITE_DISCARD;

/// Takes `bytes` into `node` at `offset`. The writes of a node come in order, one after the other's answer, the
/// first with [`WRITE_TRUNCATE`] unless filemar continues a node ([`CAN_SEEK`]); the last has [`WRITE_FINISH`],
/// or [`WRITE_DISCARD`] follows. A node filemar copies is written into the container whose child it becomes, as
/// the child with the copied item's name as its id; a container it copies is made with `create` first. After such
/// a copy filemar reads the children of the containers it wrote into again.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmWriteRequest {
    pub size: usize,
    pub job: u64,
    pub node: FmAddress,
    pub offset: u64,
    /// `byte_count` bytes (at most [`STREAM_CHUNK_MAX`]), borrowed for the call.
    pub bytes: *const u8,
    pub byte_count: usize,
    /// `WRITE_*` flags.
    pub flags: u32,
    /// The values the node takes, following the fields of the profile of its container (`value_count` elements,
    /// walked by their `size`, borrowed for the call); [`super::VALUE_NONE`] for a field filemar leaves as it is.
    /// Only the last write ([`WRITE_FINISH`]) has any: when filemar copies a real file or another node, the
    /// fields of the kinds [`super::FIELD_CHANGED`] and [`super::FIELD_CREATED`] carry its times.
    pub values: *const super::FmValue,
    pub value_count: usize,
}

/// [`super::FmHostApi::read`]: receives the bytes, borrowed for the call; `end`: 1 when the file ends with them.
pub type FmBytesSink = unsafe extern "C" fn(user: *mut c_void, bytes: *const u8, count: usize, end: u32);
