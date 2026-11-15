//! "Paste as link" and link drops: a symbolic link or a hard link to each source in a target folder. Links are
//! made with the source's name or a given one (a free variant when it is taken, e.g. pasting into the source's own
//! folder).
//! Hard links exist only for files on the same volume; folders get an error each.

use super::{JobResult, OpOutcome, Phase, Progress};
use crate::naming::unique_name;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    Symbolic,
    Hard,
}

/// What [`create_links`] did: the links made, and (name, message) for each source that failed.
#[derive(Debug, Default)]
pub struct LinkOutcome {
    pub created: Vec<PathBuf>,
    pub errors: Vec<(String, String)>,
}

/// Creates a link of `kind` to every source in `target`, named `names[i]` (the source's name where `names` has none);
/// `symlink(source, link)` makes a symbolic link (the platform layer). Absolute sources give absolute link targets, so
/// the links work from anywhere.
pub fn create_links(
    sources: &[PathBuf],
    target: &Path,
    names: &[String],
    kind: LinkKind,
    symlink: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> LinkOutcome {
    let mut out = LinkOutcome::default();
    for (i, source) in sources.iter().enumerate() {
        let own = source.file_name().map(|n| n.to_string_lossy().into_owned());
        let Some(name) = names.get(i).filter(|n| !n.is_empty()).cloned().or(own) else { continue };
        let is_dir = source.is_dir();
        let link = unique_name(target, &name, is_dir, "");
        let result = match kind {
            LinkKind::Symbolic => symlink(source, &link),
            LinkKind::Hard if is_dir => Err(io::Error::other(crate::i18n::t("Folders cannot be hard-linked"))),
            LinkKind::Hard => std::fs::hard_link(source, &link),
        };
        match result {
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
    kind: LinkKind,
    symlink: &dyn Fn(&Path, &Path) -> io::Result<()>,
    progress: &Progress,
) -> JobResult {
    progress.set_totals(0, sources.len() as u64);
    progress.set_phase(Phase::Running);
    progress.set_current(target);
    let links = create_links(sources, target, names, kind, symlink);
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
    fn hard_links_share_the_content() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("a.txt");
        std::fs::write(&source, "x").unwrap();
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let out = create_links(&[source], &sub, &[], LinkKind::Hard, &|_, _| unreachable!());
        assert_eq!(std::fs::read_to_string(sub.join("a.txt")).unwrap(), "x", "{out:?}");
    }

    #[test]
    fn folders_cannot_be_hard_linked() {
        let dir = tempfile::tempdir().unwrap();
        let out = create_links(&[dir.path().to_path_buf()], dir.path(), &[], LinkKind::Hard, &|_, _| unreachable!());
        assert_eq!(out.errors.len(), 1);
    }

    #[test]
    fn a_link_in_the_source_folder_gets_a_free_name() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("a.txt");
        std::fs::write(&source, "x").unwrap();
        let out = create_links(std::slice::from_ref(&source), dir.path(), &[], LinkKind::Symbolic, &|_, link| {
            std::fs::write(link, "link")
        });
        assert_ne!(out.created, vec![source.clone()]);
    }

    #[test]
    fn links_with_given_names_are_undoable() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("a.txt");
        std::fs::write(&source, "x").unwrap();
        let names = ["b.txt".to_owned()];
        let write = |_: &Path, link: &Path| std::fs::write(link, "link");
        let result = links_job(&[source], dir.path(), &names, LinkKind::Symbolic, &write, &Progress::default());
        let created = vec![dir.path().join("b.txt")];
        assert_eq!(result.undo, Some(crate::undo::UndoEntry::Created { paths: created }));
    }
}
