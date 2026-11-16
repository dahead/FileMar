//! Link drops: a symbolic link to each source in a target folder. Links are made with the source's name or a given
//! one (a free variant when it is taken, e.g. dropping into the source's own folder).

use super::{JobResult, OpOutcome, Phase, Progress};
use crate::naming::unique_name;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// What [`create_links`] did: the links made, and (name, message) for each source that failed.
#[derive(Debug, Default)]
pub struct LinkOutcome {
    pub created: Vec<PathBuf>,
    pub errors: Vec<(OsString, String)>,
}

/// Creates a symbolic link to every source in `target`, named `names[i]` (the source's name where `names` has none);
/// `symlink(source, link)` makes a symbolic link (the platform layer). Absolute sources give absolute link targets, so
/// the links work from anywhere.
pub fn create_links(
    sources: &[PathBuf],
    target: &Path,
    names: &[String],
    symlink: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> LinkOutcome {
    let mut out = LinkOutcome::default();
    for (i, source) in sources.iter().enumerate() {
        let given = names.get(i).filter(|n| !n.is_empty()).map(OsString::from);
        let Some(name) = given.or_else(|| source.file_name().map(ToOwned::to_owned)) else { continue };
        let is_dir = source.is_dir();
        let link = unique_name(target, &name, is_dir, "");
        match symlink(source, &link) {
            Ok(()) => out.created.push(link),
            Err(e) => out.errors.push((name, e.to_string())),
        }
    }
    out
}

/// [`create_links`] as the work of a job; the links are undone by moving them to the trash.
pub fn links_job(
    sources: &[PathBuf],
    target: &Path,
    names: &[String],
    symlink: &dyn Fn(&Path, &Path) -> io::Result<()>,
    progress: &Progress,
) -> JobResult {
    progress.set_totals(0, sources.len() as u64);
    progress.set_phase(Phase::Running);
    progress.set_current(target);
    let links = create_links(sources, target, names, symlink);
    progress.add_items(sources.len() as u64);
    let mut outcome = OpOutcome { created: links.created, ..Default::default() };
    for (name, message) in links.errors {
        outcome.error(&target.join(name), message);
    }
    JobResult::created(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_in_the_source_folder_gets_a_free_name() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("a.txt");
        std::fs::write(&source, "x").unwrap();
        let out = create_links(std::slice::from_ref(&source), dir.path(), &[], &|_, link| std::fs::write(link, "link"));
        assert_ne!(out.created, vec![source.clone()]);
    }

    #[test]
    fn links_with_given_names_are_undoable() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("a.txt");
        std::fs::write(&source, "x").unwrap();
        let names = ["b.txt".to_owned()];
        let write = |_: &Path, link: &Path| std::fs::write(link, "link");
        let result = links_job(&[source], dir.path(), &names, &write, &Progress::default());
        let created = vec![dir.path().join("b.txt")];
        assert_eq!(result.undo, Some(crate::undo::UndoEntry::Created { paths: created }));
    }
}
