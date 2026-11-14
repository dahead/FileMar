//! Nodes (API 0.9): what a plugin shows in filemar's lists besides real files – anything it thinks of. The plugin
//! defines what its nodes are; filemar shows them, and nothing here presumes files.
//!
//! - A **node type** ([`FmNodeType`]) says what a node is (`table`, `commit`, `share`, `tool`): its name, its icon,
//!   whether it is a container – a node whose children a list shows when the user enters it – and what filemar may
//!   ask of its nodes ([`super::request`]).
//! - A **field** ([`FmField`]) is one kind of value nodes carry (`rows`, `author`, `size`): its title, the kind of
//!   its values ([`FIELD_TEXT`], [`FIELD_NUMBER`], …) by which filemar formats and compares them, and how its
//!   column looks.
//! - A **node** ([`FmNode`]) has an id, a label, a node type and values for fields. Nothing else.
//! - A **profile** ([`FmProfile`]) says how the children of a container are shown: which fields as columns, and
//!   the sort, grouping and view of the first show.
//! - A **root** ([`FmRoot`]) is where a hierarchy of nodes starts: its scheme for the address bar and the node
//!   type and profile of its top.
//!
//! A node is named by its **address** ([`FmAddress`]): its root and its chain – the ids of the containers entered
//! on the way and its own id last, each any string. filemar keeps an address as a path string of its own (history,
//! tabs, session, selections, invocations, events): [`super::FmHostApi::node_path`] makes it,
//! [`super::FmHostApi::node_address`] reads it; never parse it. Every call that takes a path takes it.

use super::{FmStr, FmStrList};
use std::ffi::c_void;

/// [`FmNodeType::flags`]: a container – entering a node of this type shows its children
/// ([`super::FmPluginApi::children`]).
pub const NODE_TYPE_CONTAINER: u32 = 1 << 0;
/// All node type flags this API version knows.
pub const NODE_TYPE_ALL: u32 = NODE_TYPE_CONTAINER;

/// [`FmNodeType::role`]: a type of the plugin's own – what its nodes do is the plugin's matter (Enter activates
/// them where the type has [`super::CAN_ACTIVATE`], else nothing).
pub const ROLE_OWN: u32 = 0;
/// Its nodes are files to filemar: Enter, the context menu, Open with and drags into other programs treat them
/// like a real file (what they hold is fetched and opened with a program, changes are written back). Not a
/// container.
pub const ROLE_FILE: u32 = 1;
/// Its nodes are folders to filemar: entered like a real folder, copied out as folders. A container.
pub const ROLE_FOLDER: u32 = 2;

/// What a node is ([`super::FmHostApi::register_node_type`]). Registering an id again replaces the type.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmNodeType {
    pub size: usize,
    pub id: FmStr,
    /// Its name in filemar's language (`"Table"`): the text of the Type column and of Properties.
    pub label: FmStr,
    /// Id of a registered icon ([`super::FmIcon`]) for its nodes; empty: a folder for a container, else the icon
    /// filemar has for the extension of the node's label.
    pub icon: FmStr,
    /// `NODE_TYPE_*` flags.
    pub flags: u32,
    /// Which of filemar's own items its nodes behave like: `ROLE_*`.
    pub role: u32,
    /// What filemar may ask of a node of this type: `CAN_*` flags ([`super::request`], [`super::node_ops`]); 0:
    /// nothing – what the node holds stays with the plugin, and filemar offers no command that changes it.
    pub capabilities: u32,
    /// Id of a registered icon, or of one of filemar's ([`super::ICON_LINK`]), drawn small over a corner of the
    /// icon of its nodes; empty: none.
    pub overlay: FmStr,
    /// Ids of registered node types whose nodes the user can create in a container of this type
    /// ([`super::FmCreateRequest`]): "New" lists them by their labels, in this order. At most
    /// [`NODE_TYPE_CREATES_MAX`]; empty: nothing can be created there.
    pub creates: FmStrList,
}

/// Most node types a container's type lists as creatable ([`FmNodeType::creates`]).
pub const NODE_TYPE_CREATES_MAX: usize = 32;

/// [`FmField::kind`]: text, compared in natural order.
pub const FIELD_TEXT: u32 = 0;
/// A whole number, shown with filemar's digit grouping.
pub const FIELD_NUMBER: u32 = 1;
/// A size in bytes, shown like a file's size (`"1.5 MB"`).
pub const FIELD_SIZE: u32 = 2;
/// A point in time, seconds since the Unix epoch, shown like a file's date.
pub const FIELD_TIME: u32 = 3;
/// The full path of a real file or folder the node stands for: opening, copying and Properties act on it. The
/// column shows the path.
pub const FIELD_PATH: u32 = 4;
/// The number of bytes the node holds ([`super::CAN_READ`]), shown like a file's size. filemar compares it in a
/// conflict, counts the progress of a copy by it and continues a copy that ended early from it.
pub const FIELD_LENGTH: u32 = 5;
/// When what the node holds last changed, seconds since the Unix epoch, shown like a file's date. A copy carries it
/// over: from a real file's time of last change, and to the local copy of a node.
pub const FIELD_CHANGED: u32 = 6;
/// When the node was made, seconds since the Unix epoch, shown like a file's date; carried over like
/// [`FIELD_CHANGED`].
pub const FIELD_CREATED: u32 = 7;

/// [`FmField::flags`]: `Sort by <title>` in the sort menus, and a click on the column's header sorts by it.
pub const FIELD_SORT: u32 = 1 << 0;
/// `Group by <title>` in View → Group by: a group per distinct value.
pub const FIELD_GROUP: u32 = 1 << 1;
/// A quick filter chip named by the field's title, listing the values the shown nodes have.
pub const FIELD_FILTER: u32 = 1 << 2;
/// All field flags this API version knows.
pub const FIELD_ALL: u32 = FIELD_SORT | FIELD_GROUP | FIELD_FILTER;

/// One kind of value nodes carry ([`super::FmHostApi::register_field`]), shown as a column where a profile lists
/// it. Registering an id again replaces the field.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmField {
    pub size: usize,
    pub id: FmStr,
    /// Header text, in filemar's language.
    pub title: FmStr,
    /// Longer text for the header's tooltip; may be empty.
    pub description: FmStr,
    /// `FIELD_TEXT` … `FIELD_CREATED`.
    pub kind: u32,
    /// Default width of its column in points; 0: filemar's default for the kind.
    pub width: u32,
    /// `ALIGN_*` of its column.
    pub align: u32,
    /// `FIELD_*` flags.
    pub flags: u32,
}

/// [`FmValue::kind`]: the node has no value for the field (an empty cell, sorted last).
pub const VALUE_NONE: u32 = 0;
/// `text` holds the value (fields of the kinds [`FIELD_TEXT`] and [`FIELD_PATH`]).
pub const VALUE_TEXT: u32 = 1;
/// `number` holds the value (fields of the kinds [`FIELD_NUMBER`], [`FIELD_SIZE`], [`FIELD_TIME`],
/// [`FIELD_LENGTH`], [`FIELD_CHANGED`] and [`FIELD_CREATED`]).
pub const VALUE_NUMBER: u32 = 2;

/// One value of a node. An array element: walked by its `size`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmValue {
    pub size: usize,
    /// `VALUE_NONE`, `VALUE_TEXT` or `VALUE_NUMBER`: which of the two below holds the value.
    pub kind: u32,
    pub number: i64,
    pub text: FmStr,
}

/// [`FmNode::flags`]: shown only with "Hidden items".
pub const NODE_HIDDEN: u32 = 1 << 0;
/// The node has children the navigation pane's tree can show: it can be expanded there, and filemar asks for them
/// ([`super::FmChildrenRequest`] with [`super::PLACE_NAVIGATION`]) – a container or not.
pub const NODE_HAS_CHILDREN: u32 = 1 << 1;
/// All node flags this API version knows.
pub const NODE_ALL: u32 = NODE_HIDDEN | NODE_HAS_CHILDREN;

/// Most nodes among the children of one node (all batches of an answer together).
pub const NODES_MAX: usize = 1_000_000;
/// Most ids in a chain.
pub const CHAIN_MAX: usize = 4096;
/// Most fields of a profile, and most values of a node.
pub const PROFILE_FIELDS_MAX: usize = 64;

/// One node. An array element: walked by its `size`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmNode {
    pub size: usize,
    /// Unique among the children of its container together with `chain`: the last id of its address. Keep it
    /// stable across restarts (history and sessions store addresses). Any string, also empty, `.` or `/`.
    pub id: FmStr,
    /// The name shown; sorting, filtering and type-ahead use it. Empty: the id.
    pub label: FmStr,
    /// Id of a registered node type ([`FmNodeType`]).
    pub node_type: FmStr,
    /// `NODE_*` flags.
    pub flags: u32,
    /// Its values for the fields that the profile of its container lists, in that order; missing ones are
    /// [`VALUE_NONE`]. `value_count` elements.
    pub values: *const FmValue,
    pub value_count: usize,
    /// The ids between the asked container and the node, for a node that lies deeper (a search match, a flattened
    /// list); empty: it is a child of the container. Its address is the container's, this chain and its id.
    pub chain: FmStrList,
}

/// [`FmProfile::flags`]: a column "Type" after the label shows the label of each node's type.
pub const PROFILE_TYPE: u32 = 1 << 0;
/// A column "Location" after the label shows where a node lies that has a chain: the chain joined by the root's
/// separator.
pub const PROFILE_LOCATION: u32 = 1 << 1;
/// The status bar shows filemar's count of the nodes and of the selected ones ([`super::level`]); without it only
/// the container's status text and the profile's status bar items.
pub const PROFILE_COUNTS: u32 = 1 << 2;
/// All profile flags this API version knows.
pub const PROFILE_ALL: u32 = PROFILE_TYPE | PROFILE_LOCATION | PROFILE_COUNTS;

/// [`FmProfile::sort`]: sort by the nodes' labels.
pub const SORT_BY_LABEL: &str = "label";

/// How the children of a container are shown and what filemar offers around them ([`super::level`],
/// [`super::FmHostApi::register_profile`]). A container names its profile in its description
/// ([`FmDescription::profile`]); without one its root's applies. Registering an id again replaces the profile:
/// lists showing it follow. Later versions add fields.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmProfile {
    pub size: usize,
    pub id: FmStr,
    /// Ids of registered fields: the columns after the label, in this order; the values of a node follow it too.
    /// At most [`PROFILE_FIELDS_MAX`].
    pub fields: FmStrList,
    /// What a list sorts by when it shows children with this profile for the first time: one of `fields` or
    /// [`SORT_BY_LABEL`]; empty: the list's sort stays.
    pub sort: FmStr,
    /// `SORT_*` for `sort`.
    pub sort_order: u32,
    /// The grouping on that first show: one of `fields` with [`FIELD_GROUP`]; empty: the list's grouping stays.
    pub group_by: FmStr,
    /// The view on that first show: `VIEW_*`; `VIEW_DEFAULT`: the list's view stays.
    pub view: u32,
    /// `PROFILE_*` flags.
    pub flags: u32,
    /// Ids of filemar's commands offered in the level ([`super::FmCommandInfo::id`]: `"Copy"`, `"View(Details)"`);
    /// the other commands about the level and its nodes are hidden there. At most
    /// [`super::PROFILE_ITEMS_MAX`].
    pub commands: FmStrList,
    /// filemar's commands that run commands of the plugin in the level ([`super::FmTakeover`]); `takeover_count`
    /// elements, at most [`super::TAKEOVERS_MAX`].
    pub takeovers: *const super::FmTakeover,
    pub takeover_count: usize,
    /// Ids of the plugin's buttons ([`super::FmButton`] without a toolbar) shown in the command bar while the level
    /// is shown, in this order; a button a profile names is shown in no other place.
    pub buttons: FmStrList,
    /// Ids of the plugin's menu bar entries ([`super::FmMenuBarItem`]) shown in the level, and only there.
    pub menu_bar_items: FmStrList,
    /// Ids of the plugin's entries of the background's context menu
    /// ([`super::FmHostApi::register_background_menu_item`]) shown in the level, and only there.
    pub background_items: FmStrList,
    /// Ids of the plugin's status bar items ([`super::FmStatusItem`]) shown in the level, and only there.
    pub status_items: FmStrList,
    /// Ids of the plugin's surfaces ([`super::FmSurface`] with [`super::SURFACE_ROOTS`]) shown in the level: its
    /// views, pages of the preview pane and panes of the navigation pane ([`super::surface`]).
    pub surfaces: FmStrList,
}

/// [`FmRoot::flags`]: filemar keeps the children a list visited and shows them again without asking the plugin
/// (Refresh asks). The plugin keeps them up to date with [`super::FmHostApi::nodes_changed`];
/// [`super::EVENT_NODE_RELEASED`] says when filemar no longer holds a container's children.
pub const ROOT_CACHE: u32 = 1 << 0;
/// All root flags this API version knows.
pub const ROOT_ALL: u32 = ROOT_CACHE;

/// Where a hierarchy of nodes starts ([`super::FmHostApi::register_root`]): a container without a parent.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmRoot {
    pub size: usize,
    pub id: FmStr,
    /// Its name (address bar, tab, window title).
    pub title: FmStr,
    /// Id of a registered icon (tab, address bar); empty: the icon of its node type.
    pub icon: FmStr,
    /// The start of its addresses in the address bar, before `://` (`sftp`, `sql`): lowercase ASCII letters,
    /// digits, `+`, `-` and `.`, starting with a letter, at most 32 bytes. The first plugin to register a scheme
    /// keeps it; filemar refuses a later registration with a warning naming the plugin that owns it.
    pub scheme: FmStr,
    /// What joins the ids of an address in the address bar (`/` for SFTP, `.` for SQL); not empty, at most 8
    /// bytes.
    pub separator: FmStr,
    /// Id of a registered node type that is a container: what the root itself is.
    pub node_type: FmStr,
    /// Id of a registered profile: how the children of the root and of every container that names none are shown.
    pub profile: FmStr,
    /// `ROOT_*` flags.
    pub flags: u32,
}

/// What names a node: its root and its chain.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmAddress {
    pub size: usize,
    /// Id of the root.
    pub root: FmStr,
    /// The ids from the root's children down to the node, its own last; empty: the root itself.
    pub chain: FmStrList,
}

/// What a container says about itself while a list shows its children ([`super::FmPluginApi::describe`],
/// [`super::FmHostApi::description_changed`]); for any other node only `address` counts (Copy path).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmDescription {
    pub size: usize,
    /// Its name in tabs, the window title and its breadcrumb; empty: its id, for the root the root's title.
    pub title: FmStr,
    /// The address bar's text; empty: the scheme, `://` and the chain joined by the root's separator.
    pub address: FmStr,
    /// The status bar text while its children are shown; may be empty.
    pub status: FmStr,
    /// Id of a registered profile ([`FmProfile`]) for its children; empty: the root's.
    pub profile: FmStr,
    /// Paths ([`super::FmHostApi::node_path`]) of children to select, replacing the selection; empty: the
    /// selection stays.
    pub selected: FmStrList,
}

/// What changed among the children of a container ([`super::FmHostApi::nodes_changed`]). The values follow the
/// fields of the container's profile.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmNodeChanges {
    pub size: usize,
    /// New nodes; `added_count` elements.
    pub added: *const FmNode,
    pub added_count: usize,
    /// Nodes that are there already (matched by chain and id), as they are now; `changed_count` elements.
    pub changed: *const FmNode,
    pub changed_count: usize,
    /// Paths ([`super::FmHostApi::node_path`]) of the nodes that are gone.
    pub removed: FmStrList,
}

/// [`super::FmHostApi::node_address`]: receives the address, borrowed for the call.
pub type FmAddressSink = unsafe extern "C" fn(user: *mut c_void, address: *const FmAddress);

/// [`super::FmHostApi::get_held_nodes`]: receives the paths, borrowed for the call.
pub type FmStrListSink = unsafe extern "C" fn(user: *mut c_void, paths: FmStrList);
