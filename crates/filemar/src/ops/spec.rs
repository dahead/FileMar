//! What a file operation does ([`JobSpec`]), how it starts as a core job, and the texts of its card: the
//! title while it runs and when it is done, where it works, its icon, and which folders it changes.

use super::look::Icon;
use filemar_core::archive::{self, ArchiveFormat};
use filemar_core::file_ops::attrs::{AttrChange, set_attributes};
use filemar_core::file_ops::links::{LinkKind, links_job};
use filemar_core::file_ops::{self, ConflictPolicy, Job, OpContext, OpKind, OpRequest};
use filemar_core::i18n::t;
use filemar_core::paths::PathCase;
use filemar_core::tf;
use filemar_core::tr_mark;
use filemar_platform::Platform;
use std::path::{Path, PathBuf};

/// One file operation.
#[derive(Clone, Debug)]
pub enum JobSpec {
    /// Copy, move, trash or delete (`target`: the folder copy and move go to).
    Transfer { kind: OpKind, sources: Vec<PathBuf>, target: Option<PathBuf> },
    /// Copies of `(source, new full path)` pairs.
    CopyAs { pairs: Vec<(PathBuf, PathBuf)> },
    /// A new archive `target` of `format` (`level` 0–9, `None`: the default).
    Compress { sources: Vec<PathBuf>, target: PathBuf, format: ArchiveFormat, level: Option<u32> },
    /// The archives into `target`, or (`None`) each into a new folder next to it.
    Extract { archives: Vec<PathBuf>, target: Option<PathBuf> },
    /// A new folder or empty file `path`.
    NewItem { path: PathBuf, folder: bool },
    /// Links of `kind` to `sources` in `target`, named `names[i]` (empty: the sources' names). With `shell`, a
    /// symbolic link is the platform's link (a `.lnk` shortcut where it has them).
    Links { sources: Vec<PathBuf>, target: PathBuf, names: Vec<String>, kind: LinkKind, shell: bool },
    /// `(source, new name or path in its folder)` pairs, in any folders, as one undo step.
    RenameMany { pairs: Vec<(PathBuf, PathBuf)> },
    /// Changes the attributes and times of `paths`.
    Attributes { paths: Vec<PathBuf>, change: AttrChange },
    /// Restores the trash items with these ids (the platform's ids as text).
    Restore { ids: Vec<String> },
    /// Deletes everything in the trash for good.
    EmptyTrash,
}

/// The texts of a task's card.
pub struct TaskText {
    pub running: String,
    pub done: String,
    pub detail: String,
    pub icon: Icon,
    /// Folders the operation changes: lists showing them reload when it ends.
    pub folders: Vec<PathBuf>,
}

impl JobSpec {
    /// Nothing to do (no sources).
    pub fn is_empty(&self) -> bool {
        match self {
            JobSpec::Transfer { sources, .. }
            | JobSpec::Compress { sources, .. }
            | JobSpec::Links { sources, .. }
            | JobSpec::Attributes { paths: sources, .. } => sources.is_empty(),
            JobSpec::CopyAs { pairs } | JobSpec::RenameMany { pairs } => pairs.is_empty(),
            JobSpec::Extract { archives, .. } => archives.is_empty(),
            JobSpec::Restore { ids } => ids.is_empty(),
            JobSpec::NewItem { .. } | JobSpec::EmptyTrash => false,
        }
    }

    /// A source that a copy or move would put into itself (found by the paths, before anything starts).
    pub fn folder_into_itself(&self, case: PathCase) -> Option<&Path> {
        match self {
            JobSpec::Transfer { kind: OpKind::Copy | OpKind::Move, sources, target: Some(target) } => {
                file_ops::into_itself(sources, target, case)
            }
            JobSpec::CopyAs { pairs } => pairs
                .iter()
                .find(|(source, dest)| dest.parent().is_some_and(|folder| case.is_under(folder, source)))
                .map(|(source, _)| source.as_path()),
            _ => None,
        }
    }

    /// Starts the job on its own thread. `ctx` answers the conflicts of copies and moves after `conflict`.
    pub fn start(
        self,
        conflict: ConflictPolicy,
        ctx: OpContext,
        platform: &'static dyn Platform,
    ) -> std::io::Result<Job> {
        let case = ctx.case;
        match self {
            JobSpec::Transfer { kind, sources, target } => file_ops::start(OpRequest { kind, sources, target }, ctx),
            JobSpec::CopyAs { pairs } => file_ops::start_copy_as(pairs, ctx),
            JobSpec::Compress { sources, target, format, level } => {
                let files = ctx.files;
                Job::spawn("Compress", move |c, p| {
                    archive::compress_job(&sources, &target, format, level, c, p, files.as_ref())
                })
            }
            JobSpec::Extract { archives, target } => {
                let files = ctx.files;
                Job::spawn(tr_mark!("Extract"), move |c, p| {
                    archive::extract_job(&archives, target.as_deref(), c, p, files.as_ref())
                })
            }
            // A taken name fails, unless the policy keeps both.
            JobSpec::NewItem { path, folder } => {
                Job::spawn(tr_mark!("New"), move |_, p| file_ops::new_item_job(&path, folder, conflict, p))
            }
            JobSpec::Links { sources, target, names, kind, shell } => Job::spawn("Links", move |_, p| {
                let symlink = |source: &Path, link: &Path| {
                    if shell { platform.create_link(source, link) } else { platform.create_symlink(source, link) }
                };
                links_job(&sources, &target, &names, kind, &symlink, p)
            }),
            JobSpec::RenameMany { pairs } => {
                Job::spawn(tr_mark!("Rename"), move |_, p| filemar_core::rename::rename_many_job(&pairs, case, p))
            }
            JobSpec::Attributes { paths, change } => Job::spawn(tr_mark!("Attributes"), move |c, p| {
                set_attributes(&paths, &change, &*platform.attributes(), c, p)
            }),
            JobSpec::Restore { ids } => {
                Job::spawn(tr_mark!("Restore"), move |c, p| super::trash_jobs::restore(&ids, platform, c, p))
            }
            JobSpec::EmptyTrash => {
                Job::spawn(tr_mark!("Empty trash"), move |_, p| super::trash_jobs::empty(platform, p))
            }
        }
    }

    /// The card's texts; `trash` is the platform's name of the trash.
    pub fn text(&self, trash: &'static str) -> TaskText {
        let parent = |p: &PathBuf| p.parent().map(Path::to_path_buf);
        let (running, done, detail, folders) = match self {
            JobSpec::Transfer { kind, sources, target } => {
                let (running, done) = transfer_titles(*kind, sources, target.as_deref(), trash);
                let mut folders: Vec<PathBuf> = target.iter().cloned().collect();
                // A copy leaves its sources' folders as they are.
                if *kind != OpKind::Copy {
                    folders.extend(sources.iter().filter_map(parent));
                }
                (running, done, detail(sources, target.as_deref()), folders)
            }
            JobSpec::CopyAs { pairs } => {
                let sources: Vec<PathBuf> = pairs.iter().map(|(s, _)| s.clone()).collect();
                let target = pairs.first().and_then(|(_, d)| d.parent());
                let (running, done) = transfer_titles(OpKind::Copy, &sources, target, trash);
                (running, done, detail(&sources, target), pairs.iter().filter_map(|(_, d)| parent(d)).collect())
            }
            JobSpec::Compress { sources, target, .. } => {
                let (what, name) = (what(sources), file_name(target));
                let running = tf!("Compressing {} into “{}”", what, name);
                let done = tf!("Compressed {} into “{}”", what, name);
                (
                    running,
                    done,
                    detail(sources, target.parent()),
                    target.parent().map(Path::to_path_buf).into_iter().collect(),
                )
            }
            JobSpec::Extract { archives, target } => {
                let what = what(archives);
                let folders = match target {
                    Some(target) => vec![target.clone()],
                    None => archives.iter().filter_map(parent).collect(),
                };
                (tf!("Extracting {}", what), tf!("Extracted {}", what), detail(archives, target.as_deref()), folders)
            }
            JobSpec::NewItem { path, .. } => {
                let name = file_name(path);
                let (running, done) = (tf!("Creating “{}”", name), tf!("Created “{}”", name));
                (running, done, detail(std::slice::from_ref(path), None), parent(path).into_iter().collect())
            }
            JobSpec::Links { sources, target, .. } => {
                let (what, to) = (what(sources), file_name(target));
                let running = tf!("Creating links to {} in “{}”", what, to);
                let done = tf!("Created links to {} in “{}”", what, to);
                (running, done, detail(sources, Some(target)), vec![target.clone()])
            }
            JobSpec::RenameMany { pairs } => {
                let sources: Vec<PathBuf> = pairs.iter().map(|(s, _)| s.clone()).collect();
                let what = what(&sources);
                let folders = sources.iter().filter_map(parent).collect();
                (tf!("Renaming {}", what), tf!("Renamed {}", what), detail(&sources, None), folders)
            }
            JobSpec::Attributes { paths, .. } => {
                let what = what(paths);
                let running = tf!("Changing the attributes of {}", what);
                let done = tf!("Changed the attributes of {}", what);
                (running, done, detail(paths, None), paths.iter().filter_map(parent).collect())
            }
            JobSpec::Restore { ids } => {
                let n = ids.len();
                let (running, done) = (tf!("Restoring {} items", n), tf!("Restored {} items", n));
                (running, done, String::new(), vec![PathBuf::from(filemar_core::virtual_folder::TRASH)])
            }
            JobSpec::EmptyTrash => {
                let (running, done) = (tf!("Emptying the {}", t(trash)), tf!("Emptied the {}", t(trash)));
                (running, done, String::new(), vec![PathBuf::from(filemar_core::virtual_folder::TRASH)])
            }
        };
        let mut unique: Vec<PathBuf> = Vec::with_capacity(folders.len());
        for folder in folders {
            if !unique.contains(&folder) {
                unique.push(folder);
            }
        }
        let icon = match self {
            JobSpec::Transfer { kind: OpKind::Copy, .. } | JobSpec::CopyAs { .. } => Icon::Copy,
            JobSpec::Transfer { kind: OpKind::Move, .. } => Icon::Move,
            JobSpec::Transfer { kind: OpKind::Delete, .. } => Icon::Delete,
            JobSpec::Transfer { kind: OpKind::Trash, .. } | JobSpec::Restore { .. } | JobSpec::EmptyTrash => {
                Icon::Trash
            }
            _ => Icon::Other,
        };
        TaskText { running, done, detail, icon, folders: unique }
    }
}

/// The name of `path` in a card's texts; a plugin's node by its name ([`crate::plugins::vfs::address::name`]).
pub fn file_name(path: &Path) -> String {
    if let Some(name) = crate::plugins::vfs::address::name(path) {
        return name;
    }
    path.file_name().map_or_else(|| path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
}

/// The folder or container `path` as a card's detail shows it; a node by its address.
fn place(path: &Path) -> String {
    crate::plugins::vfs::address::display(path).unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// "3 items" or "“name”".
fn what(sources: &[PathBuf]) -> String {
    match sources {
        [one] => format!("“{}”", file_name(one)),
        _ => tf!("{} items", sources.len()),
    }
}

fn transfer_titles(kind: OpKind, sources: &[PathBuf], target: Option<&Path>, trash: &'static str) -> (String, String) {
    let what = what(sources);
    let to = target.map(file_name).unwrap_or_default();
    match kind {
        OpKind::Copy => (tf!("Copying {} to “{}”", what, to), tf!("Copied {} to “{}”", what, to)),
        OpKind::Move => (tf!("Moving {} to “{}”", what, to), tf!("Moved {} to “{}”", what, to)),
        OpKind::Trash => (tf!("Moving {} to the {}", what, t(trash)), tf!("Moved {} to the {}", what, t(trash))),
        OpKind::Delete => (tf!("Deleting {}", what), tf!("Deleted {}", what)),
    }
}

/// "From C:\Users\me\Downloads to D:\Backup" (the first source's folder).
fn detail(sources: &[PathBuf], target: Option<&Path>) -> String {
    let parent = |s: &PathBuf| match filemar_core::virtual_folder::vfs_level(s) {
        Some(_) => crate::plugins::vfs::facts::container(s),
        None => s.parent().map(Path::to_path_buf),
    };
    let from = sources.first().and_then(parent).map(|p| place(&p)).unwrap_or_default();
    match target {
        Some(target) => tf!("From {} to {}", from, place(target)),
        None => tf!("In {}", from),
    }
}
