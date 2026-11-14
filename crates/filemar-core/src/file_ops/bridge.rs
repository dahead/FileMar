//! Copy and move between real folders and plugins' nodes, and between the roots of plugins ([`super::nodes`]):
//! a real file goes into a node and a node into a real file through their streams, a folder becomes a container
//! and a container a folder. The rules of [`super::transfer`] hold where they mean something here: errors are
//! collected and the operation goes on, a folder never goes into itself, existing folders and containers are
//! merged, an existing file or node is a conflict (Replace, Skip, Keep both, and Resume where a shorter target can
//! be continued), links are not followed. A node's local name is its label made valid for the file system.
//!
//! Before anything is copied the sources are counted: real folders walked, containers listed once (the copy uses
//! that listing). A move removes each source once everything below it arrived: a container in one request.

pub(super) use super::bridge_items::{Dest, Existing, Item};
use super::nodes::{NodeError, NodeMeta};
use super::scan::Totals;
use super::{Conflict, OpContext, OpKind, OpOutcome, OpRequest, Phase, Progress, Resolution};
use crate::control::Control;
use crate::i18n::t;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) struct Bridge<'a> {
    pub(super) moving: bool,
    pub(super) ctx: &'a OpContext,
    pub(super) control: &'a Control,
    pub(super) progress: &'a Progress,
    pub(super) outcome: &'a mut OpOutcome,
    for_all: Option<Resolution>,
}

pub(super) fn run(
    request: &OpRequest,
    target: &Path,
    ctx: &OpContext,
    control: &Control,
    progress: &Progress,
    outcome: &mut OpOutcome,
) {
    let mut size = Totals::default();
    let mut items = Vec::with_capacity(request.sources.len());
    for path in &request.sources {
        match Item::read(path, ctx, control, &mut size) {
            Ok(item) => items.push(item),
            Err(NodeError::Stopped) => return,
            Err(NodeError::Failed(e)) => outcome.error(path, e),
        }
        if control.checkpoint().is_err() {
            return;
        }
    }
    progress.set_totals(size.bytes, size.items);
    progress.set_phase(Phase::Running);
    let mut dest = match Dest::open(target, ctx, control) {
        Ok(dest) => dest,
        Err(e) => return outcome.error(target, e.text()),
    };
    let moving = request.kind == OpKind::Move;
    let mut bridge = Bridge { moving, ctx, control, progress, outcome, for_all: None };
    for item in &items {
        if control.checkpoint().is_err() {
            break;
        }
        if item.is_container() && ctx.case.is_under(target, item.path()) {
            bridge.done(item.size(control));
            bridge.outcome.error(item.path(), t("Cannot copy or move a folder into itself"));
            continue;
        }
        if bridge.item(item, &mut dest, true) && moving {
            bridge.remove_sources(&[item.path().to_path_buf()]);
        }
    }
}

impl Bridge<'_> {
    pub(super) fn done(&self, size: Totals) {
        self.progress.add_bytes(size.bytes);
        self.progress.add_items(size.items);
    }

    pub(super) fn fail(&mut self, item: &Item, error: NodeError) {
        if let NodeError::Failed(text) = error {
            self.outcome.error(item.path(), text);
        }
    }

    /// The name `item` gets in `dest`: a real item's own; a node's label, made valid for a real folder.
    fn name(&self, item: &Item, dest: &Dest) -> String {
        let name = match item {
            Item::Local { path, .. } => path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            Item::Node { meta, .. } if meta.label.is_empty() => meta.id.clone(),
            Item::Node { meta, .. } => meta.label.clone(),
        };
        match dest {
            Dest::Local(_) => self.ctx.names.make_valid(&name),
            Dest::Node { .. } => name,
        }
    }

    /// Copies or moves `item` into `dest` (`top`: a source the user chose); true when all of it arrived.
    fn item(&mut self, item: &Item, dest: &mut Dest, top: bool) -> bool {
        self.progress.set_current(item.path());
        let name = self.name(item, dest);
        let existing = match dest.lookup(&name, self.ctx, self.control) {
            Ok(existing) => existing,
            Err(e) => {
                self.fail(item, e);
                return false;
            }
        };
        let Some(existing) = existing else { return self.create(item, dest, &name, top) };
        if existing.path() == item.path() {
            self.done(item.size(self.control));
            self.outcome.error(item.path(), t("Source and target are the same item"));
            return false;
        }
        match (item.is_container(), existing.is_container()) {
            (true, true) => {
                self.progress.add_items(1);
                match self.enter(dest, existing.path().to_path_buf()) {
                    Ok(mut inner) => self.children(item, &mut inner),
                    Err(e) => {
                        self.fail(item, e);
                        false
                    }
                }
            }
            (false, false) => self.conflict(item, dest, &name, &existing, top),
            _ => {
                self.done(item.size(self.control));
                self.outcome.error(item.path(), t("A file and a folder have the same name"));
                false
            }
        }
    }

    /// The container or folder `path` inside `dest`, as a target.
    fn enter(&self, dest: &Dest, path: PathBuf) -> Result<Dest, NodeError> {
        Ok(match dest {
            Dest::Local(_) => Dest::Local(path),
            Dest::Node { .. } => {
                let takes = self.ctx.nodes.takes(&path, self.control)?;
                Dest::Node { path, takes, children: None }
            }
        })
    }

    /// `name` is free in `dest`: makes the folder or container and copies into it, or copies the file.
    fn create(&mut self, item: &Item, dest: &mut Dest, name: &str, top: bool) -> bool {
        if !item.is_container() {
            let copied = self.copy_leaf(item, dest, name, super::bridge_copy::How::New);
            if copied && top {
                self.created(dest, name);
            }
            return copied;
        }
        let made = match dest {
            Dest::Local(folder) => {
                let path = folder.join(name);
                self.ctx
                    .files
                    .create_folder(&path)
                    .map(|()| Dest::Local(path))
                    .map_err(|e| NodeError::Failed(e.to_string()))
            }
            Dest::Node { takes, .. } if !takes.containers => {
                Err(NodeError::Failed(t("Folders cannot be made in this folder.").to_owned()))
            }
            Dest::Node { path, .. } => self.ctx.nodes.create_container(path, name, self.control).and_then(|made| {
                let takes = self.ctx.nodes.takes(&made, self.control)?;
                Ok(Dest::Node { path: made, takes, children: Some(HashMap::new()) })
            }),
        };
        let mut inner = match made {
            Ok(inner) => inner,
            Err(e) => {
                self.done(item.size(self.control));
                self.fail(item, e);
                return false;
            }
        };
        self.progress.add_items(1);
        if let Dest::Node { path, .. } = &inner {
            let id = crate::virtual_folder::vfs_level(path).and_then(|l| crate::chain::last(l.argument));
            let id = id.map(std::borrow::Cow::into_owned).unwrap_or_default();
            dest.add(NodeMeta {
                path: path.clone(),
                label: name.to_owned(),
                id,
                container: true,
                ..NodeMeta::default()
            });
        }
        if top {
            self.created(dest, name);
        }
        let complete = self.children(item, &mut inner);
        if let (Dest::Local(path), Item::Node { meta, .. }) = (&inner, item) {
            self.set_local_times(path, meta.times);
        }
        complete
    }

    /// A top-level item arrived as `name` in a real folder: the copy's undo removes it.
    pub(super) fn created(&mut self, dest: &Dest, name: &str) {
        if let (Dest::Local(folder), false) = (dest, self.moving) {
            self.outcome.created.push(folder.join(name));
        }
    }

    /// Copies what `item` holds into `dest`; true when all of it arrived. In a move, the children that arrived
    /// leave their place at once when something else stays (the item itself goes with its parent otherwise).
    fn children(&mut self, item: &Item, dest: &mut Dest) -> bool {
        let mut arrived: Vec<PathBuf> = Vec::new();
        let mut all = true;
        match item {
            Item::Local { path, .. } => {
                let entries = match fs::read_dir(path) {
                    Ok(entries) => entries,
                    Err(e) => {
                        self.outcome.error(path, e.to_string());
                        return false;
                    }
                };
                for entry in entries.filter_map(Result::ok) {
                    if self.control.checkpoint().is_err() {
                        return false;
                    }
                    let path = entry.path();
                    match path.symlink_metadata() {
                        Ok(meta) => {
                            let child = Item::Local { path, meta };
                            if self.item(&child, dest, false) {
                                arrived.push(child.path().to_path_buf());
                            } else {
                                all = false;
                            }
                        }
                        Err(e) => {
                            self.outcome.error(&path, e.to_string());
                            all = false;
                        }
                    }
                }
            }
            Item::Node { children, .. } => {
                for child in children {
                    if self.control.checkpoint().is_err() {
                        return false;
                    }
                    if self.item(child, dest, false) {
                        arrived.push(child.path().to_path_buf());
                    } else {
                        all = false;
                    }
                }
            }
        }
        if !all && self.moving && !arrived.is_empty() {
            self.remove_sources(&arrived);
        }
        all && !self.control.is_cancelled()
    }

    /// A file or node of the same name is there: the user decides.
    fn conflict(&mut self, item: &Item, dest: &mut Dest, name: &str, existing: &Existing, top: bool) -> bool {
        use super::bridge_copy::How;
        let resume_at = self.resume_at(item, dest, existing);
        let conflict = Conflict {
            source: item.path().to_path_buf(),
            target: existing.path().to_path_buf(),
            source_meta: item.item_meta(),
            target_meta: existing.item_meta(),
            can_resume: resume_at.is_some(),
        };
        let Some(resolution) = self.decide(&conflict) else { return false };
        let resolution = match (resolution, resume_at) {
            // "Resume" for all where this one cannot: complete is complete, anything else is written anew.
            (Resolution::Resume, None) if item.length().is_some() && item.length() == existing.length() => {
                Resolution::Skip
            }
            (Resolution::Resume, None) => Resolution::Replace,
            (resolution, _) => resolution,
        };
        match resolution {
            Resolution::Skip => {
                self.done(item.size(self.control));
                false
            }
            Resolution::Replace => self.copy_leaf(item, dest, name, How::Replace),
            Resolution::Resume => self.copy_leaf(item, dest, name, How::Resume(resume_at.unwrap_or(0))),
            Resolution::KeepBoth => {
                let free = match dest.free_name(name, self.ctx, self.control) {
                    Ok(free) => free,
                    Err(e) => {
                        self.fail(item, e);
                        return false;
                    }
                };
                let copied = self.copy_leaf(item, dest, &free, How::New);
                if copied && top {
                    self.created(dest, &free);
                }
                copied
            }
        }
    }

    /// Where a copy of `item` over `existing` can continue: the length of a shorter target, when both sides
    /// can start at an offset.
    fn resume_at(&self, item: &Item, dest: &Dest, existing: &Existing) -> Option<u64> {
        let (have, want) = (existing.length()?, item.length()?);
        let source_seeks = match item {
            Item::Local { meta, .. } => meta.is_file(),
            Item::Node { meta, .. } => meta.can_seek,
        };
        let target_seeks = match (dest, existing) {
            (Dest::Local(_), Existing::Local { meta, .. }) => meta.is_file(),
            (Dest::Node { takes, .. }, Existing::Node(meta)) => takes.seek && meta.can_seek,
            _ => false,
        };
        (have > 0 && have < want && source_seeks && target_seeks).then_some(have)
    }

    fn decide(&mut self, conflict: &Conflict) -> Option<Resolution> {
        if let Some(r) = self.for_all {
            return Some(r);
        }
        self.progress.set_phase(Phase::Conflict);
        let decision = self.ctx.conflicts.resolve(conflict);
        self.progress.set_phase(Phase::Running);
        let Some(decision) = decision else {
            self.control.cancel();
            return None;
        };
        if decision.for_all {
            self.for_all = Some(decision.resolution);
        }
        Some(decision.resolution)
    }
}
