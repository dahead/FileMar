//! Operations on nodes in the Rust SDK (API 0.9, [`crate::abi::node_ops`]): one type per operation filemar asks a
//! plugin to carry out, each answered from its method of [`crate::Plugin`] or later with the host's answer
//! function it names.

use crate::Address;
use crate::abi::{self, FmActivateRequest, FmAddress, FmCreateRequest, FmDeleteRequest, FmRenameRequest};
use crate::abi::{FmSearchRequest, FmTransferRequest};

/// Where the user wants the result of an activation ([`ActivateRequest::target`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActivateTarget {
    /// Where the user is: a double click, Enter, "Open".
    #[default]
    Default,
    /// "Open in new tab".
    NewTab,
    /// "Open in new window".
    NewWindow,
}

/// The user activated `nodes` ([`crate::Plugin::activate`]); answered with [`crate::Host::answer_done`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivateRequest {
    pub job: u64,
    /// All of one root.
    pub nodes: Vec<Address>,
    pub target: ActivateTarget,
}

/// The nodes below the container `node` that match `query` ([`crate::Plugin::search`]); answered with
/// [`crate::Host::answer_nodes`] in any number of batches. A match that is no child of the container carries
/// its chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchRequest<'a> {
    pub job: u64,
    pub node: Address,
    /// What the user typed into the search box; never empty.
    pub query: &'a str,
}

/// Names `node` as the user typed ([`crate::Plugin::rename`]); answered with [`crate::Host::answer_address`]: the
/// node as it is named now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameRequest<'a> {
    pub job: u64,
    pub node: Address,
    /// Not empty, and not the node's label.
    pub name: &'a str,
}

/// Removes `nodes` with everything below them ([`crate::Plugin::delete`]); answered with
/// [`crate::Host::answer_done`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteRequest {
    pub job: u64,
    /// All of one root.
    pub nodes: Vec<Address>,
    /// The nodes go to the plugin's trash (only where their container's type has one); false: they are gone for
    /// good, and the user confirmed that.
    pub trash: bool,
}

/// Makes a node of the type `node_type` named `name` in `container` ([`crate::Plugin::create`]); answered with
/// [`crate::Host::answer_address`]: the new node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateRequest<'a> {
    pub job: u64,
    pub container: Address,
    /// One of the node types the container's type lists as creatable.
    pub node_type: &'a str,
    /// What the user typed; not empty.
    pub name: &'a str,
}

/// Copies or moves `sources` with everything below them into the container `target` of their root
/// ([`crate::Plugin::transfer`]); answered with [`crate::Host::answer_done`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferRequest {
    pub job: u64,
    pub sources: Vec<Address>,
    pub target: Address,
    /// The sources leave their containers; false: they stay.
    pub moving: bool,
}

/// # Safety
/// `ptr` must be null or point to `count` addresses readable for the call, everything they point to as well.
unsafe fn addresses(ptr: *const FmAddress, count: usize) -> Option<Vec<Address>> {
    // SAFETY: forwarded.
    unsafe { abi::elements(ptr, count)?.map(|raw| Address::from_abi(&raw)).collect() }
}

impl ActivateRequest {
    /// # Safety
    /// `raw` must be null or point to a valid request, readable for the call.
    pub(crate) unsafe fn from_abi(raw: *const FmActivateRequest) -> Option<ActivateRequest> {
        // SAFETY: forwarded.
        unsafe {
            let r = abi::read_struct(raw)?;
            let target = match r.target {
                abi::ACTIVATE_NEW_TAB => ActivateTarget::NewTab,
                abi::ACTIVATE_NEW_WINDOW => ActivateTarget::NewWindow,
                _ => ActivateTarget::Default,
            };
            Some(ActivateRequest { job: r.job, nodes: addresses(r.nodes, r.node_count)?, target })
        }
    }
}

impl<'a> SearchRequest<'a> {
    /// # Safety
    /// `raw` must be null or point to a valid request whose text lives for `'a`.
    pub(crate) unsafe fn from_abi(raw: *const FmSearchRequest) -> Option<SearchRequest<'a>> {
        // SAFETY: forwarded.
        unsafe {
            let r = abi::read_struct(raw)?;
            Some(SearchRequest { job: r.job, node: Address::from_abi(&r.node)?, query: r.query.as_str().ok()? })
        }
    }
}

impl<'a> RenameRequest<'a> {
    /// # Safety
    /// `raw` must be null or point to a valid request whose text lives for `'a`.
    pub(crate) unsafe fn from_abi(raw: *const FmRenameRequest) -> Option<RenameRequest<'a>> {
        // SAFETY: forwarded.
        unsafe {
            let r = abi::read_struct(raw)?;
            Some(RenameRequest { job: r.job, node: Address::from_abi(&r.node)?, name: r.name.as_str().ok()? })
        }
    }
}

impl DeleteRequest {
    /// # Safety
    /// `raw` must be null or point to a valid request, readable for the call.
    pub(crate) unsafe fn from_abi(raw: *const FmDeleteRequest) -> Option<DeleteRequest> {
        // SAFETY: forwarded.
        unsafe {
            let r = abi::read_struct(raw)?;
            Some(DeleteRequest { job: r.job, nodes: addresses(r.nodes, r.node_count)?, trash: r.trash != 0 })
        }
    }
}

impl<'a> CreateRequest<'a> {
    /// # Safety
    /// `raw` must be null or point to a valid request whose texts live for `'a`.
    pub(crate) unsafe fn from_abi(raw: *const FmCreateRequest) -> Option<CreateRequest<'a>> {
        // SAFETY: forwarded.
        unsafe {
            let r = abi::read_struct(raw)?;
            Some(CreateRequest {
                job: r.job,
                container: Address::from_abi(&r.container)?,
                node_type: r.node_type.as_str().ok()?,
                name: r.name.as_str().ok()?,
            })
        }
    }
}

impl TransferRequest {
    /// # Safety
    /// `raw` must be null or point to a valid request, readable for the call.
    pub(crate) unsafe fn from_abi(raw: *const FmTransferRequest) -> Option<TransferRequest> {
        // SAFETY: forwarded.
        unsafe {
            let r = abi::read_struct(raw)?;
            Some(TransferRequest {
                job: r.job,
                sources: addresses(r.sources, r.source_count)?,
                target: Address::from_abi(&r.target)?,
                moving: r.mode == abi::TRANSFER_MOVE,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::{FmStr, FmStrList};

    fn address(chain: &[FmStr]) -> FmAddress {
        FmAddress { size: size_of::<FmAddress>(), root: FmStr::new("db"), chain: FmStrList::new(chain) }
    }

    #[test]
    fn a_transfer_request_carries_its_sources_target_and_mode() {
        let (a, b, to) = ([FmStr::new("a")], [FmStr::new("x"), FmStr::new("b")], [FmStr::new("to")]);
        let sources = [address(&a), address(&b)];
        let raw = FmTransferRequest {
            size: size_of::<FmTransferRequest>(),
            job: 9,
            sources: sources.as_ptr(),
            source_count: sources.len(),
            target: address(&to),
            mode: abi::TRANSFER_MOVE,
        };
        // SAFETY: `raw` and what it points to live for the test.
        let request = unsafe { TransferRequest::from_abi(&raw) }.unwrap();
        assert_eq!((request.job, request.moving, request.sources.len()), (9, true, 2));
        assert_eq!(
            (request.sources[1].chain.as_slice(), request.target.chain.as_slice()),
            (&["x".to_owned(), "b".to_owned()][..], &["to".to_owned()][..])
        );
        // SAFETY: a null pointer.
        assert!(unsafe { TransferRequest::from_abi(std::ptr::null()) }.is_none());
    }

    #[test]
    fn an_activation_reads_its_target_and_an_unknown_one_is_the_default() {
        let chain = [FmStr::new("tool")];
        let nodes = [address(&chain)];
        let request = |target| FmActivateRequest {
            size: size_of::<FmActivateRequest>(),
            job: 1,
            nodes: nodes.as_ptr(),
            node_count: 1,
            target,
        };
        // SAFETY: the requests and what they point to live for the test.
        let targets = [abi::ACTIVATE_NEW_TAB, abi::ACTIVATE_NEW_WINDOW, 77]
            .map(|target| unsafe { ActivateRequest::from_abi(&request(target)) }.unwrap().target);
        assert_eq!(targets, [ActivateTarget::NewTab, ActivateTarget::NewWindow, ActivateTarget::Default]);
    }

    #[test]
    fn create_rename_delete_and_search_carry_what_the_user_typed() {
        let chain = [FmStr::new("users")];
        let node = address(&chain);
        let (size, name) = (size_of::<FmCreateRequest>(), FmStr::new("New table"));
        let create = FmCreateRequest { size, job: 2, container: node, node_type: FmStr::new("table"), name };
        let rename = FmRenameRequest { size: size_of::<FmRenameRequest>(), job: 3, node, name };
        let delete =
            FmDeleteRequest { size: size_of::<FmDeleteRequest>(), job: 4, nodes: &node, node_count: 1, trash: 1 };
        let search = FmSearchRequest { size: size_of::<FmSearchRequest>(), job: 5, node, query: FmStr::new("a%") };
        // SAFETY: the requests and what they point to live for the test.
        unsafe {
            let create = CreateRequest::from_abi(&create).unwrap();
            assert_eq!((create.node_type, create.name, create.container.chain.len()), ("table", "New table", 1));
            assert_eq!(RenameRequest::from_abi(&rename).unwrap().name, "New table");
            let delete = DeleteRequest::from_abi(&delete).unwrap();
            assert_eq!((delete.nodes.len(), delete.trash), (1, true));
            assert_eq!(SearchRequest::from_abi(&search).unwrap().query, "a%");
        }
    }
}
