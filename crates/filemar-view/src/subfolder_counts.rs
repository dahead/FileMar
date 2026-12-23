//! The entry counts of the shown folder's subfolders, read one level deep on a worker: what to read
//! ([`CountRequest`], made on the UI thread), what the worker read ([`Counted`]), and the counts a view keeps and
//! asks by item ([`SubfolderCounts`]). The folders are found by name, so the counts hold through a refresh that
//! numbers the items anew.

use super::view_cx::ViewRead;
use filemar_fs::control::Control;
use filemar_fs::listing::{DirReader, ItemIx};
use filemar_fs::path::LocalPath;
use filemar_fs::tree::{FileClass, Limits, Node, NodeId, NodeKind, Tree, scan};
use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::Arc;

/// The subfolders of a local folder to count, with what reading them needs.
pub struct CountRequest {
    root: LocalPath,
    folders: Vec<OsString>,
    reader: Arc<dyn DirReader>,
    show_hidden: bool,
    /// How many of each folder's files are read by kind as well.
    files: u32,
}

impl CountRequest {
    /// For the items `folders` of the shown folder; `None` when it is not a local folder or there is nothing to
    /// count.
    pub fn of(vcx: &ViewRead<'_>, folders: impl IntoIterator<Item = ItemIx>) -> Option<Self> {
        let root = vcx.core.local_folder()?.clone();
        let folders: Vec<OsString> = folders.into_iter().map(|i| vcx.core.listing().os_name(i).to_owned()).collect();
        if folders.is_empty() {
            return None;
        }
        let reader = vcx.host().dir_reader();
        Some(Self { root, folders, reader, show_hidden: vcx.core.shown().show_hidden(), files: 0 })
    }

    /// Up to `files` files of each folder are told by kind as well ([`SubfolderCounts::main_class`]).
    pub fn with_files(self, files: u32) -> Self {
        Self { files, ..self }
    }

    /// The first `max` folders among the shown items, in their order.
    pub fn shown_folders(vcx: &ViewRead<'_>, max: usize) -> impl Iterator<Item = ItemIx> {
        vcx.core.shown().view().iter().copied().filter(|&i| vcx.core.listing().item(i).is_dir()).take(max)
    }

    /// Reads the folders (on a worker); `None` when cancelled.
    pub fn read(self, control: &Control) -> Option<Counted> {
        let limits = Limits {
            levels: 1,
            files_per_dir: self.files,
            dirs_per_dir: 0,
            max_nodes: self.folders.len() as u32 * (self.files + 1) + 1,
            show_hidden: self.show_hidden,
            mounted_tops: true,
        };
        let tree = scan(&self.root, &self.folders, self.reader.as_ref(), limits, control).ok()?;
        Some(Counted { tree: Arc::new(tree), names: self.folders })
    }
}

/// What a worker read for a [`CountRequest`]: the tree, whose top nodes are the folders `names` in their order.
pub struct Counted {
    tree: Arc<Tree>,
    names: Vec<OsString>,
}

/// The entry counts of the shown folder's subfolders, once read: the tree and each folder's node in it by name.
#[derive(Default)]
pub struct SubfolderCounts {
    tree: Option<Arc<Tree>>,
    nodes: HashMap<OsString, NodeId>,
}

impl From<Counted> for SubfolderCounts {
    fn from(counted: Counted) -> Self {
        let nodes = counted.names.into_iter().zip(counted.tree.tops()).collect();
        Self { tree: Some(counted.tree), nodes }
    }
}

impl SubfolderCounts {
    /// Forgets the counts; returns whether there were any.
    pub fn clear(&mut self) -> bool {
        self.nodes.clear();
        self.tree.take().is_some()
    }

    /// What was read of folder `item`.
    pub fn node(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<&Node> {
        let node = *self.nodes.get(vcx.core.listing().os_name(item))?;
        self.tree.as_deref()?.get(node)
    }

    /// The kind of file most of the files read of folder `item` are; `None` while it is not read, has no files or was
    /// read without them.
    pub fn main_class(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<FileClass> {
        let files = self.node(vcx, item)?.contents()?.files();
        let tree = self.tree.as_deref()?;
        let mut count = [0u32; FileClass::ALL.len()];
        for node in (0..files.len()).filter_map(|k| tree.get(files.nth_node(k)?)) {
            if let NodeKind::File(class) = node.kind {
                count[class as usize] += 1;
            }
        }
        let most = FileClass::ALL.into_iter().max_by_key(|&class| count[class as usize])?;
        (count[most as usize] > 0).then_some(most)
    }

    /// The count of entries of folder `item`, once read.
    pub fn count(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<u32> {
        self.node(vcx, item)?.contents().map(|c| c.entries)
    }
}
