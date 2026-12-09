//! How a list is sorted ([`SortOrder`]): by which column and which way. Stored as the column's id and the bool
//! `descending` (`key = "Name"`, `descending = false`).
//! A leaf below `settings` and `folder_view`; `settings` re-exports it.

use crate::columns::ColumnId;
use filemar_fs::listing::SortDirection;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SortOrder {
    /// The column sorted by; an id no column has sorts by name.
    pub key: ColumnId,
    /// Stored as the bool `descending`.
    #[serde(rename = "descending", with = "descending_flag")]
    pub direction: SortDirection,
}

impl Default for SortOrder {
    fn default() -> Self {
        SortOrder { key: ColumnId::NAME, direction: SortDirection::Ascending }
    }
}

impl SortOrder {
    /// The order after choosing column `key` (its header clicked): the same column turns, another one starts in its
    /// own direction `start`.
    pub fn clicked(self, key: ColumnId, start: SortDirection) -> SortOrder {
        if key == self.key {
            SortOrder { key, direction: self.direction.reversed() }
        } else {
            SortOrder { key, direction: start }
        }
    }
}

/// [`SortDirection`] in its stored form, the bool `descending`.
mod descending_flag {
    use filemar_fs::listing::SortDirection;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(direction: &SortDirection, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bool(*direction == SortDirection::Descending)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<SortDirection, D::Error> {
        Ok(if bool::deserialize(d)? { SortDirection::Descending } else { SortDirection::Ascending })
    }
}
