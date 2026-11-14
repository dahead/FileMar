//! Nodes in the Rust SDK (API 0.9, [`crate::abi::node`]): node types, fields, values, nodes, profiles, roots,
//! addresses and descriptions. Each type turns itself into its ABI struct.

use crate::abi::{self, FmAddress, FmDescription, FmField, FmNode, FmNodeType, FmProfile, FmRoot, FmStr, FmStrList};
use crate::abi::{FmNodeChanges, FmValue};
use crate::{Align, View};

fn flag(on: bool, flag: u32) -> u32 {
    if on { flag } else { 0 }
}

fn strs<S: AsRef<str>>(items: &[S]) -> Vec<FmStr> {
    items.iter().map(|s| FmStr::new(s.as_ref())).collect()
}

/// What a node is ([`crate::Host::register_node_type`]): the plugin registers the types it thinks of (`table`,
/// `commit`, `share`, `tool`).
#[derive(Clone, Copy, Debug, Default)]
pub struct NodeType<'a> {
    pub id: &'a str,
    /// Its name in filemar's language: the text of the Type column and of Properties.
    pub label: &'a str,
    /// Id of one of the plugin's icons; empty: a folder for a container, else by the extension of a node's label.
    pub icon: &'a str,
    /// Id of one of the plugin's icons, or of one of filemar's ([`crate::abi::ICON_LINK`]), drawn small over a
    /// corner of the icon of its nodes; empty: none.
    pub overlay: &'a str,
    /// Entering a node of this type shows its children ([`crate::Plugin::children`]).
    pub container: bool,
    /// Which of filemar's own items its nodes behave like.
    pub role: Role,
    /// filemar may read what a node of this type holds ([`crate::Plugin::stat`], [`crate::Plugin::read`]).
    pub can_read: bool,
    /// filemar may write it, and create a node of this type by writing ([`crate::Plugin::write`]).
    pub can_write: bool,
    /// Reads and writes may start at any offset; without it they run from the start to the end.
    pub can_seek: bool,
    /// A double click or Enter on a node of this type is the plugin's to carry out ([`crate::Plugin::activate`]).
    pub can_activate: bool,
    /// The user can rename a node of this type ([`crate::Plugin::rename`]).
    pub can_rename: bool,
    /// The user can delete a node of this type ([`crate::Plugin::delete`]).
    pub can_delete: bool,
    /// The user can copy a node of this type into a container of its root ([`crate::Plugin::transfer`]).
    pub can_copy: bool,
    /// The user can move a node of this type into a container of its root ([`crate::Plugin::transfer`]).
    pub can_move: bool,
    /// The search box searches a container of this type ([`crate::Plugin::search`]).
    pub can_search: bool,
    /// Nodes deleted from a container of this type can go to a trash the plugin keeps; without it every delete
    /// is final.
    pub has_trash: bool,
    /// Ids of the node types the user can create in a container of this type ([`crate::Plugin::create`]): "New"
    /// lists them by their labels, in this order.
    pub creates: &'a [&'a str],
}

impl NodeType<'_> {
    pub(crate) fn with_abi<R>(&self, f: impl FnOnce(&FmNodeType) -> R) -> R {
        let creates = strs(self.creates);
        let capabilities = [
            (self.can_read, abi::CAN_READ),
            (self.can_write, abi::CAN_WRITE),
            (self.can_seek, abi::CAN_SEEK),
            (self.can_activate, abi::CAN_ACTIVATE),
            (self.can_rename, abi::CAN_RENAME),
            (self.can_delete, abi::CAN_DELETE),
            (self.can_copy, abi::CAN_COPY),
            (self.can_move, abi::CAN_MOVE),
            (self.can_search, abi::CAN_SEARCH),
            (self.has_trash, abi::HAS_TRASH),
        ];
        f(&FmNodeType {
            size: size_of::<FmNodeType>(),
            id: FmStr::new(self.id),
            label: FmStr::new(self.label),
            icon: FmStr::new(self.icon),
            flags: flag(self.container, abi::NODE_TYPE_CONTAINER),
            role: self.role as u32,
            capabilities: capabilities.iter().map(|&(on, bit)| flag(on, bit)).sum(),
            overlay: FmStr::new(self.overlay),
            creates: FmStrList::new(&creates),
        })
    }
}

/// Which of filemar's own items the nodes of a type behave like ([`NodeType::role`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Role {
    /// A type of the plugin's own: what its nodes do is the plugin's matter (Enter activates them where the type
    /// allows it, else nothing).
    #[default]
    Own = abi::ROLE_OWN,
    /// Files to filemar: Enter, the context menu, Open with and drags into other programs treat them like a real
    /// file (fetched, opened with a program, changes written back) as far as `can_read` and `can_write` allow. Not a
    /// container.
    File = abi::ROLE_FILE,
    /// Folders to filemar: entered and copied out like real folders. Needs `container`.
    Folder = abi::ROLE_FOLDER,
}

/// The kind of a field's values: how filemar formats and compares them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum FieldKind {
    /// Text ([`Value::Text`]), compared in natural order.
    #[default]
    Text = abi::FIELD_TEXT,
    /// A whole number ([`Value::Number`]).
    Number = abi::FIELD_NUMBER,
    /// A size in bytes ([`Value::Number`]), shown like a file's size.
    Size = abi::FIELD_SIZE,
    /// Seconds since the Unix epoch ([`Value::Number`]), shown like a file's date.
    Time = abi::FIELD_TIME,
    /// The full path of a real file or folder the node stands for ([`Value::Text`]).
    Path = abi::FIELD_PATH,
    /// The number of bytes the node holds ([`Value::Number`]), shown like a file's size; copies compare, count and
    /// continue by it.
    Length = abi::FIELD_LENGTH,
    /// When what the node holds last changed ([`Value::Number`], seconds since the Unix epoch); copies carry it.
    Changed = abi::FIELD_CHANGED,
    /// When the node was made ([`Value::Number`], seconds since the Unix epoch); copies carry it.
    Created = abi::FIELD_CREATED,
}

/// One kind of value nodes carry ([`crate::Host::register_field`]), a column where a profile lists it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Field<'a> {
    pub id: &'a str,
    /// Header text, in filemar's language.
    pub title: &'a str,
    /// Longer text for the header's tooltip; may be empty.
    pub description: &'a str,
    pub kind: FieldKind,
    /// Default width of its column in points; 0: filemar's default for the kind.
    pub width: u32,
    pub align: Align,
    /// "Sort by" offers the field, and a click on its header sorts by it.
    pub sort: bool,
    /// "Group by" offers the field.
    pub group: bool,
    /// A quick filter chip lists the field's values.
    pub filter: bool,
}

impl Field<'_> {
    pub(crate) fn to_abi(self) -> FmField {
        FmField {
            size: size_of::<FmField>(),
            id: FmStr::new(self.id),
            title: FmStr::new(self.title),
            description: FmStr::new(self.description),
            kind: self.kind as u32,
            width: self.width,
            align: self.align as u32,
            flags: flag(self.sort, abi::FIELD_SORT)
                | flag(self.group, abi::FIELD_GROUP)
                | flag(self.filter, abi::FIELD_FILTER),
        }
    }
}

/// One value of a node for a field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Value {
    /// The node has none: an empty cell.
    #[default]
    None,
    /// For fields of the kinds [`FieldKind::Text`] and [`FieldKind::Path`].
    Text(String),
    /// For fields of the kinds [`FieldKind::Number`], [`FieldKind::Size`], [`FieldKind::Time`],
    /// [`FieldKind::Length`], [`FieldKind::Changed`] and [`FieldKind::Created`].
    Number(i64),
}

impl From<&str> for Value {
    fn from(text: &str) -> Value {
        Value::Text(text.to_owned())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Value {
        Value::Text(text)
    }
}

impl From<i64> for Value {
    fn from(number: i64) -> Value {
        Value::Number(number)
    }
}

impl Value {
    /// The value `raw` holds; `None` for a kind this API version does not know or a text that is no UTF-8.
    ///
    /// # Safety
    /// The text of `raw` must be readable for the call.
    pub(crate) unsafe fn from_abi(raw: &FmValue) -> Option<Value> {
        Some(match raw.kind {
            abi::VALUE_NONE => Value::None,
            // SAFETY: forwarded.
            abi::VALUE_TEXT => Value::Text(unsafe { raw.text.as_str() }.ok()?.to_owned()),
            abi::VALUE_NUMBER => Value::Number(raw.number),
            _ => return None,
        })
    }

    pub(crate) fn to_abi(&self) -> FmValue {
        let (kind, number, text) = match self {
            Value::None => (abi::VALUE_NONE, 0, FmStr::EMPTY),
            Value::Text(text) => (abi::VALUE_TEXT, 0, FmStr::new(text)),
            Value::Number(number) => (abi::VALUE_NUMBER, *number, FmStr::EMPTY),
        };
        FmValue { size: size_of::<FmValue>(), kind, number, text }
    }
}

/// One node: an id, a label, a type and values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Node {
    /// Unique among the children of its container together with `chain`, and stable across restarts; any string.
    pub id: String,
    /// The shown name; empty: the id.
    pub label: String,
    /// Id of one of the plugin's node types.
    pub node_type: String,
    /// Shown only with "Hidden items".
    pub hidden: bool,
    /// The node has children the navigation pane's tree can show.
    pub has_children: bool,
    /// Its values for the fields the profile of its container lists, in that order.
    pub values: Vec<Value>,
    /// The ids between the asked container and the node when it lies deeper (a search match); empty: a child of
    /// the container.
    pub chain: Vec<String>,
}

impl Node {
    /// A node of the type `node_type` with the id `id`.
    pub fn new(node_type: &str, id: impl Into<String>) -> Node {
        Node { id: id.into(), node_type: node_type.to_owned(), ..Node::default() }
    }

    /// The node with these values.
    pub fn with(mut self, values: impl IntoIterator<Item = Value>) -> Node {
        self.values = values.into_iter().collect();
        self
    }

    /// A node the host hands over; `None` when it is malformed.
    ///
    /// # Safety
    /// Everything the node points to must be valid for the call.
    pub(crate) unsafe fn from_abi(n: &FmNode) -> Option<Node> {
        // SAFETY: forwarded.
        unsafe {
            let text = |s: FmStr| s.as_str().ok().map(str::to_owned);
            let values = abi::elements(n.values, n.value_count)?.map(|v| match v.kind {
                abi::VALUE_TEXT => text(v.text).map(Value::Text),
                abi::VALUE_NUMBER => Some(Value::Number(v.number)),
                _ => Some(Value::None),
            });
            Some(Node {
                id: text(n.id)?,
                label: text(n.label)?,
                node_type: text(n.node_type)?,
                hidden: n.flags & abi::NODE_HIDDEN != 0,
                has_children: n.flags & abi::NODE_HAS_CHILDREN != 0,
                values: values.collect::<Option<_>>()?,
                chain: n.chain.as_slice().iter().map(|&c| text(c)).collect::<Option<_>>()?,
            })
        }
    }
}

/// Nodes as the ABI's structs; holds what they point to besides the nodes' own texts, which it borrows.
pub(crate) struct AbiNodes<'a> {
    _values: Vec<Vec<FmValue>>,
    _chains: Vec<Vec<FmStr>>,
    nodes: Vec<FmNode>,
    _texts: std::marker::PhantomData<&'a [Node]>,
}

impl<'a> AbiNodes<'a> {
    pub fn new(nodes: &'a [Node]) -> AbiNodes<'a> {
        let values: Vec<Vec<FmValue>> = nodes.iter().map(|n| n.values.iter().map(Value::to_abi).collect()).collect();
        let chains: Vec<Vec<FmStr>> = nodes.iter().map(|n| strs(&n.chain)).collect();
        let raw = nodes
            .iter()
            .zip(values.iter().zip(&chains))
            .map(|(n, (values, chain))| FmNode {
                size: size_of::<FmNode>(),
                id: FmStr::new(&n.id),
                label: FmStr::new(&n.label),
                node_type: FmStr::new(&n.node_type),
                flags: flag(n.hidden, abi::NODE_HIDDEN) | flag(n.has_children, abi::NODE_HAS_CHILDREN),
                // The vectors move into `AbiNodes` unchanged, so their buffers stay where they are.
                values: values.as_ptr(),
                value_count: values.len(),
                chain: FmStrList::new(chain),
            })
            .collect();
        AbiNodes { _values: values, _chains: chains, nodes: raw, _texts: std::marker::PhantomData }
    }

    pub fn as_ptr(&self) -> *const FmNode {
        self.nodes.as_ptr()
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }
}

/// How the children of a container are shown ([`crate::Host::register_profile`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct Profile<'a> {
    pub id: &'a str,
    /// Ids of the plugin's fields: the columns after the label, in this order. A node's values follow it.
    pub fields: &'a [&'a str],
    /// What a list sorts by on the first show: one of `fields` or [`crate::abi::SORT_BY_LABEL`]; empty: the
    /// list's sort stays.
    pub sort: &'a str,
    pub descending: bool,
    /// One of `fields` to group by on that first show; empty: the list's grouping stays.
    pub group_by: &'a str,
    /// The view on that first show; `None`: the list's.
    pub view: Option<View>,
    /// A column "Type" shows the label of each node's type.
    pub type_column: bool,
    /// A column "Location" shows where a node with a chain lies.
    pub location_column: bool,
}

impl Profile<'_> {
    /// Calls `f` with the profile as the ABI's struct.
    pub(crate) fn with_abi<R>(&self, f: impl FnOnce(&FmProfile) -> R) -> R {
        let fields = strs(self.fields);
        f(&FmProfile {
            size: size_of::<FmProfile>(),
            id: FmStr::new(self.id),
            fields: FmStrList::new(&fields),
            sort: FmStr::new(self.sort),
            sort_order: if self.descending { abi::SORT_DESCENDING } else { abi::SORT_ASCENDING },
            group_by: FmStr::new(self.group_by),
            view: self.view.map_or(abi::VIEW_DEFAULT, |v| v as u32),
            flags: flag(self.type_column, abi::PROFILE_TYPE) | flag(self.location_column, abi::PROFILE_LOCATION),
        })
    }
}

/// Where a hierarchy of nodes starts ([`crate::Host::register_root`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct Root<'a> {
    pub id: &'a str,
    /// Its name (address bar, tab, window title).
    pub title: &'a str,
    /// Id of one of the plugin's icons; empty: the icon of its node type.
    pub icon: &'a str,
    /// The start of its addresses in the address bar (`sftp`), owned by the first plugin to register it.
    pub scheme: &'a str,
    /// What joins the ids of an address in the address bar (`/`, `.`).
    pub separator: &'a str,
    /// Id of a node type that is a container: what the root itself is.
    pub node_type: &'a str,
    /// Id of the profile of its children and of every container that names none.
    pub profile: &'a str,
    /// filemar keeps visited children and shows them again without asking; the plugin keeps them up to date
    /// ([`crate::Host::nodes_changed`]).
    pub cache: bool,
}

impl Root<'_> {
    pub(crate) fn to_abi(self) -> FmRoot {
        FmRoot {
            size: size_of::<FmRoot>(),
            id: FmStr::new(self.id),
            title: FmStr::new(self.title),
            icon: FmStr::new(self.icon),
            scheme: FmStr::new(self.scheme),
            separator: FmStr::new(self.separator),
            node_type: FmStr::new(self.node_type),
            profile: FmStr::new(self.profile),
            flags: flag(self.cache, abi::ROOT_CACHE),
        }
    }
}

/// What names a node: its root and the ids from the root's children down to it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Address {
    /// Id of the root.
    pub root: String,
    /// The ids down to the node, its own last; empty: the root itself.
    pub chain: Vec<String>,
}

impl Address {
    /// The root `root` itself.
    pub fn root(root: &str) -> Address {
        Address { root: root.to_owned(), chain: Vec::new() }
    }

    /// The child `id` of this node.
    pub fn child(&self, id: &str) -> Address {
        let mut chain = self.chain.clone();
        chain.push(id.to_owned());
        Address { root: self.root.clone(), chain }
    }

    /// The container this node lies in; `None` for a root.
    pub fn parent(&self) -> Option<Address> {
        let (_, above) = self.chain.split_last()?;
        Some(Address { root: self.root.clone(), chain: above.to_vec() })
    }

    /// The node's own id; `None` for a root.
    pub fn id(&self) -> Option<&str> {
        self.chain.last().map(String::as_str)
    }

    /// Calls `f` with the address as the ABI's struct.
    pub(crate) fn with_abi<R>(&self, f: impl FnOnce(&FmAddress) -> R) -> R {
        let chain = strs(&self.chain);
        f(&FmAddress { size: size_of::<FmAddress>(), root: FmStr::new(&self.root), chain: FmStrList::new(&chain) })
    }

    /// # Safety
    /// Everything `raw` points to must be readable for the call.
    pub(crate) unsafe fn from_abi(raw: &FmAddress) -> Option<Address> {
        // SAFETY: guaranteed by the caller.
        unsafe {
            let chain = raw.chain.as_slice().iter().map(|s| s.as_str().map(str::to_owned));
            Some(Address { root: raw.root.as_str().ok()?.to_owned(), chain: chain.collect::<Result<_, _>>().ok()? })
        }
    }
}

/// What a container says about itself while a list shows its children ([`crate::Plugin::describe`],
/// [`crate::Host::description_changed`]). For any other node only `address` counts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Description {
    /// Its name (tab, window title, breadcrumb); empty: its id, for the root the root's title.
    pub title: String,
    /// The address bar's text; empty: the scheme, `://` and the chain joined by the root's separator.
    pub address: String,
    /// The status bar text; may be empty.
    pub status: String,
    /// Id of one of the plugin's profiles for its children; empty: the root's.
    pub profile: String,
    /// Paths ([`crate::Host::node_path`]) of children to select; empty: the selection stays.
    pub selected: Vec<String>,
}

impl Description {
    /// Calls `f` with the description as the ABI's struct.
    pub(crate) fn with_abi<R>(&self, f: impl FnOnce(&FmDescription) -> R) -> R {
        let selected = strs(&self.selected);
        f(&FmDescription {
            size: size_of::<FmDescription>(),
            title: FmStr::new(&self.title),
            address: FmStr::new(&self.address),
            status: FmStr::new(&self.status),
            profile: FmStr::new(&self.profile),
            selected: FmStrList::new(&selected),
        })
    }
}

/// What changed among the children of a container ([`crate::Host::nodes_changed`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct NodeChanges<'a> {
    /// New nodes.
    pub added: &'a [Node],
    /// Nodes that are there already (matched by chain and id), as they are now.
    pub changed: &'a [Node],
    /// Paths ([`crate::Host::node_path`]) of the nodes that are gone.
    pub removed: &'a [&'a str],
}

impl NodeChanges<'_> {
    /// Calls `f` with the changes as the ABI's struct.
    pub(crate) fn with_abi<R>(&self, f: impl FnOnce(&FmNodeChanges) -> R) -> R {
        let (added, changed, removed) = (AbiNodes::new(self.added), AbiNodes::new(self.changed), strs(self.removed));
        f(&FmNodeChanges {
            size: size_of::<FmNodeChanges>(),
            added: added.as_ptr(),
            added_count: added.len(),
            changed: changed.as_ptr(),
            changed_count: changed.len(),
            removed: FmStrList::new(&removed),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// # Safety
    /// `s` must be valid for the call.
    unsafe fn text(s: FmStr) -> String {
        // SAFETY: forwarded.
        unsafe { s.as_str() }.unwrap().to_owned()
    }

    #[test]
    fn nodes_reach_the_abi_with_their_type_values_and_chain() {
        let node = Node {
            label: "One".into(),
            has_children: true,
            values: vec![Value::Number(5), Value::None, "x".into()],
            chain: vec!["deep".into(), "er".into()],
            ..Node::new("table", "id/1")
        };
        let nodes = [node, Node::new("row", "two")];
        let raw = AbiNodes::new(&nodes);
        // SAFETY: `raw` and what it points to live for the test.
        unsafe {
            let list: Vec<FmNode> = abi::elements(raw.as_ptr(), raw.len()).unwrap().collect();
            let first = list[0];
            assert_eq!(
                (text(first.id), text(first.label), text(first.node_type)),
                ("id/1".into(), "One".into(), "table".into())
            );
            assert_eq!(first.flags, abi::NODE_HAS_CHILDREN);
            let values: Vec<FmValue> = abi::elements(first.values, first.value_count).unwrap().collect();
            assert_eq!((values[0].kind, values[0].number), (abi::VALUE_NUMBER, 5));
            assert_eq!(
                (values[1].kind, values[2].kind, text(values[2].text)),
                (abi::VALUE_NONE, abi::VALUE_TEXT, "x".into())
            );
            let chain: Vec<String> = first.chain.as_slice().iter().map(|&s| text(s)).collect();
            assert_eq!(chain, ["deep", "er"]);
            assert_eq!((list[1].flags, list[1].value_count, list[1].chain.len), (0, 0, 0));
        }
    }

    #[test]
    fn an_address_names_its_parent_and_children_and_survives_the_abi() {
        let table = Address::root("db").child("main").child("users");
        assert_eq!((table.id(), table.parent().unwrap().id()), (Some("users"), Some("main")));
        assert_eq!(Address::root("db").parent(), None);
        // SAFETY: the struct and its strings live for the closure.
        let back = table.with_abi(|raw| unsafe { Address::from_abi(raw) });
        assert_eq!(back, Some(table));
    }

    #[test]
    fn a_type_a_field_and_a_profile_carry_their_flags() {
        let node_type = NodeType { id: "t", container: true, can_read: true, can_seek: true, ..NodeType::default() };
        let seen = node_type.with_abi(|raw| (raw.flags, raw.capabilities, raw.creates.len));
        assert_eq!(seen, (abi::NODE_TYPE_CONTAINER, abi::CAN_READ | abi::CAN_SEEK, 0));
        let editable = NodeType { can_rename: true, has_trash: true, creates: &["t", "u"], ..node_type };
        let seen = editable.with_abi(|raw| (raw.capabilities, raw.creates.len));
        assert_eq!(seen, (abi::CAN_READ | abi::CAN_SEEK | abi::CAN_RENAME | abi::HAS_TRASH, 2));
        let field = Field { id: "rows", kind: FieldKind::Number, sort: true, filter: true, ..Field::default() };
        let raw = field.to_abi();
        assert_eq!((raw.kind, raw.flags), (abi::FIELD_NUMBER, abi::FIELD_SORT | abi::FIELD_FILTER));
        let profile =
            Profile { id: "p", fields: &["rows"], descending: true, location_column: true, ..Profile::default() };
        let seen = profile.with_abi(|raw| (raw.fields.len, raw.sort_order, raw.view, raw.flags));
        assert_eq!(seen, (1, abi::SORT_DESCENDING, abi::VIEW_DEFAULT, abi::PROFILE_LOCATION));
    }
}
