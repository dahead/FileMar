//! The file set (API 0.9): node types and fields for plugins whose nodes are files and folders (SFTP, FTP, SMB),
//! ready to register. They are definitions like any plugin's own: filemar knows nothing special about them.

use crate::host::Error;
use crate::{Align, Field, FieldKind, Host, NodeType, Value};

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

/// What filemar may ask of a file's contents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    pub can_read: bool,
    pub can_write: bool,
    pub can_seek: bool,
}

/// Registers the node types [`FILE`], [`LINK`] and [`FOLDER`] and the fields [`SIZE`], [`MODIFIED`] and [`CREATED`]. A
/// profile lists the fields it shows, e.g. `&[files::SIZE, files::MODIFIED]`.
pub fn register(host: &Host, contents: Contents) -> Result<(), Error> {
    let Contents { can_read, can_write, can_seek } = contents;
    let file = NodeType { id: FILE, label: "File", can_read, can_write, can_seek, ..NodeType::default() };
    host.register_node_type(&file)?;
    host.register_node_type(&NodeType { id: LINK, label: "Link", overlay: crate::abi::ICON_LINK, ..file })?;
    host.register_node_type(&NodeType { id: FOLDER, label: "Folder", container: true, ..NodeType::default() })?;
    let column = |id, title, kind, align| Field { id, title, kind, align, sort: true, ..Field::default() };
    host.register_field(&column(SIZE, "Size", FieldKind::Size, Align::Right))?;
    host.register_field(&column(MODIFIED, "Date modified", FieldKind::Time, Align::Left))?;
    host.register_field(&column(CREATED, "Date created", FieldKind::Time, Align::Left))
}

/// The value of [`SIZE`] for `bytes`.
pub fn size(bytes: u64) -> Value {
    Value::Number(i64::try_from(bytes).unwrap_or(i64::MAX))
}

/// The value of [`MODIFIED`] or [`CREATED`] for `seconds` since the Unix epoch.
pub fn time(seconds: i64) -> Value {
    Value::Number(seconds)
}
