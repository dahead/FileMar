//! Saves settings and the session on background threads (never on the UI thread). Several quick changes in a row
//! (dragging a window) are written once: the thread only writes the newest state it has received.
//!
//! A file every filemar process writes (the settings; single instance off) has a thread that joins what another
//! process wrote with this process's changes before it writes, and reads the file again when asked
//! ([`SharedFile`]), so no process writes back an old copy of what another one changed. [`SharedRecord`] is the UI's
//! side of it.

use filemar_core::session::Session;
use filemar_core::settings::Settings;
use filemar_core::store::{ConfigDir, StoredFile};
use filemar_fs::path::PathCase;
use filemar_fs::stamp::FileStamp;
use futures::channel::mpsc::UnboundedSender;
use std::io;
use std::sync::mpsc::{Sender, channel};

/// A record the app writes to its file in the config folder while it runs.
pub(crate) trait Saved: Send + 'static {
    /// The file it is kept in.
    const FILE: StoredFile;

    fn save(&self, dir: &ConfigDir) -> io::Result<()>;

    /// What the user is told when it could not be written: they go on working with a state that is gone at the
    /// next start.
    fn cannot_save(e: &io::Error) -> String;
}

impl Saved for Session {
    const FILE: StoredFile = StoredFile::Session;

    fn save(&self, dir: &ConfigDir) -> io::Result<()> {
        Session::save(self, dir)
    }

    fn cannot_save(e: &io::Error) -> String {
        filemar_i18n::tf!("app.open_tabs_windows_cannot", e)
    }
}

pub(crate) struct Saver<T> {
    tx: Option<Sender<T>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl<T: Saved> Saver<T> {
    /// Starts the thread that writes `T`'s file in `dir`.
    pub(crate) fn new(dir: ConfigDir) -> Self {
        let (tx, rx) = channel::<T>();
        let spawned = filemar_ui_base::worker::service(format!("save-{}", T::FILE.log_name()), move || {
            while let Ok(mut value) = rx.recv() {
                while let Ok(newer) = rx.try_recv() {
                    value = newer;
                }
                if let Err(e) = value.save(&dir) {
                    filemar_ui_base::notice::error(T::cannot_save(&e));
                }
            }
        });
        match spawned {
            Ok(thread) => Self { tx: Some(tx), thread: Some(thread) },
            Err(_) => Self { tx: None, thread: None },
        }
    }

    pub(crate) fn send(&self, value: T) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(value);
        }
    }

    /// Writes nothing any more: another filemar process owns the file (single instance off).
    pub(crate) fn disable(&mut self) {
        self.tx = None;
    }

    /// Writes what is still waiting and stops the thread (at exit).
    pub(crate) fn finish(&mut self) {
        self.tx = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A record every filemar process changes and writes to one file.
pub(crate) trait Shared: Saved + Clone + PartialEq {
    /// The file as it is now; `None` when it is missing or cannot be read (this process's record is written as it is
    /// then). Blocking.
    fn reread(dir: &ConfigDir, case: PathCase) -> Option<Self>;

    /// `mine` (this process's record) joined with `theirs` (the file as another process wrote it): what this process
    /// changed since `base` (the file as it last saw it) as it has it, everything else as the file has it.
    fn joined(base: &Self, mine: &Self, theirs: &Self, case: PathCase) -> Self;
}

impl Saved for Settings {
    const FILE: StoredFile = StoredFile::Settings;

    fn save(&self, dir: &ConfigDir) -> io::Result<()> {
        Settings::save(self, dir)
    }

    fn cannot_save(e: &io::Error) -> String {
        filemar_i18n::tf!("app.settings_cannot_saved", e)
    }
}

impl Shared for Settings {
    fn reread(dir: &ConfigDir, case: PathCase) -> Option<Self> {
        Settings::reread(dir, case)
    }

    fn joined(base: &Self, mine: &Self, theirs: &Self, case: PathCase) -> Self {
        Settings::joined(base, mine, theirs, case)
    }
}

/// What the UI asks of a shared file's thread.
enum FileRequest<T> {
    /// Write `mine`, joined with what another process wrote since the file held `base`.
    Save { base: Box<T>, mine: Box<T> },
    /// Read the file again if it changed since this process last wrote or read it.
    Look,
}

/// What a shared file's thread tells the UI, in the order it happened.
pub(crate) enum FileNews<T> {
    /// `mine` was written as `now` (with what another process wrote joined in).
    Written { mine: Box<T>, now: Box<T> },
    /// Another process wrote the file: it holds this now.
    Changed(Box<T>),
}

/// The thread that reads and writes `T`'s file, one request after another.
struct SharedFile<T> {
    tx: Option<Sender<FileRequest<T>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl<T: Shared> SharedFile<T> {
    /// Starts the thread for the file in `dir`; `news` hears what it wrote and what another process wrote.
    fn new(dir: ConfigDir, case: PathCase, news: UnboundedSender<FileNews<T>>) -> Self {
        let (tx, rx) = channel::<FileRequest<T>>();
        let spawned = filemar_ui_base::worker::service(format!("save-{}", T::FILE.log_name()), move || {
            let path = dir.file(T::FILE);
            // The file as this process last wrote or read it; unknown at first, so the first look reads it.
            let mut known: Option<FileStamp> = None;
            while let Ok(request) = rx.recv() {
                match request {
                    FileRequest::Save { base, mine } => {
                        let now = match T::reread(&dir, case) {
                            Some(theirs) => T::joined(&base, &mine, &theirs, case),
                            None => (*mine).clone(),
                        };
                        if let Err(e) = now.save(&dir) {
                            filemar_ui_base::notice::error(T::cannot_save(&e));
                            continue;
                        }
                        known = FileStamp::read(&path).ok();
                        let _ = news.unbounded_send(FileNews::Written { mine, now: Box::new(now) });
                    }
                    FileRequest::Look => {
                        let stamp = FileStamp::read(&path).ok();
                        if stamp == known {
                            continue;
                        }
                        known = stamp;
                        if let Some(theirs) = T::reread(&dir, case) {
                            let _ = news.unbounded_send(FileNews::Changed(Box::new(theirs)));
                        }
                    }
                }
            }
        });
        match spawned {
            Ok(thread) => Self { tx: Some(tx), thread: Some(thread) },
            Err(_) => Self { tx: None, thread: None },
        }
    }

    fn send(&self, request: FileRequest<T>) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(request);
        }
    }

    /// Writes what is still waiting and stops the thread (at exit).
    fn finish(&mut self) {
        self.tx = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// This process's copy of a record every filemar process changes, and its way to the file.
pub(crate) struct SharedRecord<T> {
    record: T,
    /// The file's record as this process last saw it (read at the start, written, or read after another process wrote
    /// it): what the record has as here is what this process did not change.
    on_disk: T,
    file: SharedFile<T>,
    /// The record changed since it was last handed to the file's thread.
    unsaved: bool,
}

impl<T: Shared> SharedRecord<T> {
    /// `record` with the thread for its file in `dir`; `on_disk`: the record as read from the file. `news` hears what
    /// is for [`Self::hear`].
    pub(crate) fn new(
        record: T,
        on_disk: T,
        dir: ConfigDir,
        case: PathCase,
        news: UnboundedSender<FileNews<T>>,
    ) -> Self {
        Self { record, on_disk, file: SharedFile::new(dir, case, news), unsaved: false }
    }

    pub(crate) fn get(&self) -> &T {
        &self.record
    }

    /// The record, to change it ([`Self::mark_changed`] when it was).
    pub(crate) fn get_mut(&mut self) -> &mut T {
        &mut self.record
    }

    /// The record changed; returns whether the caller has to schedule [`Self::save`] (it is not scheduled yet).
    pub(crate) fn mark_changed(&mut self) -> bool {
        !std::mem::replace(&mut self.unsaved, true)
    }

    /// Reads the file again if another process wrote it.
    pub(crate) fn look(&self) {
        self.file.send(FileRequest::Look);
    }

    /// Takes in what the file holds now: what this process changed since it last saw the file stays as it is, the
    /// rest follows the file. Returns whether the record changed.
    pub(crate) fn hear(&mut self, news: FileNews<T>, case: PathCase) -> bool {
        let (base, now) = match news {
            // What was written is the base: changes made since then stay.
            FileNews::Written { mine, now } => (*mine, *now),
            FileNews::Changed(theirs) => (self.on_disk.clone(), *theirs),
        };
        let joined = T::joined(&base, &self.record, &now, case);
        self.on_disk = now;
        let changed = joined != self.record;
        if changed {
            self.record = joined;
        }
        changed
    }

    /// Hands the record to the file's thread if it changed (the scheduled save, or what is pending at the exit).
    pub(crate) fn save(&mut self) {
        if std::mem::take(&mut self.unsaved) {
            let (base, mine) = (Box::new(self.on_disk.clone()), Box::new(self.record.clone()));
            self.file.send(FileRequest::Save { base, mine });
        }
    }

    /// Writes what is pending and stops the file's thread (at exit).
    pub(crate) fn finish(&mut self) {
        self.save();
        self.file.finish();
    }
}
