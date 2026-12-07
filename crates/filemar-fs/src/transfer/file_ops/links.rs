//! Link drops: a symbolic link to each source in a target folder. Links are made with the source's name or a given
//! one (a free variant when it is taken, e.g. dropping into the source's own folder).

use super::op::{OpError, OpOutcome};
use super::progress::{Phase, Progress};
use crate::path::{FileName, NameShape, unique_name};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// The name a new link gets (a free variant of it when it is taken).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkName {
    /// The name of the item it links to.
    SameAsSource,
    Named(FileName),
}

/// A symbolic link to make: to `source`, named `name`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewLink {
    pub source: PathBuf,
    pub name: LinkName,
}

/// Creates a symbolic link for every one of `links` in `target`; `symlink(source, link)` makes a symbolic link (the
/// platform layer). Absolute sources give absolute link targets, so the links work from anywhere. The outcome lists
/// the links made, an error by the link's path for each that failed.
fn create_links(links: &[NewLink], target: &Path, symlink: &dyn Fn(&Path, &Path) -> io::Result<()>) -> OpOutcome {
    let mut outcome = OpOutcome::default();
    for NewLink { source, name } in links {
        let name: OsString = match name {
            LinkName::Named(name) => name.as_str().into(),
            LinkName::SameAsSource => match source.file_name() {
                Some(name) => name.to_owned(),
                None => continue,
            },
        };
        // The link takes its target's name, a folder's whole.
        let shape = if source.is_dir() { NameShape::Whole } else { NameShape::File };
        let link = unique_name(target, &name, shape, None);
        match symlink(source, &link) {
            Ok(()) => outcome.created.push(link),
            Err(e) => outcome.errors.push(OpError::new(target.join(name), e)),
        }
    }
    outcome
}

/// [`create_links`] as the work of a job; its outcome lists the links made (undone by moving them to the trash).
pub fn links_job(
    links: &[NewLink],
    target: &Path,
    symlink: &dyn Fn(&Path, &Path) -> io::Result<()>,
    progress: &Progress,
) -> OpOutcome {
    progress.set_totals(0, links.len() as u64);
    progress.set_phase(Phase::Running);
    progress.set_current(target);
    let outcome = create_links(links, target, symlink);
    progress.add_items(links.len() as u64);
    outcome
}
