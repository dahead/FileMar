//! The sides of a copy between real folders and plugins' nodes ([`super::bridge`]): what is copied ([`Item`]),
//! what lies in the target under a name ([`Existing`]) and the target itself ([`Dest`]).

use super::OpContext;
use super::nodes::{NodeError, NodeMeta, Takes, Times, is_node};
use super::scan::{Totals, is_link, totals};
use crate::control::Control;
use crate::dir_reader::meta_from_std;
use crate::i18n::t;
use crate::listing::{ATTR_DIRECTORY, ItemMeta};
use crate::naming::split_name;
use std::collections::HashMap;
use std::fs::Metadata;
use std::path::{Path, PathBuf};

/// Something to copy: a real item, or a node with the children of a container.
pub(super) enum Item {
    Local { path: PathBuf, meta: Metadata },
    Node { meta: NodeMeta, children: Vec<Item> },
}

impl Item {
    /// The item `path` with what it holds counted.
    pub(super) fn read(path: &Path, ctx: &OpContext, control: &Control, size: &mut Totals) -> Result<Item, NodeError> {
        if !is_node(path) {
            let meta = path.symlink_metadata().map_err(|e| NodeError::Failed(e.to_string()))?;
            let counted = totals(path, control);
            (size.bytes, size.items) = (size.bytes + counted.bytes, size.items + counted.items);
            return Ok(Item::Local { path: path.to_path_buf(), meta });
        }
        let meta = ctx.nodes.stat(path, control)?;
        if !meta.container && !meta.readable {
            return Err(NodeError::Failed(t("This item holds nothing that can be copied.").to_owned()));
        }
        Item::node(meta, ctx, control, size)
    }

    fn node(meta: NodeMeta, ctx: &OpContext, control: &Control, size: &mut Totals) -> Result<Item, NodeError> {
        size.items += 1;
        if !meta.container {
            size.bytes += meta.length.unwrap_or(0);
            return Ok(Item::Node { meta, children: Vec::new() });
        }
        let listed = ctx.nodes.children(&meta.path, control)?;
        let children: Result<Vec<Item>, NodeError> =
            listed.into_iter().map(|child| Item::node(child, ctx, control, size)).collect();
        Ok(Item::Node { meta, children: children? })
    }

    pub(super) fn path(&self) -> &Path {
        match self {
            Item::Local { path, .. } => path,
            Item::Node { meta, .. } => &meta.path,
        }
    }

    pub(super) fn is_container(&self) -> bool {
        match self {
            Item::Local { meta, .. } => meta.is_dir() && !is_link(meta),
            Item::Node { meta, .. } => meta.container,
        }
    }

    /// The bytes it holds, where known.
    pub(super) fn length(&self) -> Option<u64> {
        match self {
            Item::Local { meta, .. } => Some(meta.len()),
            Item::Node { meta, .. } => meta.length,
        }
    }

    pub(super) fn times(&self) -> Times {
        let secs = |time: std::io::Result<std::time::SystemTime>| time.ok().map(crate::dir_reader::unix_secs);
        match self {
            Item::Local { meta, .. } => Times { changed: secs(meta.modified()), created: secs(meta.created()) },
            Item::Node { meta, .. } => meta.times,
        }
    }

    /// Size and dates for a conflict.
    pub(super) fn item_meta(&self) -> ItemMeta {
        match self {
            Item::Local { meta, .. } => meta_from_std(meta),
            Item::Node { meta, .. } => node_item_meta(meta),
        }
    }

    /// Totals of what is below it, for an item finished without copying it. A real folder is walked again.
    pub(super) fn size(&self, control: &Control) -> Totals {
        match self {
            Item::Local { path, .. } => totals(path, control),
            Item::Node { meta, children } => {
                children.iter().map(|c| c.size(control)).fold(
                    Totals { bytes: if meta.container { 0 } else { meta.length.unwrap_or(0) }, items: 1 },
                    |a, b| Totals { bytes: a.bytes + b.bytes, items: a.items + b.items },
                )
            }
        }
    }
}

fn node_item_meta(meta: &NodeMeta) -> ItemMeta {
    ItemMeta {
        attrs: if meta.container { ATTR_DIRECTORY } else { 0 },
        size: meta.length.unwrap_or(0),
        modified: meta.times.changed.unwrap_or(0),
        created: meta.times.created.unwrap_or(0),
        ..ItemMeta::default()
    }
}

/// What lies in the target under a name.
pub(super) enum Existing {
    Local { path: PathBuf, meta: Metadata },
    Node(NodeMeta),
}

impl Existing {
    pub(super) fn path(&self) -> &Path {
        match self {
            Existing::Local { path, .. } => path,
            Existing::Node(meta) => &meta.path,
        }
    }

    pub(super) fn is_container(&self) -> bool {
        match self {
            Existing::Local { meta, .. } => meta.is_dir() && !is_link(meta),
            Existing::Node(meta) => meta.container,
        }
    }

    pub(super) fn length(&self) -> Option<u64> {
        match self {
            Existing::Local { meta, .. } => Some(meta.len()),
            Existing::Node(meta) => meta.length,
        }
    }

    pub(super) fn item_meta(&self) -> ItemMeta {
        match self {
            Existing::Local { meta, .. } => meta_from_std(meta),
            Existing::Node(meta) => node_item_meta(meta),
        }
    }
}

/// Where items go: a real folder, or a container with what it takes and its children by id (listed when first
/// needed).
pub(super) enum Dest {
    Local(PathBuf),
    Node { path: PathBuf, takes: Takes, children: Option<HashMap<String, NodeMeta>> },
}

impl Dest {
    pub(super) fn open(path: &Path, ctx: &OpContext, control: &Control) -> Result<Dest, NodeError> {
        if !is_node(path) {
            if !path.is_dir() {
                return Err(NodeError::Failed(t("Target folder not found").to_owned()));
            }
            return Ok(Dest::Local(path.to_path_buf()));
        }
        let takes = ctx.nodes.takes(path, control)?;
        Ok(Dest::Node { path: path.to_path_buf(), takes, children: None })
    }

    /// The children of a container, listed once.
    fn listed(&mut self, ctx: &OpContext, control: &Control) -> Result<&mut HashMap<String, NodeMeta>, NodeError> {
        let Dest::Node { path, children, .. } = self else { unreachable!("only containers are listed") };
        if children.is_none() {
            let listed = ctx.nodes.children(path, control)?;
            *children = Some(listed.into_iter().map(|child| (child.id.clone(), child)).collect());
        }
        Ok(children.as_mut().expect("listed above"))
    }

    pub(super) fn lookup(
        &mut self,
        name: &str,
        ctx: &OpContext,
        control: &Control,
    ) -> Result<Option<Existing>, NodeError> {
        if let Dest::Local(folder) = self {
            let path = folder.join(name);
            return Ok(path.symlink_metadata().ok().map(|meta| Existing::Local { path, meta }));
        }
        Ok(self.listed(ctx, control)?.get(name).cloned().map(Existing::Node))
    }

    /// A free name "stem (2).ext" next to `name`.
    pub(super) fn free_name(&mut self, name: &str, ctx: &OpContext, control: &Control) -> Result<String, NodeError> {
        let (stem, ext) = split_name(name, false);
        for n in 2u32.. {
            let candidate = format!("{stem} ({n}){ext}");
            if self.lookup(&candidate, ctx, control)?.is_none() {
                return Ok(candidate);
            }
        }
        unreachable!("an unused name exists")
    }

    /// A node `id` was written into the container: later lookups find it.
    pub(super) fn add(&mut self, meta: NodeMeta) {
        if let Dest::Node { children: Some(children), .. } = self {
            children.insert(meta.id.clone(), meta);
        }
    }
}
