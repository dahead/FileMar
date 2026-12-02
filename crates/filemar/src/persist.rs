//! Saves settings and the session on background threads (never on the UI thread). Several quick changes in a row
//! (clicking through themes, dragging a window) are written once: the thread only writes the newest state it has
//! received.

use filemar_core::session::Session;
use filemar_core::settings::Settings;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};

pub(crate) struct Saver<T> {
    tx: Option<Sender<T>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl<T: Send + 'static> Saver<T> {
    fn new(name: &str, dir: PathBuf, save: fn(&T, &Path) -> std::io::Result<()>) -> Self {
        let (tx, rx) = channel::<T>();
        let what = name.to_owned();
        let spawned = filemar_ui_base::worker::service(format!("save-{name}"), move || {
            while let Ok(mut value) = rx.recv() {
                while let Ok(newer) = rx.try_recv() {
                    value = newer;
                }
                if let Err(e) = save(&value, &dir) {
                    // The user goes on working with settings that are gone at the next start: say so.
                    let text = match what.as_str() {
                        "settings" => filemar_i18n::tf!("app.settings_cannot_saved", e),
                        _ => filemar_i18n::tf!("app.open_tabs_windows_cannot", e),
                    };
                    filemar_ui_base::notice::error(text);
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

pub(crate) fn settings_saver(dir: PathBuf) -> Saver<Settings> {
    Saver::new("settings", dir, Settings::save)
}

pub(crate) fn session_saver(dir: PathBuf) -> Saver<Session> {
    Saver::new("session", dir, Session::save)
}
