//! What an item command acts on, the same type whoever holds the items ([`Targets`]): the list's selection (with the
//! items selected below the shown folder), what a drawn view picked apart from it (the landscape's scanned items, the
//! metro map's stations, the space views' deeper items, the calendar's files), or a row of the navigation pane. The
//! holder may run an operation its own way first ([`ItemOp`], [`OpUse`]); the window's generic operation runs
//! otherwise (chain of responsibility).

use super::core::ListCore;
use super::view_cx::ViewCx;
use filemar_fs::path::{Item, Place};
use std::ops::Deref;
use std::path::PathBuf;

/// Who holds the targets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TargetSource {
    /// The list's selection.
    List,
    /// What the shown view picked apart from the list's selection.
    View,
    /// A row of the navigation pane.
    Row,
}

/// The items a command acts on, and the place it acts on when it needs one (the list's place, the row's folder).
#[derive(Clone, Debug)]
pub struct Targets {
    pub items: Vec<Item>,
    pub folder: Option<Place>,
    pub source: TargetSource,
}

impl Targets {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The items' paths.
    pub fn paths(&self) -> Vec<PathBuf> {
        self.items.iter().map(|t| t.path.clone()).collect()
    }

    /// The paths of the items that are folders.
    pub fn folder_paths(&self) -> Vec<PathBuf> {
        self.items.iter().filter(|t| t.is_folder()).map(|t| t.path.clone()).collect()
    }

    /// How many items are folders.
    pub fn folder_count(&self) -> usize {
        self.items.iter().filter(|t| t.is_folder()).count()
    }
}

/// Which context menu what a view picked gets.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PickMenu {
    /// Opening the items, showing where they are and copying their paths.
    #[default]
    Places,
    /// The item menu of the list's selection.
    Items,
}

/// An operation on targets that a holder may run its own way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ItemOp {
    Delete(DeleteMode),
}

/// Where deleted items go: to the trash (undoable) or away for good.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeleteMode {
    Trash,
    Permanent,
}

/// Whether the holder ran an operation itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OpUse {
    Handled,
    /// The window's generic operation runs.
    Unhandled,
}

impl<C: Deref<Target = ListCore>> ViewCx<'_, C> {
    /// The list's selection as targets, with the items selected below the shown folder.
    pub fn selection_targets(&self) -> Targets {
        let core = &*self.core;
        let mut items: Vec<Item> = core
            .sel()
            .in_order(core.shown().view())
            .filter_map(|i| Some(Item::new(self.item_location(i)?.to_path_buf(), core.listing().item(i).kind())))
            .collect();
        items.extend(core.deep().items());
        Targets { items, folder: core.place().cloned(), source: TargetSource::List }
    }
}
