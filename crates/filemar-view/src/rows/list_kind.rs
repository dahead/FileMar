//! What a list of rows shows ([`ListKind`]: a folder, search results, the trash, a tag view, a compare result) and
//! the other facts its columns follow from ([`ListColumns`]). The columns that belong to a kind are not part of the
//! folder's look: they stand right after the column they explain.

use filemar_core::settings::Column;

/// What the items of a list are, as far as its columns and their headers depend on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListKind {
    /// The items of one folder.
    #[default]
    Folder,
    /// A search's hits below a folder; `full_text`: found by their contents (the Match column).
    Search { full_text: bool },
    /// The trash: the folder column is the original location, the date the day of deletion.
    Trash,
    /// The items of a tag, lying in many folders.
    Tagged,
    /// A compare result, its items lying in many folders; `checksums`: checksums were computed for it.
    Compare { checksums: bool },
}

impl ListKind {
    /// The columns shown right after the name for what the list is.
    pub(super) fn after_name(self) -> &'static [Column] {
        match self {
            ListKind::Folder => &[],
            ListKind::Search { full_text: true } => &[Column::Match, Column::Folder],
            ListKind::Search { full_text: false } | ListKind::Trash | ListKind::Tagged | ListKind::Compare { .. } => {
                &[Column::Folder]
            }
        }
    }

    /// The column shown right after the hash for what the list is.
    pub(super) fn after_hash(self) -> Option<Column> {
        match self {
            ListKind::Compare { checksums: true } => Some(Column::Checksum),
            ListKind::Compare { checksums: false }
            | ListKind::Folder
            | ListKind::Search { .. }
            | ListKind::Trash
            | ListKind::Tagged => None,
        }
    }
}

/// What decides which columns a list shows besides the folder's look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListColumns {
    pub kind: ListKind,
    /// The shown folder syncs with a cloud: the status column is shown.
    pub cloud: bool,
    /// The list is compared with the other one: the compare column right after the name.
    pub comparing: bool,
}
