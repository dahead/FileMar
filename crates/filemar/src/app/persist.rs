//! Saves the settings on a background thread (never on the UI thread). Several quick changes in a row (e.g.
//! clicking through themes) are written once: the thread only writes the newest state it has received.

use filemar_core::settings::Settings;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};

pub struct SettingsSaver {
    tx: Option<Sender<Settings>>,
}

impl SettingsSaver {
    pub fn new(config_dir: PathBuf) -> Self {
        let (tx, rx) = channel::<Settings>();
        let spawned = std::thread::Builder::new().name("save-settings".into()).spawn(move || {
            while let Ok(mut settings) = rx.recv() {
                while let Ok(newer) = rx.try_recv() {
                    settings = newer;
                }
                if let Err(e) = settings.save(&config_dir) {
                    eprintln!("cannot save the settings: {e}");
                }
            }
        });
        Self { tx: spawned.is_ok().then_some(tx) }
    }

    pub fn save(&self, settings: &Settings) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(settings.clone());
        }
    }
}
