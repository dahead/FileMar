//! Saves settings and the session on background threads (never on the UI thread). Several quick changes in a row
//! (clicking through themes, dragging a window) are written once: the thread only writes the newest state it has
//! received.

use filemar_core::session::Session;
use filemar_core::settings::Settings;
use filemar_core::store::{ConfigDir, StoredFile};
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

impl Saved for Settings {
    const FILE: StoredFile = StoredFile::Settings;

    fn save(&self, dir: &ConfigDir) -> io::Result<()> {
        Settings::save(self, dir)
    }

    fn cannot_save(e: &io::Error) -> String {
        filemar_i18n::tf!("app.settings_cannot_saved", e)
    }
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
