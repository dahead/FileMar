//! Link drops: a symbolic link to each source in a target folder. Links are made with the source's name or a given
//! one (a free variant when it is taken, e.g. dropping into the source's own folder).

use super::cause::IoFailure;
use super::op::{OpError, OpOutcome};
use super::progress::{Phase, Progress};
use crate::path::{NameShape, unique_name};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// What [`create_links`] did: the links made, and (name, error) for each source that failed.
#[derive(Debug, Default)]
pub(crate) struct LinkOutcome {
    pub created: Vec<PathBuf>,
    pub errors: Vec<(OsString, IoFailure)>,
}

/// Creates a symbolic link to every source in `target`, named `names[i]` (the source's name where `names` has none);
/// `symlink(source, link)` makes a symbolic link (the platform layer). Absolute sources give absolute link targets, so
/// the links work from anywhere.
pub(crate) fn create_links(
    sources: &[PathBuf],
    target: &Path,
    names: &[String],
    symlink: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> LinkOutcome {
    let mut out = LinkOutcome::default();
    for (i, source) in sources.iter().enumerate() {
        let given = names.get(i).filter(|n| !n.is_empty()).map(OsString::from);
        let Some(name) = given.or_else(|| source.file_name().map(ToOwned::to_owned)) else { continue };
        // The link takes its target's name, a folder's whole.
        let shape = if source.is_dir() { NameShape::Whole } else { NameShape::File };
        let link = unique_name(target, &name, shape, None);
        match symlink(source, &link) {
            Ok(()) => out.created.push(link),
            Err(e) => out.errors.push((name, e.into())),
        }
    }
    out
}

/// [`create_links`] as the work of a job; its outcome lists the links made (undone by moving them to the trash).
pub fn links_job(
    sources: &[PathBuf],
    target: &Path,
    names: &[String],
    symlink: &dyn Fn(&Path, &Path) -> io::Result<()>,
    progress: &Progress,
) -> OpOutcome {
    progress.set_totals(0, sources.len() as u64);
    progress.set_phase(Phase::Running);
    progress.set_current(target);
    let links = create_links(sources, target, names, symlink);
    progress.add_items(sources.len() as u64);
    let mut outcome = OpOutcome { created: links.created, ..Default::default() };
    for (name, error) in links.errors {
        outcome.errors.push(OpError::at(&target.join(name), error));
    }
    outcome
}
