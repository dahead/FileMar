//! The streaming half of [`super::bridge`]: one file or node copied chunk by chunk into a real file or a node,
//! with pause and cancel between chunks, the times carried over, and the sources' removal in a move.
//!
//! A real file is written under a temporary name and takes its place when it is complete, so a failed or
//! cancelled copy leaves the old file (or none) as it was; a node written anew is given up by its plugin the
//! same way (`WRITE_DISCARD`). A copy that resumes appends to what the target holds.

use super::OpOutcome;
use super::bridge::{Bridge, Dest, Item};
use super::copy::temp_sibling;
use super::nodes::{NodeError, NodeMeta, NodeRead, Times, is_node};
use super::remove::remove_tree;
use super::scan::is_link;
use crate::i18n::t;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Bytes read from a real file per chunk.
const CHUNK: usize = 1 << 20;

/// How a file or node is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum How {
    /// Nothing is there yet.
    New,
    /// Over what is there.
    Replace,
    /// On from this offset, keeping what is there before it.
    Resume(u64),
}

/// A real file read in chunks.
struct LocalRead(File);

impl NodeRead for LocalRead {
    fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, NodeError> {
        let mut buf = vec![0; CHUNK];
        let mut filled = 0;
        while filled < buf.len() {
            match self.0.read(&mut buf[filled..]) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(failed(e)),
            }
        }
        buf.truncate(filled);
        Ok((filled > 0).then_some(buf))
    }
}

fn failed(e: io::Error) -> NodeError {
    NodeError::Failed(e.to_string())
}

fn system_time(secs: Option<i64>) -> Option<SystemTime> {
    let secs = u64::try_from(secs?).ok()?;
    UNIX_EPOCH.checked_add(Duration::from_secs(secs))
}

impl Bridge<'_> {
    /// Copies the file or node `item` as `name` into `dest`; true when it arrived.
    pub(super) fn copy_leaf(&mut self, item: &Item, dest: &mut Dest, name: &str, how: How) -> bool {
        let offset = if let How::Resume(at) = how { at } else { 0 };
        let source = match self.open_source(item, offset) {
            Ok(source) => source,
            Err(e) => {
                self.done(super::scan::Totals { bytes: item.length().unwrap_or(0), items: 1 });
                self.fail(item, e);
                return false;
            }
        };
        self.progress.add_bytes(offset);
        let times = item.times();
        let result = match dest {
            Dest::Local(folder) => self.write_file(source, &folder.join(name), how, times),
            Dest::Node { takes, .. } if !takes.written => {
                Err(NodeError::Failed(t("Items cannot be written to this folder.").to_owned()))
            }
            Dest::Node { path, .. } => self.write_node(source, path, name, how, times),
        };
        if let Err(e) = result {
            self.fail(item, e);
            return false;
        }
        self.progress.add_items(1);
        if let Dest::Node { path, takes, .. } = dest {
            let child = path.to_str().map(|p| crate::chain::child(p, name)).unwrap_or_default();
            let (label, id, length) = (name.to_owned(), name.to_owned(), item.length());
            let meta = NodeMeta {
                path: child.into(),
                label,
                id,
                readable: true,
                can_seek: takes.seek,
                length,
                times,
                ..NodeMeta::default()
            };
            dest.add(meta);
        }
        true
    }

    fn open_source(&self, item: &Item, offset: u64) -> Result<Box<dyn NodeRead>, NodeError> {
        match item {
            Item::Local { meta, .. } if is_link(meta) => {
                Err(NodeError::Failed(t("Link (symlink/junction) – skipped").to_owned()))
            }
            Item::Local { meta, .. } if !meta.is_file() => {
                Err(NodeError::Failed(t("Special file (pipe, socket or device) – skipped").to_owned()))
            }
            Item::Local { path, .. } => {
                let mut file = File::open(path).map_err(failed)?;
                if offset > 0 {
                    file.seek(SeekFrom::Start(offset)).map_err(failed)?;
                }
                Ok(Box::new(LocalRead(file)))
            }
            Item::Node { meta, .. } if !meta.readable => {
                Err(NodeError::Failed(t("This item holds nothing that can be copied.").to_owned()))
            }
            Item::Node { meta, .. } => self.ctx.nodes.read(meta, offset, self.control),
        }
    }

    /// Hands every chunk of `source` to `write` until its end; stops between chunks while paused or cancelled.
    fn pump(
        &self,
        source: &mut dyn NodeRead,
        mut write: impl FnMut(&[u8]) -> Result<(), NodeError>,
    ) -> Result<(), NodeError> {
        loop {
            self.control.checkpoint().map_err(|_| NodeError::Stopped)?;
            match source.next_chunk()? {
                None => return Ok(()),
                Some(bytes) => {
                    write(&bytes)?;
                    self.progress.add_bytes(bytes.len() as u64);
                }
            }
        }
    }

    fn write_file(
        &mut self,
        mut source: Box<dyn NodeRead>,
        dest: &Path,
        how: How,
        times: Times,
    ) -> Result<(), NodeError> {
        let resume = matches!(how, How::Resume(_));
        let target = if resume { dest.to_path_buf() } else { temp_sibling(dest) };
        let opened = if resume {
            OpenOptions::new().append(true).open(&target)
        } else {
            OpenOptions::new().write(true).create_new(true).open(&target)
        };
        let mut file = opened.map_err(failed)?;
        let pumped = self.pump(&mut *source, |bytes| file.write_all(bytes).map_err(failed));
        let flushed = pumped.and_then(|()| file.flush().map_err(failed));
        drop(file);
        if !resume {
            if let Err(e) = flushed {
                let _ = fs::remove_file(&target);
                return Err(e);
            }
            if let (How::Replace, Ok(old)) = (how, dest.symlink_metadata()) {
                self.ctx.files.unlock(dest, &old);
            }
            if let Err(e) = fs::rename(&target, dest) {
                let _ = fs::remove_file(&target);
                return Err(failed(e));
            }
        } else {
            flushed?;
        }
        self.set_local_times(dest, times);
        Ok(())
    }

    fn write_node(
        &mut self,
        mut source: Box<dyn NodeRead>,
        container: &Path,
        name: &str,
        how: How,
        times: Times,
    ) -> Result<(), NodeError> {
        let resume_at = if let How::Resume(at) = how { Some(at) } else { None };
        let mut writer = self.ctx.nodes.write(container, name, resume_at, self.control)?;
        // An error drops the writer before its end: the plugin gives the node up.
        self.pump(&mut *source, |bytes| writer.write_chunk(bytes))?;
        writer.finish(times)
    }

    /// Gives the real item `path` the times of the node it is a copy of.
    pub(super) fn set_local_times(&self, path: &Path, times: Times) {
        let (modified, created) = (system_time(times.changed), system_time(times.created));
        if modified.is_some() || created.is_some() {
            self.ctx.files.set_times(path, modified, created);
        }
    }

    /// After a move: removes the sources `paths` (real items one by one, nodes in one request) and reports those
    /// that stay.
    pub(super) fn remove_sources(&mut self, paths: &[PathBuf]) {
        let (nodes, local): (Vec<PathBuf>, Vec<PathBuf>) = paths.iter().cloned().partition(|p| is_node(p));
        for path in &local {
            let mut errors = OpOutcome::default();
            if !remove_tree(path, &*self.ctx.files, self.control, None, &mut errors) {
                let detail = errors.errors.first().map_or_else(String::new, |e| e.message.clone());
                self.outcome.error(path, crate::tf!("Copied, but source not deleted: {}", detail));
            }
        }
        if nodes.is_empty() {
            return;
        }
        if let Err(NodeError::Failed(detail)) = self.ctx.nodes.delete(&nodes, self.control) {
            for path in &nodes {
                self.outcome.error(path, crate::tf!("Copied, but source not deleted: {}", detail));
            }
        }
    }
}
