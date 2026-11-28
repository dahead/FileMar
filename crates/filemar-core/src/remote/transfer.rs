//! Copy, move and delete when a server is involved (local ↔ server, server ↔ server, within one server), with the
//! rules of the local engine where they apply: the operation continues after an error, the same folder gives
//! "name - Copy", nothing goes into itself, folders merge, an existing file is a conflict, a replaced file is
//! written under a temporary name first, a cancelled file leaves nothing behind. A move within one server renames;
//! otherwise it copies and removes what was copied. Servers have no trash: delete is for good. Nothing of it can be
//! undone. Every source is walked once before the work starts (the totals), so a server folder is listed once.

use super::endpoint::{Endpoint, endpoint_of, is_walkable_dir};
use super::{RemoteFs, RemoteHub, Server};
use crate::control::{Cancelled, Control};
use crate::file_ops::{Conflict, ConflictHandler, OpKind, OpOutcome, OpRequest, Phase, Progress, Resolution};
use crate::i18n::t;
use crate::listing::{ATTR_DIRECTORY, ItemMeta};
use crate::naming::{CopyMark, free_name};
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Arc;

const CHUNK: usize = 256 * 1024;

/// Whether `request` involves a server (then [`run`] does it, not the local engine).
pub fn involves_server(request: &OpRequest) -> bool {
    request.target.as_deref().is_some_and(super::is_remote) || request.sources.iter().any(|s| super::is_remote(s))
}

/// Runs `request` (copy, move or delete; trash is refused: servers have none).
pub fn run(
    request: &OpRequest,
    hub: &dyn RemoteHub,
    conflicts: &dyn ConflictHandler,
    control: &Control,
    progress: &Progress,
) -> OpOutcome {
    let mut outcome = OpOutcome::default();
    let mut servers: Vec<(Server, Arc<dyn RemoteFs>)> = Vec::new();
    let mut connect = |server: &Server| -> io::Result<Arc<dyn RemoteFs>> {
        if let Some((_, fs)) = servers.iter().find(|(s, _)| s == server) {
            return Ok(fs.clone());
        }
        let fs = hub.connect(server)?;
        servers.push((server.clone(), fs.clone()));
        Ok(fs)
    };
    let mut sources = Vec::with_capacity(request.sources.len());
    for path in &request.sources {
        match endpoint_of(path, &mut connect) {
            Ok(end) => sources.push(end),
            Err(e) => outcome.error(path, e.to_string()),
        }
    }
    progress.set_phase(Phase::Running);
    let mut work = Work { conflicts, control, progress, outcome: &mut outcome, for_all: None };
    match request.kind {
        OpKind::Copy | OpKind::Move => match request.target.as_deref().map(|t| endpoint_of(t, &mut connect)) {
            Some(Ok(target)) => work.transfer(&sources, &target, request.kind == OpKind::Move),
            Some(Err(e)) => work.outcome.error(request.target.as_deref().unwrap_or(Path::new("")), e.to_string()),
            None => work.outcome.error(Path::new(""), t("ops.no_target_folder")),
        },
        OpKind::Delete => work.delete(&sources),
        OpKind::Trash => {
            for s in &request.sources {
                work.outcome.error(s, t("remote.no_trash"));
            }
        }
    }
    outcome.cancelled = control.is_cancelled();
    outcome
}

/// One item below a source: its path relative to the source (`""`: the source itself) and what it is.
struct Node {
    rel: String,
    meta: ItemMeta,
}

impl Node {
    fn is_dir(&self) -> bool {
        is_walkable_dir(&self.meta)
    }
}

struct Work<'a> {
    conflicts: &'a dyn ConflictHandler,
    control: &'a Control,
    progress: &'a Progress,
    outcome: &'a mut OpOutcome,
    /// A conflict answer "for all".
    for_all: Option<Resolution>,
}

fn at(base: &Endpoint, rel: &str) -> Endpoint {
    rel.split('/').filter(|p| !p.is_empty()).fold(base.clone(), |end, part| end.join(part))
}

impl Work<'_> {
    fn stop(&self) -> bool {
        self.control.is_cancelled()
    }

    /// Every item of `source` (folders before their items), counted into the totals.
    fn walk(&mut self, source: &Endpoint) -> Option<Vec<Node>> {
        let meta = match source.meta() {
            Ok(Some(meta)) => meta,
            Ok(None) => return self.fail(&source.path(), t("remote.item_not_found")),
            Err(e) => return self.fail(&source.path(), e.to_string()),
        };
        let mut nodes = Vec::new();
        self.visit(source, String::new(), meta, &mut nodes).ok()?;
        let bytes = nodes.iter().filter(|n| !n.is_dir()).map(|n| n.meta.size).sum();
        self.progress.add_totals(bytes, nodes.len() as u64);
        Some(nodes)
    }

    /// Adds `rel` and everything below it to `nodes`; `Err` once cancelled (`nodes` is partial then).
    fn visit(
        &mut self,
        source: &Endpoint,
        rel: String,
        meta: ItemMeta,
        nodes: &mut Vec<Node>,
    ) -> Result<(), Cancelled> {
        let node = Node { rel, meta };
        let is_dir = node.is_dir();
        let rel = node.rel.clone();
        nodes.push(node);
        if !is_dir {
            return Ok(());
        }
        if self.stop() {
            return Err(Cancelled);
        }
        let dir = at(source, &rel);
        match dir.list(self.control) {
            Ok(items) => {
                for (name, meta) in items {
                    let child = if rel.is_empty() { name } else { format!("{rel}/{name}") };
                    self.visit(source, child, meta, nodes)?;
                }
            }
            Err(e) if Cancelled::is(&e) => return Err(Cancelled),
            Err(e) => self.outcome.error(&dir.path(), e.to_string()),
        }
        Ok(())
    }

    fn fail<T>(&mut self, path: &Path, message: impl Into<String>) -> Option<T> {
        self.outcome.error(path, message);
        None
    }

    fn transfer(&mut self, sources: &[Endpoint], target: &Endpoint, moving: bool) {
        self.progress.set_counting(true);
        let walked: Vec<Option<Vec<Node>>> = sources
            .iter()
            .map(|s| {
                // A move within one server renames: no walk.
                if moving && s.same_side(target) { Some(Vec::new()) } else { self.walk(s) }
            })
            .collect();
        self.progress.set_counting(false);
        for (source, nodes) in sources.iter().zip(walked) {
            if self.control.checkpoint().is_err() {
                return;
            }
            if let Some(nodes) = nodes {
                self.top_level(source, &nodes, target, moving);
            }
        }
    }

    fn top_level(&mut self, source: &Endpoint, nodes: &[Node], target: &Endpoint, moving: bool) {
        let src_path = source.path();
        if target.is_under(source) {
            self.outcome.error(&src_path, t("ops.cannot_copy_move_folder"));
            return;
        }
        let name = source.name();
        let in_place = source.parent().is_some_and(|p| p.same_side(target) && p.path() == target.path());
        if in_place && moving {
            return; // moving into its own folder changes nothing
        }
        let dest = if in_place {
            let is_dir = nodes.first().is_some_and(Node::is_dir);
            let exists = |n: &OsStr| target.join(&n.to_string_lossy()).meta().ok().flatten().is_some();
            target.join(&free_name(OsStr::new(&name), is_dir, Some(CopyMark::current()), exists).to_string_lossy())
        } else {
            target.join(&name)
        };
        if moving && source.same_side(target) {
            self.rename(source, &dest);
            return;
        }
        let Some(copied) = self.copy_tree(source, nodes, &dest) else { return };
        if moving {
            self.remove_copied(source, nodes, &copied);
            self.outcome.moved.push((src_path, dest.path()));
        } else {
            self.outcome.created.push(dest.path());
        }
    }

    /// A move within one side: a rename, unless something is in the way (then nothing happens to it).
    fn rename(&mut self, source: &Endpoint, dest: &Endpoint) {
        match dest.meta() {
            Ok(None) => match source.rename(dest) {
                Ok(()) => self.outcome.moved.push((source.path(), dest.path())),
                Err(e) => self.outcome.error(&source.path(), e.to_string()),
            },
            Ok(Some(_)) => self.outcome.error(&source.path(), t("remote.target_exists")),
            Err(e) => self.outcome.error(&dest.path(), e.to_string()),
        }
        self.progress.add_items(1);
    }

    /// Copies the walked items; returns which of them arrived (by index), `None` when nothing could start.
    fn copy_tree(&mut self, source: &Endpoint, nodes: &[Node], dest: &Endpoint) -> Option<Vec<bool>> {
        let mut copied = vec![false; nodes.len()];
        for (i, node) in nodes.iter().enumerate() {
            if self.control.checkpoint().is_err() {
                break;
            }
            let (from, to) = (at(source, &node.rel), at(dest, &node.rel));
            self.progress.set_current(&from.path());
            copied[i] = if node.is_dir() { self.make_folder(&to) } else { self.copy_file(&from, &to, &node.meta) };
            if node.is_dir() && !copied[i] && i == 0 {
                return None;
            }
            self.progress.add_items(1);
        }
        Some(copied)
    }

    /// Creates `to`, or merges into the folder already there.
    fn make_folder(&mut self, to: &Endpoint) -> bool {
        match to.meta() {
            Ok(Some(m)) if m.attrs & ATTR_DIRECTORY != 0 => true,
            Ok(Some(_)) => self.fail::<()>(&to.path(), t("ops.file_folder_have_same")).is_some(),
            Ok(None) => to.make_dir().map_err(|e| self.outcome.error(&to.path(), e.to_string())).is_ok(),
            Err(e) => self.fail::<()>(&to.path(), e.to_string()).is_some(),
        }
    }

    fn copy_file(&mut self, from: &Endpoint, to: &Endpoint, meta: &ItemMeta) -> bool {
        if meta.attrs & ATTR_DIRECTORY != 0 {
            // A link to a folder: not walked into.
            return self.fail::<()>(&from.path(), t("remote.folder_link_skipped")).is_some();
        }
        let existing = match to.meta() {
            Ok(found) => found,
            Err(e) => return self.fail::<()>(&to.path(), e.to_string()).is_some(),
        };
        let mut dest = to.clone();
        let mut replace = false;
        if let Some(target_meta) = existing {
            let conflict = Conflict { source: from.path(), target: to.path(), source_meta: *meta, target_meta };
            match self.resolve(&conflict) {
                None => {
                    self.control.cancel();
                    return false;
                }
                Some(Resolution::Skip) => {
                    self.progress.add_bytes(meta.size);
                    return false;
                }
                Some(Resolution::KeepBoth) => {
                    let folder = to.parent().unwrap_or_else(|| to.clone());
                    let exists = |n: &OsStr| folder.join(&n.to_string_lossy()).meta().ok().flatten().is_some();
                    dest = folder.join(&free_name(OsStr::new(&to.name()), false, None, exists).to_string_lossy());
                }
                Some(Resolution::Replace) => replace = true,
            }
        }
        // A replaced file stays as it was until the new content is complete.
        let write_to = if replace { temp_sibling(&dest) } else { dest.clone() };
        match self.stream(from, &write_to) {
            Ok(()) => {}
            Err(e) => {
                let _ = write_to.remove_file();
                if !self.control.is_cancelled() {
                    self.outcome.error(&from.path(), e.to_string());
                }
                return false;
            }
        }
        if replace {
            if let Err(e) = dest.remove_file() {
                let _ = write_to.remove_file();
                return self.fail::<()>(&dest.path(), e.to_string()).is_some();
            }
            // The old file is gone: the new content under its temporary name is now the only copy, so it stays
            // when the rename fails, named in the error.
            if let Err(e) = write_to.rename(&dest) {
                let message = format!("{e} ({})", write_to.path().display());
                return self.fail::<()>(&dest.path(), message).is_some();
            }
        }
        dest.set_modified(meta.modified);
        true
    }

    fn resolve(&mut self, conflict: &Conflict) -> Option<Resolution> {
        if let Some(r) = self.for_all {
            return Some(r);
        }
        self.progress.set_phase(Phase::Conflict);
        let decision = self.conflicts.resolve(conflict);
        self.progress.set_phase(Phase::Running);
        let decision = decision?;
        if decision.for_all {
            self.for_all = Some(decision.resolution);
        }
        Some(decision.resolution)
    }

    /// The content of `from` into the new file `to`, with progress, pause and cancel.
    fn stream(&self, from: &Endpoint, to: &Endpoint) -> io::Result<()> {
        let mut input = from.open_read()?;
        let mut output = to.create()?;
        let mut buf = vec![0u8; CHUNK];
        loop {
            self.control.checkpoint()?;
            let n = match input.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            output.write_all(&buf[..n])?;
            self.progress.add_bytes(n as u64);
        }
        output.flush()?;
        output.finish()
    }

    /// The second half of a move: removes the items that arrived, folders once empty (skipped items stay).
    fn remove_copied(&mut self, source: &Endpoint, nodes: &[Node], copied: &[bool]) {
        for (node, _) in nodes.iter().zip(copied).rev().filter(|(_, c)| **c) {
            let item = at(source, &node.rel);
            let removed = if node.is_dir() { item.remove_dir() } else { item.remove_file() };
            if let Err(e) = removed
                && !node.is_dir()
            {
                self.outcome.error(&item.path(), e.to_string());
            }
        }
    }

    fn delete(&mut self, sources: &[Endpoint]) {
        self.progress.set_counting(true);
        let walked: Vec<_> = sources.iter().map(|s| self.walk(s)).collect();
        self.progress.set_counting(false);
        for (source, nodes) in sources.iter().zip(walked) {
            let Some(nodes) = nodes else { continue };
            let mut failed = false;
            for node in nodes.iter().rev() {
                if self.control.checkpoint().is_err() {
                    return;
                }
                let item = at(source, &node.rel);
                self.progress.set_current(&item.path());
                let removed = if node.is_dir() { item.remove_dir() } else { item.remove_file() };
                match removed {
                    // A folder whose items could not all go stays; its own error would only repeat theirs.
                    Err(_) if node.is_dir() && failed => {}
                    Err(e) => {
                        failed = true;
                        self.outcome.error(&item.path(), e.to_string());
                    }
                    Ok(()) => self.progress.add_bytes(if node.is_dir() { 0 } else { node.meta.size }),
                }
                self.progress.add_items(1);
            }
            if !failed {
                self.outcome.deleted.push(source.path());
            }
        }
    }
}

/// A free name next to `dest` for the file that replaces it.
fn temp_sibling(dest: &Endpoint) -> Endpoint {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!(".filemar-{:x}-{n:x}.part", std::process::id());
    dest.parent().map_or_else(|| dest.clone(), |folder| folder.join(&name))
}
