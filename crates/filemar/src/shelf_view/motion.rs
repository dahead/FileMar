//! The shelf's rows as the view shows them: an item that comes grows in at its place, one that goes shrinks away
//! where it was, so the rows around it slide instead of jumping (`filemar-ui` §4). The shelf only appends items and
//! takes items off without reordering the rest, so the shown order is the old rows, then the new items.

use filemar_core::shelf::ShelfItem;
use filemar_fs::path::{ItemPath, PathCase};
use filemar_ui_base::anim::Anim;
use std::collections::HashMap;

pub(super) struct Row {
    pub(crate) item: ShelfItem,
    /// 1 = full height, 0 = gone.
    pub(crate) size: Anim,
    /// Taken off the shelf: shrinking away, then dropped.
    pub(crate) leaving: bool,
}

#[derive(Default)]
pub(super) struct Rows {
    shown: Vec<Row>,
    /// The first sync shows what is there without animation.
    synced: bool,
}

/// The rows of one folder: the folder and indexes into [`Rows::shown`].
pub(super) struct Group {
    /// `None` for the roots (`/`, a drive) on the shelf.
    pub(crate) folder: Option<ItemPath>,
    pub(crate) rows: Vec<usize>,
}

impl Rows {
    /// Follows the shelf's `items` at time `now`; `duration` 0 (reduced motion) jumps.
    pub(super) fn sync(&mut self, items: &[ShelfItem], now: f64, duration: f32) {
        let duration = if self.synced { duration } else { 0.0 };
        self.synced = true;
        let mut wanted: HashMap<&ItemPath, &ShelfItem> = items.iter().map(|i| (&i.path, i)).collect();
        for row in &mut self.shown {
            match wanted.remove(&row.item.path) {
                Some(item) => {
                    row.item.kind = item.kind;
                    if row.leaving {
                        row.leaving = false;
                        row.size.set(1.0, now, duration);
                    }
                }
                None if !row.leaving => {
                    row.leaving = true;
                    row.size.set(0.0, now, duration);
                }
                None => {}
            }
        }
        self.shown.retain(|row| !row.leaving || row.size.get(now, duration) > 0.001);
        for item in items.iter().filter(|i| wanted.contains_key(&i.path)) {
            let mut size = Anim::new(0.0);
            size.set(1.0, now, duration);
            self.shown.push(Row { item: item.clone(), size, leaving: false });
        }
    }

    /// Row `index` of the shown order.
    pub(super) fn row(&self, index: usize) -> &Row {
        &self.shown[index]
    }

    /// No row is shown (none left shrinking either).
    pub(super) fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    /// Whether a row is still growing or shrinking.
    pub(super) fn moving(&self, now: f64, duration: f32) -> bool {
        self.shown.iter().any(|r| r.leaving || r.size.is_moving(now, duration))
    }

    /// The rows by folder, the folders in the order their first row stands.
    pub(super) fn groups(&self, case: PathCase) -> Vec<Group> {
        let mut groups: Vec<Group> = Vec::new();
        let same = |a: Option<&ItemPath>, b: Option<&ItemPath>| match (a, b) {
            (Some(a), Some(b)) => a.same(b, case),
            (a, b) => a.is_none() && b.is_none(),
        };
        for (index, row) in self.shown.iter().enumerate() {
            let folder = row.item.folder();
            match groups.iter_mut().find(|g| same(g.folder.as_ref(), folder.as_ref())) {
                Some(group) => group.rows.push(index),
                None => groups.push(Group { folder, rows: vec![index] }),
            }
        }
        groups
    }
}
