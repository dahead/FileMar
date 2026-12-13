//! Saves settings and the session on background threads (never on the UI thread). Several quick changes in a row
//! (dragging a window) are written once: the thread only writes the newest state it has received.
//!
//! The settings file is shared by every filemar process (single instance off): its thread ([`SettingsFile`])
//! joins what another process wrote with this process's changes before it writes, and reads the file again when
//! asked, so no process writes back an old copy of another one's settings.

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

/// What the UI asks of the settings file's thread.
enum SettingsRequest {
    /// Write `mine`, joined with what another process wrote since the file held `base`.
    Save { base: Box<Settings>, mine: Box<Settings> },
    /// Read the file again if it changed since this process last wrote or read it.
    Look,
}

/// What the settings file's thread tells the UI, in the order it happened.
pub(crate) enum SettingsNews {
    /// `mine` was written as `now` (with the settings another process wrote joined in).
    Written { mine: Box<Settings>, now: Box<Settings> },
    /// Another process wrote the file: it holds these settings now.
    Changed(Box<Settings>),
}

/// The thread that reads and writes `settings.toml`, one request after another.
pub(crate) struct SettingsFile {
    tx: Option<Sender<SettingsRequest>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl SettingsFile {
    /// Starts the thread for the file in `dir`; `news` hears what it wrote and what another process wrote.
    pub(crate) fn new(dir: ConfigDir, case: PathCase, news: UnboundedSender<SettingsNews>) -> Self {
        let (tx, rx) = channel::<SettingsRequest>();
        let spawned = filemar_ui_base::worker::service("save-settings", move || {
            let path = dir.file(StoredFile::Settings);
            // The file as this process last wrote or read it; unknown at first, so the first look reads it.
            let mut known: Option<FileStamp> = None;
            while let Ok(request) = rx.recv() {
                match request {
                    SettingsRequest::Save { base, mine } => {
                        let now = match Settings::reread(&dir, case) {
                            Some(theirs) => Settings::joined(&base, &mine, &theirs, case),
                            None => (*mine).clone(),
                        };
                        if let Err(e) = now.save(&dir) {
                            filemar_ui_base::notice::error(filemar_i18n::tf!("app.settings_cannot_saved", e));
                            continue;
                        }
                        known = FileStamp::read(&path).ok();
                        let _ = news.unbounded_send(SettingsNews::Written { mine, now: Box::new(now) });
                    }
                    SettingsRequest::Look => {
                        let stamp = FileStamp::read(&path).ok();
                        if stamp == known {
                            continue;
                        }
                        known = stamp;
                        if let Some(theirs) = Settings::reread(&dir, case) {
                            let _ = news.unbounded_send(SettingsNews::Changed(Box::new(theirs)));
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

    /// Writes `mine`; `base`: the file as this process last saw it.
    pub(crate) fn save(&self, base: Settings, mine: Settings) {
        self.send(SettingsRequest::Save { base: Box::new(base), mine: Box::new(mine) });
    }

    /// Reads the file again if another process wrote it.
    pub(crate) fn look(&self) {
        self.send(SettingsRequest::Look);
    }

    fn send(&self, request: SettingsRequest) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(request);
        }
    }

    /// Writes what is still waiting and stops the thread (at exit).
    pub(crate) fn finish(&mut self) {
        self.tx = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
