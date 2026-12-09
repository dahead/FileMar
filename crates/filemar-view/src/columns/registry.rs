//! The registered columns ([`ColumnRegistry`]): the app's one list of [`ColumnSpec`]s, in the order of menus and
//! settings, found by id.

use super::{ColumnSpec, Placement};
use crate::rows::ListColumns;
use filemar_core::settings::ColumnId;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The registered columns, in menu order (within their groups).
pub struct ColumnRegistry {
    specs: &'static [&'static ColumnSpec],
    /// Position by id, built on first use.
    by_id: OnceLock<HashMap<ColumnId, usize>>,
}

impl ColumnRegistry {
    pub const fn new(specs: &'static [&'static ColumnSpec]) -> Self {
        Self { specs, by_id: OnceLock::new() }
    }

    pub fn specs(&self) -> &'static [&'static ColumnSpec] {
        self.specs
    }

    /// The column with id `id` (`None`: an id this version does not know).
    pub fn get(&self, id: ColumnId) -> Option<&'static ColumnSpec> {
        self.by_id().get(&id).map(|&ix| self.specs[ix])
    }

    /// The columns a list with `list`'s facts shows for the look's `columns`, in header order: each column of the
    /// look this version describes and whose place allows it in the list, followed by the columns placed after it.
    pub fn shown(&self, columns: &[ColumnId], list: ListColumns) -> Vec<&'static ColumnSpec> {
        let mut shown = Vec::with_capacity(columns.len() + 2);
        for &c in columns {
            let Some(spec) = self.get(c) else { continue };
            if matches!(spec.placement, Placement::Look { when } if when(list)) {
                shown.push(spec);
                shown.extend(self.followers(c, list));
            }
        }
        shown
    }

    /// The columns shown right after `after` in a list with `list`'s facts, in registry order.
    pub fn followers(&self, after: ColumnId, list: ListColumns) -> impl Iterator<Item = &'static ColumnSpec> {
        self.specs.iter().copied().filter(move |spec| match spec.placement {
            Placement::Follows { after: a, when } => a == after && when(list),
            Placement::Look { .. } => false,
        })
    }

    /// The table of positions. Two specs with one id are a mistake in the app's list, caught on first use.
    fn by_id(&self) -> &HashMap<ColumnId, usize> {
        self.by_id.get_or_init(|| {
            let mut by_id = HashMap::with_capacity(self.specs.len());
            for (ix, spec) in self.specs.iter().enumerate() {
                let earlier = by_id.insert(spec.id, ix);
                assert!(earlier.is_none(), "column {} is registered twice", spec.id.as_str());
            }
            by_id
        })
    }
}
