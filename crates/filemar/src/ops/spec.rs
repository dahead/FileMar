//! What a file operation does ([`JobSpec`]), how it starts as a core job, and the texts of its card: the
//! title while it runs and when it is done, where it works, its icon, and which folders it changes.

use filemar_core::cloud::{SyncRemote, SyncRoute};
use filemar_core::job::{self, Job, JobResult};
use filemar_fs::archive::{self, ArchiveFile, CompressionLevel, FolderFormat};
use filemar_fs::control::Control;
use filemar_fs::listing::Hidden;
use filemar_fs::path::PathCase;
use filemar_fs::path::{ItemPath, LocalPath, Place};
use filemar_fs::transfer::JobKind;
use filemar_fs::transfer::Progress;
use filemar_fs::transfer::{self, NewLink, OpContext, OpKind, OpRequest, Removal, TransferMode, links_job};
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_platform::{PurgeScope, TrashId, TrashName};
use std::path::{Path, PathBuf};

/// One file operation.
#[derive(Clone, Debug)]
pub(crate) enum JobSpec {
    /// Copy, move, trash or delete; made by [`JobSpec::transfer`] and [`JobSpec::remove`].
    Op(OpRequest),
    /// A new archive `target` of `format`, compressed as `level` says.
    Compress { sources: Vec<LocalPath>, target: LocalPath, format: FolderFormat, level: CompressionLevel },
    /// The archives into `target`, or (`None`) each into a new folder next to it.
    Extract { archives: Vec<ArchiveFile>, target: Option<LocalPath> },
    /// Symbolic links in `target`.
    Links { links: Vec<NewLink>, target: LocalPath },
    /// Restores the trash items with these ids.
    Restore { ids: Vec<TrashId> },
    /// Deletes the trash items `scope` names for good (`names`: their original paths, for the card).
    Purge { scope: PurgeScope, names: Vec<PathBuf> },
    /// Runs the rsync sync pair `pair`: `run` is the run itself (the sync module's).
    Rsync { pair: filemar_core::cloud::SyncPair, run: JobBody },
    /// Compares `files` and the files below `folders` (fs's `compare`; hidden ones below the folders as `hidden`
    /// says); the result is set into `result` when it ends.
    Compare { files: Vec<LocalPath>, folders: Vec<LocalPath>, hidden: Hidden, result: crate::compared::SharedResult },
    /// Replaces duplicates with hard links to the files kept from their groups (fs's `compare::link`).
    HardLinks { pairs: Vec<filemar_fs::compare::LinkPair> },
    /// Reads a folder with everything below it ahead: thumbnails into the system's thumbnail cache, tagged items
    /// into the tag index (core's `folder_scan`).
    Scan(filemar_core::folder_scan::FolderScan),
    /// Searches below a folder for a list, which shows the hits (in the scans' lane, gone as soon as it ends).
    Search(SearchJob),
}

/// A search below a folder that a list started and shows the hits of ([`JobSpec::Search`]).
#[derive(Clone)]
pub(crate) struct SearchJob {
    /// The folder searched below.
    pub(crate) root: PathBuf,
    /// What is searched for, as the card names it: the typed text or the saved search's name.
    pub(crate) what: String,
    /// The list's control of the search: its Stop and the card's Cancel both end it.
    pub(crate) control: Control,
    pub(crate) run: SearchWork,
}

/// The search itself, run once on the job's thread with its control and progress. Dropped without running (the
/// job did not start), it drops what it sends the hits through, so the list sees the search end.
#[derive(Clone)]
pub(crate) struct SearchWork(std::sync::Arc<std::sync::Mutex<Option<Box<SearchRun>>>>);

/// What a [`SearchWork`] runs.
type SearchRun = dyn FnOnce(&Control, &Progress) + Send;

impl SearchWork {
    pub(crate) fn new(run: impl FnOnce(&Control, &Progress) + Send + 'static) -> Self {
        SearchWork(std::sync::Arc::new(std::sync::Mutex::new(Some(Box::new(run)))))
    }

    /// Runs the search, the first time only.
    fn run(&self, control: &Control, progress: &Progress) {
        let run = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        if let Some(run) = run {
            run(control, progress);
        }
    }
}

impl std::fmt::Debug for SearchJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SearchJob").field("root", &self.root).field("what", &self.what).finish_non_exhaustive()
    }
}

impl std::fmt::Debug for SearchWork {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SearchWork")
    }
}

/// The work of a job that another module defines (an rsync run), called once on the job's thread.
#[derive(Clone)]
pub(crate) struct JobBody(std::sync::Arc<JobWork>);

/// What a [`JobBody`] runs: the work with the job's control and progress.
type JobWork = dyn Fn(&Control, &Progress) -> JobResult + Send + Sync;

impl JobBody {
    pub(crate) fn new(work: impl Fn(&Control, &Progress) -> JobResult + Send + Sync + 'static) -> Self {
        JobBody(std::sync::Arc::new(work))
    }
}

impl std::fmt::Debug for JobBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JobBody")
    }
}

/// The texts of a task's card.
pub(crate) struct TaskText {
    pub(crate) running: String,
    pub(crate) done: String,
    pub(crate) detail: String,
    pub(crate) kind: JobKind,
    /// Folders the operation changes: lists showing them reload when it ends.
    pub(crate) folders: Vec<PathBuf>,
    /// A comparison's result (set when it ends).
    pub(crate) compare: Option<crate::compared::SharedResult>,
}

impl JobSpec {
    /// A copy or move of `sources` into `target`.
    pub(crate) fn transfer(mode: TransferMode, sources: Vec<ItemPath>, target: ItemPath) -> JobSpec {
        JobSpec::Op(OpRequest::Transfer { mode, sources, target })
    }

    /// A trash or delete of `sources`.
    pub(crate) fn remove(removal: Removal, sources: Vec<ItemPath>) -> JobSpec {
        JobSpec::Op(OpRequest::remove(removal, sources))
    }

    /// Nothing to do (no sources).
    pub(crate) fn is_empty(&self) -> bool {
        match self {
            JobSpec::Op(request) => request.sources().is_empty(),
            JobSpec::Compress { sources, .. } => sources.is_empty(),
            JobSpec::Links { links, .. } => links.is_empty(),
            JobSpec::Extract { archives, .. } => archives.is_empty(),
            JobSpec::Compare { files, folders, .. } => files.is_empty() && folders.is_empty(),
            JobSpec::Restore { ids } | JobSpec::Purge { scope: PurgeScope::Items(ids), .. } => ids.is_empty(),
            JobSpec::HardLinks { pairs } => pairs.is_empty(),
            JobSpec::Scan(scan) => scan.parts.is_empty(),
            JobSpec::Search(_) => false,
            JobSpec::Purge { scope: PurgeScope::All, .. } | JobSpec::Rsync { .. } => false,
        }
    }

    /// A source that a copy or move would put into itself (found by the paths, before anything starts).
    pub(crate) fn folder_into_itself(&self, case: PathCase) -> Option<&ItemPath> {
        match self {
            JobSpec::Op(OpRequest::Transfer { sources, target, .. }) => transfer::into_itself(sources, target, case),
            _ => None,
        }
    }

    /// What the job does (its icon, whether it waits for other jobs on its drives).
    pub(crate) fn kind(&self) -> JobKind {
        match self {
            JobSpec::Op(request) => JobKind::Op(request.kind()),
            JobSpec::Compress { .. } => JobKind::Pack,
            JobSpec::Extract { .. } => JobKind::Unpack,
            JobSpec::Purge { .. } => JobKind::EmptyTrash,
            JobSpec::Rsync { .. } => JobKind::Sync,
            JobSpec::Compare { .. } => JobKind::Compare,
            JobSpec::Links { .. } => JobKind::Links,
            JobSpec::Restore { .. } => JobKind::Restore,
            JobSpec::HardLinks { .. } => JobKind::HardLinks,
            JobSpec::Scan(_) => JobKind::Scan,
            JobSpec::Search(_) => JobKind::Search,
        }
    }

    /// The paths whose drives the job reads or writes.
    pub(crate) fn drive_paths(&self) -> Vec<PathBuf> {
        let mut paths = match self {
            JobSpec::Op(request) => request.sources().iter().map(ItemPath::to_path_buf).collect(),
            JobSpec::Compress { sources, .. } => sources.iter().map(|p| p.to_path_buf()).collect(),
            JobSpec::Links { links, .. } => links.iter().map(|l| l.source.clone()).collect(),
            JobSpec::Extract { archives, .. } => archives.iter().map(|a| a.path.to_path_buf()).collect(),
            JobSpec::Compare { files, folders, .. } => files.iter().chain(folders).map(|p| p.to_path_buf()).collect(),
            // The trash of the home folder's drive (other drives keep their own, emptied in the same pass).
            JobSpec::Purge { .. } => std::env::home_dir().into_iter().collect(),
            JobSpec::Rsync { pair, .. } => {
                let other = match &pair.remote {
                    Some(SyncRemote::Local(path)) => Some(path),
                    Some(SyncRemote::Ssh { .. } | SyncRemote::Daemon { .. }) | None => None,
                };
                pair.local.iter().chain(other).map(|p| p.to_path_buf()).collect()
            }
            JobSpec::Restore { .. } => Vec::new(),
            JobSpec::HardLinks { pairs } => pairs.iter().map(|p| p.duplicate.clone()).collect(),
            JobSpec::Scan(scan) => vec![scan.root.to_path_buf()],
            JobSpec::Search(search) => vec![search.root.clone()],
        };
        match self {
            JobSpec::Op(OpRequest::Transfer { target, .. }) => paths.push(target.to_path_buf()),
            JobSpec::Extract { target: Some(target), .. } => paths.push(target.to_path_buf()),
            JobSpec::Compress { target, .. } | JobSpec::Links { target, .. } => paths.push(target.to_path_buf()),
            _ => {}
        }
        paths
    }

    /// The local items to count while the job waits, so a small one can start at once (`None`: nothing to count
    /// here, e.g. a server is involved or the job has no sources).
    pub(crate) fn counted_paths(&self) -> Option<Vec<LocalPath>> {
        let local: Option<Vec<LocalPath>> = match self {
            JobSpec::Op(request) => request.sources().iter().map(|s| s.local().cloned()).collect(),
            JobSpec::Compress { sources, .. } => Some(sources.clone()),
            JobSpec::Extract { archives, .. } => Some(archives.iter().map(|a| a.path.clone()).collect()),
            JobSpec::Compare { files, folders, .. } => Some(files.iter().chain(folders).cloned().collect()),
            _ => return None,
        };
        local.filter(|l| !l.is_empty())
    }

    /// Starts the job on its own thread. `ctx` answers the conflicts of copies and moves.
    pub(crate) fn start(self, ctx: OpContext) -> std::io::Result<Job> {
        let platform = filemar_platform::current();
        let kind = self.kind();
        match self {
            JobSpec::Op(request) => job::start(request, ctx),
            JobSpec::Compress { sources, target, format, level } => {
                let files = ctx.files;
                let sources: Vec<PathBuf> = sources.iter().map(|p| p.to_path_buf()).collect();
                Job::spawn(kind, move |c, p| {
                    JobResult::created(archive::compress_job(&sources, &target, format, level, c, p, files.as_ref()))
                })
            }
            JobSpec::Extract { archives, target } => {
                let files = ctx.files;
                Job::spawn(kind, move |c, p| {
                    let target = target.as_ref().map(LocalPath::as_path);
                    JobResult::created(archive::extract_job(&archives, target, c, p, files.as_ref()))
                })
            }
            JobSpec::Links { links, target } => Job::spawn(kind, move |_, p| {
                let symlink = |source: &Path, link: &Path| {
                    crate::archive::require_local(link).and_then(|link| platform.items().create_symlink(source, &link))
                };
                JobResult::created(links_job(&links, &target, &symlink, p))
            }),
            JobSpec::Restore { ids } => Job::spawn(kind, move |c, p| super::trash_jobs::restore(&ids, c, p)),
            JobSpec::Purge { scope, .. } => Job::spawn(kind, move |c, p| super::trash_jobs::purge(&scope, c, p)),
            JobSpec::Rsync { run, .. } => Job::spawn(kind, move |c, p| (run.0)(c, p)),
            JobSpec::HardLinks { pairs } => {
                let (files, trash) = (ctx.files, ctx.trash);
                Job::spawn(kind, move |c, p| {
                    let (done, errors) = filemar_fs::compare::link(&pairs, files.as_ref(), trash.as_ref(), c, p);
                    let outcome = transfer::OpOutcome { errors, cancelled: c.is_cancelled(), ..Default::default() };
                    // Undo restores the duplicates from the trash.
                    let undo = (!done.is_empty()).then_some(filemar_core::undo::UndoEntry::Linked { pairs: done });
                    JobResult { outcome, undo }
                })
            }
            JobSpec::Scan(scan) => {
                let (reader, tags) = (platform.dir_reader(), platform.tags());
                Job::spawn(kind, move |c, p| {
                    // A broken file in a decoder costs its own thumbnail only, not the scan.
                    let thumbnail = |file: &LocalPath, size: filemar_core::folder_scan::ThumbSize| {
                        let make = || filemar_platform::current().icons().thumbnail(file, size.px());
                        drop(std::panic::catch_unwind(std::panic::AssertUnwindSafe(make)));
                    };
                    let tagged = |folder, tagged| {
                        crate::tag_index::send_from_worker(crate::tag_index::Msg::SyncFolder(folder, tagged));
                    };
                    let ports = filemar_core::folder_scan::ScanPorts {
                        reader: reader.as_ref(),
                        thumbnail: &thumbnail,
                        tags: tags.as_ref(),
                        tagged: &tagged,
                    };
                    JobResult { outcome: scan.run(&ports, c, p), undo: None }
                })
            }
            JobSpec::Search(search) => Job::spawn_under(kind, search.control, move |c, p| {
                p.set_phase(transfer::Phase::Running);
                search.run.run(c, p);
                JobResult::default()
            }),
            JobSpec::Compare { files, folders, hidden, result } => {
                let identity = ctx.files;
                let reader = platform.dir_reader();
                let files: Vec<PathBuf> = files.iter().map(|p| p.to_path_buf()).collect();
                let include_hidden = hidden == Hidden::Show;
                Job::spawn(kind, move |c, p| {
                    let search =
                        filemar_fs::compare::CompareSearch { files: &files, folders: &folders, include_hidden };
                    let compared =
                        filemar_fs::compare::compare_files(&search, reader.as_ref(), identity.as_ref(), c, p);
                    let outcome = transfer::OpOutcome {
                        errors: compared.errors.clone(),
                        cancelled: compared.cancelled,
                        ..Default::default()
                    };
                    let _ = result.set(compared);
                    JobResult { outcome, undo: None }
                })
            }
        }
    }

    /// The card's texts; `trash` is the platform's name of the trash.
    pub(crate) fn text(&self, trash: TrashName) -> TaskText {
        let (running, done, detail, folders) = match self {
            JobSpec::Op(request) => {
                let (kind, sources) = (request.kind(), request.sources());
                let paths: Vec<PathBuf> = sources.iter().map(ItemPath::to_path_buf).collect();
                let target = request.target().map(ItemPath::to_path_buf);
                let (running, done) = transfer_titles(kind, &paths, target.as_deref(), trash);
                let mut folders: Vec<PathBuf> = target.iter().cloned().collect();
                // A copy leaves its sources' folders as they are.
                if kind != OpKind::Copy {
                    folders.extend(sources.iter().filter_map(ItemPath::parent).map(|p| p.to_path_buf()));
                }
                // The trash has no watcher: a list showing it reads it again.
                if kind == OpKind::Trash {
                    folders.push(Place::Trash.to_path());
                }
                (running, done, detail(&paths, target.as_deref()), folders)
            }
            JobSpec::Compress { sources, target, .. } => {
                let sources: Vec<PathBuf> = sources.iter().map(|p| p.to_path_buf()).collect();
                let (what, name) = (what(&sources), file_name(target));
                let running = tf!("ops.compressing_into", what, name);
                let done = tf!("ops.compressed_into", what, name);
                (
                    running,
                    done,
                    detail(&sources, target.parent()),
                    target.parent().map(Path::to_path_buf).into_iter().collect(),
                )
            }
            JobSpec::Extract { archives, target } => {
                let paths: Vec<PathBuf> = archives.iter().map(|a| a.path.to_path_buf()).collect();
                let what = what(&paths);
                let folders = match target {
                    Some(target) => vec![target.to_path_buf()],
                    None => archives.iter().filter_map(|a| Some(a.path.folder()?.into_path_buf())).collect(),
                };
                let detail = detail(&paths, target.as_ref().map(LocalPath::as_path));
                (tf!("ops.extracting", what), tf!("ops.extracted", what), detail, folders)
            }
            JobSpec::Links { links, target } => {
                let sources: Vec<PathBuf> = links.iter().map(|l| l.source.clone()).collect();
                let (what, to) = (what(&sources), file_name(target));
                let running = tf!("ops.creating_links", what, to);
                let done = tf!("ops.created_links", what, to);
                (running, done, detail(&sources, Some(target)), vec![target.to_path_buf()])
            }
            JobSpec::HardLinks { pairs } => {
                let duplicates: Vec<PathBuf> = pairs.iter().map(|p| p.duplicate.clone()).collect();
                let what = what(&duplicates);
                let (running, done) = (tf!("compare.linking", what), tf!("compare.linked", what));
                let folders = duplicates.iter().filter_map(|d| d.parent().map(Path::to_path_buf)).collect();
                (running, done, detail(&duplicates, None), folders)
            }
            JobSpec::Restore { ids } => {
                let n = ids.len();
                let (running, done) = (tf!("ops.restoring_items", n), tf!("ops.restored_items", n));
                (running, done, String::new(), vec![Place::Trash.to_path()])
            }
            JobSpec::Purge { scope, names } => {
                let (running, done) = match scope {
                    PurgeScope::All => (tf!("ops.emptying", t(trash.label())), tf!("ops.emptied", t(trash.label()))),
                    PurgeScope::Items(_) => {
                        let what = what(names);
                        (tf!("ops.deleting", what), tf!("ops.deleted", what))
                    }
                };
                (running, done, String::new(), vec![Place::Trash.to_path()])
            }
            JobSpec::Rsync { pair, .. } => {
                let title = pair.title();
                let route = pair.route();
                let (from, to) = (SyncRoute::side(route.from.as_ref()), SyncRoute::side(route.to.as_ref()));
                // A download changes the local folder, an upload to another local folder that one: lists showing it
                // reload.
                let folders = match (pair.direction, &pair.remote) {
                    (filemar_core::cloud::Direction::Download, _) => {
                        pair.local.iter().map(|p| p.to_path_buf()).collect()
                    }
                    (filemar_core::cloud::Direction::Upload, Some(SyncRemote::Local(path))) => vec![path.to_path_buf()],
                    (filemar_core::cloud::Direction::Upload, _) => Vec::new(),
                };
                (tf!("cloud.syncing", title), tf!("cloud.synced", title), tf!("ops.from_to", from, to), folders)
            }
            JobSpec::Scan(scan) => {
                let what = what(&[scan.root.to_path_buf()]);
                let detail = tf!("ops.in_x", scan.root.as_path().display());
                (tf!("scan.scanning", what), tf!("scan.scanned", what), detail, Vec::new())
            }
            JobSpec::Search(search) => {
                let detail = tf!("ops.in_x", search.root.display());
                (tf!("find.job_searching", search.what), tf!("find.job_searched", search.what), detail, Vec::new())
            }
            JobSpec::Compare { files, folders, .. } if !folders.is_empty() => {
                let all: Vec<PathBuf> = folders.iter().chain(files).map(|p| p.to_path_buf()).collect();
                let what = what(&all);
                let (running, done) = (tf!("compare.searching_in", what), tf!("compare.searched_in", what));
                (running, done, detail(&all, None), Vec::new())
            }
            JobSpec::Compare { files, .. } => {
                let (running, done) = match &files[..] {
                    [a, b] => {
                        let (a, b) = (file_name(a), file_name(b));
                        (tf!("compare.comparing_two", a, b), tf!("compare.compared_two", a, b))
                    }
                    _ => {
                        let n = files.len();
                        (tf!("compare.comparing_files", n), tf!("compare.compared_files", n))
                    }
                };
                let files: Vec<PathBuf> = files.iter().map(|p| p.to_path_buf()).collect();
                (running, done, detail(&files, None), Vec::new())
            }
        };
        let mut unique: Vec<PathBuf> = Vec::with_capacity(folders.len());
        for folder in folders {
            if !unique.contains(&folder) {
                unique.push(folder);
            }
        }
        let compare = match self {
            JobSpec::Compare { result, .. } => Some(result.clone()),
            _ => None,
        };
        TaskText { running, done, detail, kind: self.kind(), folders: unique, compare }
    }
}

fn file_name(path: &Path) -> String {
    filemar_ui_base::format::path_title(path).into_owned()
}

/// "3 items" or "“name”".
fn what(sources: &[PathBuf]) -> String {
    match sources {
        [one] => format!("“{}”", file_name(one)),
        _ => tf!("common.x_items", sources.len()),
    }
}

fn transfer_titles(kind: OpKind, sources: &[PathBuf], target: Option<&Path>, trash: TrashName) -> (String, String) {
    let what = what(sources);
    let to = target.map(file_name).unwrap_or_default();
    match kind {
        OpKind::Copy => (tf!("ops.copying", what, to), tf!("ops.copied", what, to)),
        OpKind::Move => (tf!("ops.moving", what, to), tf!("ops.moved", what, to)),
        OpKind::Trash => {
            (tf!("ops.moving_trash", what, t(trash.label())), tf!("ops.moved_trash", what, t(trash.label())))
        }
        OpKind::Delete => (tf!("ops.deleting", what), tf!("ops.deleted", what)),
    }
}

/// "From C:\Users\me\Downloads to D:\Backup" (the first source's folder).
fn detail(sources: &[PathBuf], target: Option<&Path>) -> String {
    let from = sources.first().and_then(|s| s.parent()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    match target {
        Some(target) => tf!("ops.from_to", from, target.display()),
        None => tf!("ops.in_x", from),
    }
}
