//! Requests about nodes in the Rust SDK (API 0.9, [`crate::abi::request`]): one type per request, each with the
//! answer it takes.
//!
//! A plugin answers a request from its method of [`crate::Plugin`] ([`Answer::Now`]) or later, from any thread,
//! with the host's answer function of that request ([`Answer::Later`], e.g. [`crate::Host::answer_nodes`]).

use crate::abi::{self, FmChildrenRequest, FmDescribeRequest, FmReadRequest, FmResolveRequest, FmStatRequest};
use crate::abi::{FmAddress, FmWriteRequest};
use crate::{Address, Node};

/// What a plugin's method does with a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer<T> {
    /// The answer.
    Now(T),
    /// The plugin took the request and answers it later with the host's answer function for it, using the
    /// request's `job`.
    Later,
    /// The request failed: why, in filemar's language – filemar shows it to the user.
    Error(String),
    /// The plugin does not answer requests of this kind; filemar says so in its own words.
    Refused,
}

/// The children of the container `node` ([`crate::Plugin::children`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChildrenRequest {
    pub job: u64,
    pub node: Address,
    /// The list shows the children already and reads them again; false: it shows them for the first time.
    pub refresh: bool,
    /// Where the children are shown.
    pub place: Place,
}

/// Where the children a plugin is asked for are shown ([`ChildrenRequest::place`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// A list.
    #[default]
    List,
    /// The navigation pane: under a section that shows a node's children, or under a node expanded there.
    Navigation,
    /// A surface of the plugin ([`crate::NodeSurface`]): its node's children, or those of a node expanded in its
    /// tree.
    Pane,
    /// A place this version of the SDK does not know: show nothing there.
    Other(u32),
}

impl Place {
    fn from_abi(place: u32) -> Place {
        match place {
            abi::PLACE_LIST => Place::List,
            abi::PLACE_NAVIGATION => Place::Navigation,
            abi::PLACE_PANE => Place::Pane,
            other => Place::Other(other),
        }
    }
}

/// What [`crate::Plugin::children`] answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Children {
    /// All children. A plugin that has them in parts answers [`Answer::Later`] and hands them to
    /// [`crate::Host::answer_nodes`] in batches.
    Nodes(Vec<Node>),
    /// A message instead of children (e.g. "Not connected"), with the id of one of the plugin's commands shown
    /// as a button below it (empty: none).
    Message { text: String, command: String },
}

/// What `node` says about itself ([`crate::Plugin::describe`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DescribeRequest {
    pub job: u64,
    pub node: Address,
}

/// The node that `text` names, typed into the address bar ([`crate::Plugin::resolve`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolveRequest<'a> {
    pub job: u64,
    /// The container whose children are shown, the base of relative input; the root itself for an address typed
    /// with the root's scheme.
    pub base: Address,
    pub text: &'a str,
}

/// The one node `node` as it is now ([`crate::Plugin::stat`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatRequest {
    pub job: u64,
    pub node: Address,
}

/// Up to `length` bytes of what `node` holds, from `offset` ([`crate::Plugin::read`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadRequest {
    pub job: u64,
    pub node: Address,
    pub offset: u64,
    pub length: u64,
}

/// Bytes of what a node holds ([`crate::Plugin::read`], [`crate::Host::answer_bytes`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bytes {
    /// At most [`abi::STREAM_CHUNK_MAX`]; fewer than asked are fine.
    pub bytes: Vec<u8>,
    /// The node ends with them.
    pub end: bool,
}

/// How a write treats the node ([`WriteRequest::flags`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WriteFlags {
    /// The node may be missing: create it.
    pub create: bool,
    /// What the node held before goes: it ends where the written bytes end.
    pub truncate: bool,
    /// The last write: commit what was written.
    pub finish: bool,
    /// filemar gives the node up: drop what was written since the first write (no bytes come with it).
    pub discard: bool,
}

/// Takes `bytes` into `node` at `offset` ([`crate::Plugin::write`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteRequest<'a> {
    pub job: u64,
    pub node: Address,
    pub offset: u64,
    pub bytes: &'a [u8],
    pub flags: WriteFlags,
    /// The values the node takes, following the fields of its container's profile; [`crate::Value::None`] for a
    /// field to leave as it is. Only the last write ([`WriteFlags::finish`]) has any: the times of what filemar
    /// copies, in the fields of the kinds [`crate::FieldKind::Changed`] and [`crate::FieldKind::Created`].
    pub values: Vec<crate::Value>,
}

/// # Safety
/// `raw` must be null or point to a request of the type, everything it points to readable for the call.
unsafe fn read<T: abi::Growable>(raw: *const T) -> Option<T> {
    // SAFETY: forwarded.
    unsafe { abi::read_struct(raw) }
}

/// # Safety
/// Everything `raw` points to must be readable for the call.
unsafe fn address(raw: &FmAddress) -> Option<Address> {
    // SAFETY: forwarded.
    unsafe { Address::from_abi(raw) }
}

impl ChildrenRequest {
    /// # Safety
    /// `raw` must be null or point to a valid request, readable for the call.
    pub(crate) unsafe fn from_abi(raw: *const FmChildrenRequest) -> Option<ChildrenRequest> {
        // SAFETY: forwarded.
        unsafe {
            let r = read(raw)?;
            let place = Place::from_abi(r.place);
            Some(ChildrenRequest { job: r.job, node: address(&r.node)?, refresh: r.refresh != 0, place })
        }
    }
}

impl DescribeRequest {
    /// # Safety
    /// `raw` must be null or point to a valid request, readable for the call.
    pub(crate) unsafe fn from_abi(raw: *const FmDescribeRequest) -> Option<DescribeRequest> {
        // SAFETY: forwarded.
        unsafe {
            let r = read(raw)?;
            Some(DescribeRequest { job: r.job, node: address(&r.node)? })
        }
    }
}

impl<'a> ResolveRequest<'a> {
    /// # Safety
    /// `raw` must be null or point to a valid request whose text lives for `'a`.
    pub(crate) unsafe fn from_abi(raw: *const FmResolveRequest) -> Option<ResolveRequest<'a>> {
        // SAFETY: forwarded.
        unsafe {
            let r = read(raw)?;
            Some(ResolveRequest { job: r.job, base: address(&r.base)?, text: r.text.as_str().ok()? })
        }
    }
}

impl StatRequest {
    /// # Safety
    /// `raw` must be null or point to a valid request, readable for the call.
    pub(crate) unsafe fn from_abi(raw: *const FmStatRequest) -> Option<StatRequest> {
        // SAFETY: forwarded.
        unsafe {
            let r = read(raw)?;
            Some(StatRequest { job: r.job, node: address(&r.node)? })
        }
    }
}

impl ReadRequest {
    /// # Safety
    /// `raw` must be null or point to a valid request, readable for the call.
    pub(crate) unsafe fn from_abi(raw: *const FmReadRequest) -> Option<ReadRequest> {
        // SAFETY: forwarded.
        unsafe {
            let r = read(raw)?;
            Some(ReadRequest { job: r.job, node: address(&r.node)?, offset: r.offset, length: r.length })
        }
    }
}

impl<'a> WriteRequest<'a> {
    /// # Safety
    /// `raw` must be null or point to a valid request whose bytes live for `'a`.
    pub(crate) unsafe fn from_abi(raw: *const FmWriteRequest) -> Option<WriteRequest<'a>> {
        // SAFETY: forwarded.
        unsafe {
            let r = read(raw)?;
            let bytes = if r.bytes.is_null() { &[] } else { std::slice::from_raw_parts(r.bytes, r.byte_count) };
            let has = |flag: u32| r.flags & flag != 0;
            let flags = WriteFlags {
                create: has(abi::WRITE_CREATE),
                truncate: has(abi::WRITE_TRUNCATE),
                finish: has(abi::WRITE_FINISH),
                discard: has(abi::WRITE_DISCARD),
            };
            let values =
                abi::elements(r.values, r.value_count)?.map(|v| crate::Value::from_abi(&v)).collect::<Option<_>>()?;
            Some(WriteRequest { job: r.job, node: address(&r.node)?, offset: r.offset, bytes, flags, values })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::{FmStr, FmStrList};

    #[test]
    fn a_write_request_carries_its_node_bytes_and_flags() {
        let chain = [FmStr::new(".."), FmStr::new(""), FmStr::new("a/b")];
        let node =
            FmAddress { size: size_of::<FmAddress>(), root: FmStr::new("remote"), chain: FmStrList::new(&chain) };
        let values = [crate::Value::None.to_abi(), crate::Value::Number(1_600_000_000).to_abi()];
        let raw = FmWriteRequest {
            size: size_of::<FmWriteRequest>(),
            job: 42,
            node,
            offset: 7,
            bytes: b"abc".as_ptr(),
            byte_count: 3,
            flags: abi::WRITE_CREATE | abi::WRITE_FINISH,
            values: values.as_ptr(),
            value_count: values.len(),
        };
        // SAFETY: `raw` and what it points to live for the test.
        let request = unsafe { WriteRequest::from_abi(&raw) }.unwrap();
        assert_eq!((request.node.root.as_str(), request.node.chain.len()), ("remote", 3));
        assert_eq!((request.job, request.offset, request.bytes), (42, 7, b"abc".as_slice()));
        let flags = request.flags;
        assert_eq!((flags.create, flags.truncate, flags.finish, flags.discard), (true, false, true, false));
        assert_eq!(request.values, [crate::Value::None, crate::Value::Number(1_600_000_000)]);
        // SAFETY: a null pointer.
        assert!(unsafe { WriteRequest::from_abi(std::ptr::null()) }.is_none());
    }

    #[test]
    fn a_resolve_request_carries_its_base_and_text() {
        let base = FmAddress { size: size_of::<FmAddress>(), root: FmStr::new("remote"), chain: FmStrList::EMPTY };
        let raw = FmResolveRequest { size: size_of::<FmResolveRequest>(), job: 3, base, text: FmStr::new("../x") };
        // SAFETY: as above.
        let request = unsafe { ResolveRequest::from_abi(&raw) }.unwrap();
        assert_eq!((request.job, request.base, request.text), (3, Address::root("remote"), "../x"));
    }
}
