//! Settings whose state lives in the OS, not in the settings file: "Start with the system" (registry run key,
//! `~/.config/autostart`) and "Open folders with filemar" (folder associations). Read and changed on a worker; the
//! check box shows the state once it is known.

use filemar_platform::Platform;
use std::io;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};

type Get = fn(&'static dyn Platform, &Path) -> bool;
type Set = fn(&'static dyn Platform, Option<&Path>) -> io::Result<()>;

pub struct OsSwitch {
    platform: &'static dyn Platform,
    ctx: egui::Context,
    get: Get,
    set: Set,
    /// `None` until the OS answered (or while a change is running).
    pub enabled: Option<bool>,
    pub error: Option<String>,
    tx: Sender<Result<bool, String>>,
    rx: Receiver<Result<bool, String>>,
}

/// "Start filemar when you sign in".
pub fn autostart(ctx: &egui::Context, platform: &'static dyn Platform) -> OsSwitch {
    OsSwitch::start(ctx, platform, |p, _| p.autostart_enabled(), |p, exe| p.set_autostart(exe))
}

/// "Open folders with filemar".
pub fn default_file_manager(ctx: &egui::Context, platform: &'static dyn Platform) -> OsSwitch {
    OsSwitch::start(ctx, platform, |p, exe| p.default_file_manager(exe), |p, exe| p.set_default_file_manager(exe))
}

impl OsSwitch {
    fn start(ctx: &egui::Context, platform: &'static dyn Platform, get: Get, set: Set) -> Self {
        let (tx, rx) = channel();
        let this = Self { platform, ctx: ctx.clone(), get, set, enabled: None, error: None, tx, rx };
        this.run(move |p, exe| Ok(get(p, exe)));
        this
    }

    fn run(&self, job: impl FnOnce(&'static dyn Platform, &Path) -> Result<bool, String> + Send + 'static) {
        let (tx, ctx, platform) = (self.tx.clone(), self.ctx.clone(), self.platform);
        let spawned = std::thread::Builder::new().name("os-setting".into()).spawn(move || {
            let result = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| job(platform, &exe));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        if let Err(e) = spawned {
            let _ = self.tx.send(Err(e.to_string()));
        }
    }

    pub fn poll(&mut self) {
        while let Ok(result) = self.rx.try_recv() {
            match result {
                Ok(enabled) => {
                    self.enabled = Some(enabled);
                    self.error = None;
                }
                Err(e) => {
                    self.error = Some(e);
                    let get = self.get;
                    self.run(move |p, exe| Ok(get(p, exe)));
                }
            }
        }
    }

    /// Turns the setting on or off for the running executable.
    pub fn set(&mut self, on: bool) {
        self.enabled = None;
        let (get, set) = (self.get, self.set);
        self.run(move |p, exe| {
            set(p, on.then_some(exe)).map_err(|e| e.to_string())?;
            Ok(get(p, exe))
        });
    }
}
