//! The file set (API 0.9): node types and fields for plugins whose nodes are files and folders (SFTP, FTP, SMB),
//! ready to register. They are definitions like any plugin's own; their roles ([`Role::File`], [`Role::Folder`])
//! make filemar treat their nodes like real files and folders.

use crate::host::Error;
use crate::{Align, Field, FieldKind, Host, NodeType, Role, Value};

/// Id of the node type of a file: a node that holds bytes.
pub const FILE: &str = "file";
/// Id of the node type of a folder: a container.
pub const FOLDER: &str = "folder";
/// Id of the node type of a link to a file: a file shown with filemar's link arrow over its icon.
pub const LINK: &str = "link";
/// Id of the field of a file's size in bytes.
pub const SIZE: &str = "size";
/// Id of the field of the time of the last change.
pub const MODIFIED: &str = "modified";
/// Id of the field of the time of creation.
pub const CREATED: &str = "created";

/// filemar's commands a file manager offers on files and folders ([`crate::Profile::commands`]): opening,
/// the clipboard, New, Rename, Delete, selecting, copying paths, the views, sorting, the preview, refreshing,
/// filtering and searching, favorites and Properties. Each is offered where the node types allow it.
pub const COMMANDS: &[&str] = &[
    "Open",
    "OpenInNewTab",
    "OpenInNewWindow",
    "OpenWith",
    "QuickLook",
    "NewFolder",
    "Cut",
    "Copy",
    "Paste",
    "PasteIntoFolder",
    "Rename",
    "Delete",
    "DeletePermanently",
    "SelectAll",
    "InvertSelection",
    "SelectByPattern",
    "DeselectByPattern",
    "CopyPath",
    "View(Details)",
    "View(List)",
    "View(Tiles)",
    "View(MediumIcons)",
    "View(LargeIcons)",
    "Zoom(true)",
    "Zoom(false)",
    "HiddenItems",
    "ShowThumbnails",
    "PreviewPane",
    "SortBy(Name)",
    "SortDescending(false)",
    "SortDescending(true)",
    "Refresh",
    "Filter",
    "SearchSubfolders",
    "AddToFavorites",
    "RemoveFromFavorites",
    "ToggleFavorite",
    "Properties",
];

/// What filemar may ask of a file's contents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    pub can_read: bool,
    pub can_write: bool,
    pub can_seek: bool,
}

/// What the user can do with the files and folders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edits<'a> {
    /// Files, links and folders can be renamed.
    pub can_rename: bool,
    /// They can be deleted.
    pub can_delete: bool,
    /// They can be copied into another folder of the root.
    pub can_copy: bool,
    /// They can be moved into another folder of the root.
    pub can_move: bool,
    /// Folders can be searched.
    pub can_search: bool,
    /// Deleted files and folders can go to a trash the plugin keeps.
    pub has_trash: bool,
    /// The node types the user can create in a folder, e.g. `&[files::FOLDER]`.
    pub creates: &'a [&'a str],
}

/// Registers the node types [`FILE`], [`LINK`] and [`FOLDER`] and the fields [`SIZE`], [`MODIFIED`] and [`CREATED`]. A
/// profile lists the fields it shows, e.g. `&[files::SIZE, files::MODIFIED]`.
pub fn register(host: &Host, contents: Contents, edits: Edits<'_>) -> Result<(), Error> {
    let Contents { can_read, can_write, can_seek } = contents;
    let Edits { can_rename, can_delete, can_copy, can_move, can_search, has_trash, creates } = edits;
    let edited = NodeType { can_rename, can_delete, can_copy, can_move, ..NodeType::default() };
    let file = NodeType { id: FILE, label: "File", role: Role::File, can_read, can_write, can_seek, ..edited };
    host.register_node_type(&file)?;
    host.register_node_type(&NodeType { id: LINK, label: "Link", overlay: crate::abi::ICON_LINK, ..file })?;
    let folder = NodeType { id: FOLDER, label: "Folder", role: Role::Folder, container: true, ..edited };
    let folder = NodeType { can_search, has_trash, creates, ..folder };
    host.register_node_type(&folder)?;
    let column = |id, title, kind, align| Field { id, title, kind, align, sort: true, ..Field::default() };
    host.register_field(&column(SIZE, "Size", FieldKind::Length, Align::Right))?;
    host.register_field(&column(MODIFIED, "Date modified", FieldKind::Changed, Align::Left))?;
    host.register_field(&column(CREATED, "Date created", FieldKind::Created, Align::Left))
}

/// The value of [`SIZE`] for `bytes`.
pub fn size(bytes: u64) -> Value {
    Value::Number(i64::try_from(bytes).unwrap_or(i64::MAX))
}

/// The value of [`MODIFIED`] or [`CREATED`] for `seconds` since the Unix epoch.
pub fn time(seconds: i64) -> Value {
    Value::Number(seconds)
}
