//! Scanning a folder ahead ([`FolderScan`]): a job the user starts before browsing, which walks a folder with
//! everything below it and has made what a list would otherwise make only when it shows a file – the thumbnails
//! ([`ScanParts::thumbnails`], at one [`ThumbSize`]) – and tells the tag index which items carry tags
//! ([`ScanParts::tags`]). Nothing is kept here: the thumbnails go where the system keeps thumbnails, the tags to the
//! tag index, both through the ports the caller hands in ([`ScanPorts`]).
//!
//! The walk stays in the root's file system (what is mounted below it is not entered), follows no links to folders
//! except where the platform says so, and never reads a file that lies only in the cloud. Hidden items are left out
//! unless the scan asks for them; the tags are read from every entry all the same, because the index takes a
//! folder's tagged items as a whole.

use crate::tags::{ItemTags, TagStore};
use filemar_fs::control::{Cancelled, Control};
use filemar_fs::listing::{Attr, DirReader, Hidden, ItemMeta, Volumes};
use filemar_fs::path::{FileName, LocalPath};
use filemar_fs::transfer::{OpError, OpOutcome, Phase, Progress};
use filemar_i18n::tr_mark;
use std::ffi::OsString;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Threads that make the thumbnails of one scan.
const THUMB_THREADS: usize = 2;

/// The size thumbnails are made at ahead: the longest edge in pixels, one of the sizes thumbnail caches keep. A
/// larger thumbnail also serves smaller icons, a smaller one never larger ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThumbSize {
    Px128,
    Px256,
    Px512,
    Px1024,
}

impl ThumbSize {
    /// Every size, the smallest first.
    pub const ALL: [ThumbSize; 4] = [ThumbSize::Px128, ThumbSize::Px256, ThumbSize::Px512, ThumbSize::Px1024];

    pub fn px(self) -> u32 {
        match self {
            ThumbSize::Px128 => 128,
            ThumbSize::Px256 => 256,
            ThumbSize::Px512 => 512,
            ThumbSize::Px1024 => 1024,
        }
    }

    /// The size's name, a message id.
    pub fn label(self) -> &'static str {
        match self {
            ThumbSize::Px128 => tr_mark!("scan.px128"),
            ThumbSize::Px256 => tr_mark!("scan.px256"),
            ThumbSize::Px512 => tr_mark!("scan.px512"),
            ThumbSize::Px1024 => tr_mark!("scan.px1024"),
        }
    }

    /// The smallest size that serves icons of `px` pixels, else the largest.
    pub fn for_px(px: u32) -> ThumbSize {
        ThumbSize::ALL.into_iter().find(|size| size.px() >= px).unwrap_or(ThumbSize::Px1024)
    }
}

impl filemar_i18n::Choice for ThumbSize {
    const ALL: &'static [ThumbSize] = &ThumbSize::ALL;

    fn label(self) -> &'static str {
        ThumbSize::label(self)
    }
}

/// What a scan reads ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanParts {
    /// The thumbnails of the files, at this size (`None`: none).
    pub thumbnails: Option<ThumbSize>,
    /// Which items carry tags, for the tag index.
    pub tags: bool,
}

impl ScanParts {
    /// Whether there is anything to read.
    pub fn is_empty(self) -> bool {
        self.thumbnails.is_none() && !self.tags
    }
}

/// One scan: the folder it starts at, what it reads, and whether hidden items take part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderScan {
    pub root: LocalPath,
    pub parts: ScanParts,
    pub hidden: Hidden,
}

/// What a scan works through, borrowed from whoever runs it.
pub struct ScanPorts<'a> {
    pub reader: &'a dyn DirReader,
    /// Makes the thumbnail of a file at a size and keeps it where the system keeps thumbnails; a file without a
    /// picture is no error. Called from several threads.
    pub thumbnail: &'a (dyn Fn(&LocalPath, ThumbSize) + Sync),
    pub tags: &'a dyn TagStore,
    /// Takes the tagged items of a folder that was read in full: the tag index.
    pub tagged: &'a dyn Fn(LocalPath, Vec<(FileName, ItemTags)>),
}

/// An entry of a folder being scanned.
struct Entry {
    name: OsString,
    meta: ItemMeta,
}

/// What the walk found of one folder.
enum FolderRead<'a> {
    Entries(&'a [Entry]),
    /// The folder could not be read; the walk goes on with the others.
    Unreadable(std::io::Error),
}

impl FolderScan {
    /// Runs the scan on the calling thread (its thumbnails on threads of its own): first counts what there is to
    /// do, so the progress has a total, then does it folder by folder. Pausing and cancelling go through `control`.
    /// A folder that cannot be read is an error of the outcome; the scan goes on with the others.
    pub fn run(&self, ports: &ScanPorts<'_>, control: &Control, progress: &Progress) -> OpOutcome {
        let mut outcome = OpOutcome::default();
        let volumes = ports.reader.volumes(&self.root);
        let mut total = 0u64;
        let counted = self.walk(ports.reader, &volumes, control, &mut |_, read| {
            total += 1;
            if let FolderRead::Entries(entries) = read {
                total += self.pictured(entries).count() as u64;
            }
            Ok(())
        });
        if counted.is_ok() {
            progress.set_totals(0, total);
            progress.set_phase(Phase::Running);
            let mut errors = Vec::new();
            let done = self.walk(ports.reader, &volumes, control, &mut |folder, read| {
                progress.set_current(folder.as_path());
                let entries = match read {
                    FolderRead::Entries(entries) => entries,
                    // Nothing is known of it: the tag index keeps what it knew.
                    FolderRead::Unreadable(e) => {
                        errors.push(OpError::new(folder.to_path_buf(), e));
                        progress.add_items(1);
                        return Ok(());
                    }
                };
                if self.parts.tags {
                    self.read_tags(folder, entries, ports);
                }
                if let Some(size) = self.parts.thumbnails {
                    self.make_thumbnails(folder, entries, size, ports, control, progress)?;
                }
                progress.add_items(1);
                Ok(())
            });
            outcome.errors = errors;
            outcome.cancelled = done.is_err();
        } else {
            outcome.cancelled = true;
        }
        outcome
    }

    /// The entries of a folder that get a thumbnail: the files whose content is here, without the hidden ones
    /// unless the scan takes them.
    fn pictured<'e>(&self, entries: &'e [Entry]) -> impl Iterator<Item = &'e Entry> {
        let files = entries.iter().filter(|e| e.meta.is_readable_file() && self.takes(e));
        files.filter(|_| self.parts.thumbnails.is_some())
    }

    /// Whether the scan works on `entry` at all (hidden items only when asked for).
    fn takes(&self, entry: &Entry) -> bool {
        self.hidden == Hidden::Show || !entry.meta.attrs.has(Attr::Hidden)
    }

    /// Calls `visit` for the root and every folder below it the scan enters, with what was read of it, parents
    /// before their subfolders.
    fn walk(
        &self,
        reader: &dyn DirReader,
        volumes: &Volumes,
        control: &Control,
        visit: &mut dyn FnMut(&LocalPath, FolderRead<'_>) -> Result<(), Cancelled>,
    ) -> Result<(), Cancelled> {
        let mut folders = vec![self.root.clone()];
        while let Some(folder) = folders.pop() {
            control.checkpoint()?;
            let mut entries: Vec<Entry> = Vec::new();
            let mut take = |name: &std::ffi::OsStr, meta| entries.push(Entry { name: name.to_owned(), meta });
            let read = reader.read_dir_until(&folder, &mut take, control);
            // A read that was stopped is no error of the folder.
            control.checkpoint()?;
            if let Err(e) = read {
                visit(&folder, FolderRead::Unreadable(e))?;
                continue;
            }
            visit(&folder, FolderRead::Entries(&entries))?;
            let below = entries.iter().filter(|e| e.meta.kind.is_folder() && self.takes(e));
            let below = below.map(|e| (folder.join(&e.name), e.meta.attrs));
            let below: Vec<LocalPath> =
                below.filter(|(path, attrs)| volumes.enters(reader, path, *attrs)).map(|(path, _)| path).collect();
            // Pushed in reverse, so the folders are taken in the order they were read.
            folders.extend(below.into_iter().rev());
        }
        Ok(())
    }

    /// Reads the tags of every entry of `folder` and hands the tagged ones to the tag index. If one entry's tags
    /// cannot be read (a file system without them, a file that may not be opened), the index keeps what it knows of
    /// the folder: it takes a folder's tagged items as a whole, and a partial answer would drop the others.
    fn read_tags(&self, folder: &LocalPath, entries: &[Entry], ports: &ScanPorts<'_>) {
        let mut tagged = Vec::new();
        for entry in entries {
            let Ok(tags) = ports.tags.read(&folder.join(&entry.name)) else { return };
            if !tags.is_empty()
                && let Some(name) = entry.name.to_str().and_then(FileName::new)
            {
                tagged.push((name, tags));
            }
        }
        (ports.tagged)(folder.clone(), tagged);
    }

    /// Has the thumbnails of the files of `folder` made, on up to [`THUMB_THREADS`] threads that end with the
    /// folder; each file counts as one item done.
    fn make_thumbnails(
        &self,
        folder: &LocalPath,
        entries: &[Entry],
        size: ThumbSize,
        ports: &ScanPorts<'_>,
        control: &Control,
        progress: &Progress,
    ) -> Result<(), Cancelled> {
        let files: Vec<LocalPath> = self.pictured(entries).map(|e| folder.join(&e.name)).collect();
        let next = AtomicUsize::new(0);
        let thumbnail = ports.thumbnail;
        let work = || {
            while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                if control.checkpoint().is_err() {
                    return;
                }
                progress.set_current(file.as_path());
                thumbnail(file, size);
                progress.add_items(1);
            }
        };
        // One file needs no second thread, and most folders of a drive hold no pictures at all.
        let threads = THUMB_THREADS.min(files.len());
        if threads <= 1 {
            work();
        } else {
            std::thread::scope(|scope| {
                for n in 1..threads {
                    let thread = std::thread::Builder::new().name(format!("filemar scan-{n}"));
                    let spawned = thread.spawn_scoped(scope, work);
                    // Without the thread the calling one makes its share too.
                    drop(spawned);
                }
                work();
            });
        }
        control.checkpoint()
    }
}
