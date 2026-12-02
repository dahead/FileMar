//! What an item command acts on, the same type whoever holds the items ([`Targets`]): the list's selection (with the
//! items selected below the shown folder), what a drawn view picked apart from it (the landscape's scanned items, the
//! metro map's stations, the space views' deeper items, the calendar's files), or a row of the navigation pane. The
//! holder may run an operation its own way first ([`ItemOp`], [`OpUse`]); the window's generic operation runs
//! otherwise (chain of responsibility).

use super::core::ListCore;
use super::view_cx::ViewCx;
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

/// One item a command acts on.
#[derive(Clone, Debug)]
pub struct Target {
    pub path: PathBuf,
    pub folder: bool,
}

/// The items a command acts on, and the folder it acts on when it needs one (the list's folder, the row's folder).
#[derive(Clone, Debug)]
pub struct Targets {
    pub items: Vec<Target>,
    pub folder: PathBuf,
    pub source: TargetSource,
}

impl Targets {
    /// Targets from (path, is folder) pairs.
    pub fn of(items: Vec<(PathBuf, bool)>, folder: PathBuf, source: TargetSource) -> Self {
        let items = items.into_iter().map(|(path, folder)| Target { path, folder }).collect();
        Targets { items, folder, source }
    }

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
        self.items.iter().filter(|t| t.folder).map(|t| t.path.clone()).collect()
    }

    /// How many items are folders.
    pub fn folder_count(&self) -> usize {
        self.items.iter().filter(|t| t.folder).count()
    }

    /// The items as (path, is folder) pairs.
    pub fn into_pairs(self) -> Vec<(PathBuf, bool)> {
        self.items.into_iter().map(|t| (t.path, t.folder)).collect()
    }
}

/// An operation on targets that a holder may run its own way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ItemOp {
    /// Delete or move to the trash.
    Delete { permanent: bool },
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
        let mut items: Vec<(PathBuf, bool)> = core
            .sel()
            .in_order(core.shown().view())
            .map(|i| (self.item_path(i), core.listing().item(i).is_dir()))
            .collect();
        items.extend(core.deep().items());
        Targets::of(items, core.folder().to_path_buf(), TargetSource::List)
    }
}
