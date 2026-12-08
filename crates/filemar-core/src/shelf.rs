//! The shelf: files and folders collected from any number of folders, then copied or moved together in one
//! operation. One shelf per process, saved with the session (paths only, nothing is read ahead). A path is on the
//! shelf at most once, and nothing lies below a folder that is already on it (copying both would copy the inner
//! item twice); adding a folder takes the items below it off.

use filemar_fs::listing::ItemKind;
use filemar_fs::path::{Item, ItemPath, PathCase};
use serde::{Deserialize, Serialize};

/// One file or folder on the shelf: on this computer or on a server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfItem {
    pub path: ItemPath,
    pub kind: ItemKind,
}

impl ShelfItem {
    pub fn new(path: ItemPath, kind: ItemKind) -> ShelfItem {
        ShelfItem { path, kind }
    }

    /// The folder the item lies in; `None` for a root.
    pub fn folder(&self) -> Option<ItemPath> {
        self.path.parent()
    }

    /// A folder or a link to one.
    pub fn is_folder(&self) -> bool {
        self.kind.is_folder()
    }

    /// Whether the item lies in `folder` (`None`: is a root).
    pub fn lies_in(&self, folder: Option<&ItemPath>, case: PathCase) -> bool {
        match (self.folder(), folder) {
            (Some(own), Some(folder)) => own.same(folder, case),
            (None, None) => true,
            _ => false,
        }
    }

    /// The item as a selection, a drag or a program start hands it on.
    pub fn item(&self) -> Item {
        Item::new(self.path.to_path_buf(), self.kind)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Saved", into = "Saved")]
pub struct Shelf {
    /// In the order they were added.
    items: Vec<ShelfItem>,
}

/// An item's place on the shelf, in the order the items were added. It holds until the shelf changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShelfIx(usize);

/// What [`Shelf::add`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Added {
    /// New on the shelf.
    pub added: usize,
    /// Already on it, or below a folder on it.
    pub present: usize,
}

/// The items of one folder, as the shelf shows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// `None` for the roots (`/`, a drive) on the shelf.
    pub folder: Option<ItemPath>,
    /// Its items, in the order they were added.
    pub items: Vec<ShelfIx>,
}

/// What a copy or move of the shelf into one folder takes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// The items to copy or move.
    pub sources: Vec<ItemPath>,
    /// Items that already lie in the target folder (nothing to do).
    pub already_there: usize,
    /// Folders the target lies in (a folder cannot go into itself); they stay on the shelf.
    pub refused: Vec<ItemPath>,
}

impl Shelf {
    pub fn items(&self) -> &[ShelfItem] {
        &self.items
    }

    /// The item at `ix`, a place [`Shelf::groups`] named for this state of the shelf.
    pub fn item(&self, ix: ShelfIx) -> &ShelfItem {
        &self.items[ix.0]
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Whether `path` is on the shelf (itself, not below a folder on it).
    pub fn contains(&self, path: &ItemPath, case: PathCase) -> bool {
        self.items.iter().any(|i| i.path.same(path, case))
    }

    /// Adds `items` at the end. Items already on the shelf or below a folder on it are left out; a new folder takes
    /// the items below it off.
    pub fn add(&mut self, items: impl IntoIterator<Item = ShelfItem>, case: PathCase) -> Added {
        let mut added = Added::default();
        for item in items {
            let path = &item.path;
            if self.items.iter().any(|i| path.is_under(&i.path, case) && (i.is_folder() || i.path.same(path, case))) {
                added.present += 1;
                continue;
            }
            if item.is_folder() {
                self.items.retain(|i| !i.path.is_under(path, case));
            }
            self.items.push(item);
            added.added += 1;
        }
        added
    }

    /// Takes `paths` off the shelf; returns how many were on it.
    pub fn remove(&mut self, paths: &[ItemPath], case: PathCase) -> usize {
        let before = self.items.len();
        self.items.retain(|i| !paths.iter().any(|p| p.same(&i.path, case)));
        before - self.items.len()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// The items by folder: the folders in the order their first item was added.
    pub fn groups(&self, case: PathCase) -> Vec<Group> {
        let mut groups: Vec<Group> = Vec::new();
        for (index, item) in self.items.iter().enumerate() {
            let ix = ShelfIx(index);
            match groups.iter_mut().find(|g| item.lies_in(g.folder.as_ref(), case)) {
                Some(group) => group.items.push(ix),
                None => groups.push(Group { folder: item.folder(), items: vec![ix] }),
            }
        }
        groups
    }

    /// What a copy or move into `target` does with the items for which `usable` holds (the others, such as items
    /// that no longer exist, are not part of it).
    pub fn plan(&self, target: &ItemPath, case: PathCase, usable: impl Fn(&ShelfItem) -> bool) -> Plan {
        let mut plan = Plan::default();
        for item in self.items.iter().filter(|i| usable(i)) {
            if item.lies_in(Some(target), case) {
                plan.already_there += 1;
            } else if target.is_under(&item.path, case) {
                plan.refused.push(item.path.clone());
            } else {
                plan.sources.push(item.path.clone());
            }
        }
        plan
    }
}

/// The form in `session.json`: paths as text and whether each is a folder. A path on this computer that is no valid
/// Unicode (possible on Linux) is not saved; a text that names no item is not read.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    items: Vec<SavedItem>,
}

#[derive(Serialize, Deserialize)]
struct SavedItem {
    path: String,
    #[serde(default)]
    dir: bool,
}

impl From<Saved> for Shelf {
    fn from(saved: Saved) -> Self {
        let kind = |dir| if dir { ItemKind::Folder } else { ItemKind::File };
        let items =
            saved.items.into_iter().filter_map(|i| Some(ShelfItem::new(i.path.parse().ok()?, kind(i.dir)))).collect();
        Shelf { items }
    }
}

impl From<Shelf> for Saved {
    fn from(shelf: Shelf) -> Self {
        let unicode = |path: &ItemPath| path.local().is_none_or(|p| p.to_str().is_some());
        let items = shelf
            .items
            .into_iter()
            .filter(|i| unicode(&i.path))
            .map(|i| SavedItem { path: i.path.to_string(), dir: i.is_folder() })
            .collect();
        Saved { items }
    }
}
