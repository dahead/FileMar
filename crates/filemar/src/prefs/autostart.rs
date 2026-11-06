//! "Start with the system": the state lives in the OS (registry run key, `~/.config/autostart`), not in the
//! settings file. It is read and changed on a worker; the check box shows the state once it is known.

use filemar_platform::Platform;
use std::sync::mpsc::{Receiver, Sender, channel};

pub struct Autostart {
    platform: &'static dyn Platform,
    ctx: egui::Context,
    /// `None` until the OS answered (or while a change is running).
    pub enabled: Option<bool>,
    pub error: Option<String>,
    tx: Sender<Result<bool, String>>,
    rx: Receiver<Result<bool, String>>,
}

impl Autostart {
    pub fn start(ctx: &egui::Context, platform: &'static dyn Platform) -> Self {
        let (tx, rx) = channel();
        let this = Self { platform, ctx: ctx.clone(), enabled: None, error: None, tx, rx };
        this.run(|p| Ok(p.autostart_enabled()));
        this
    }

    fn run(&self, job: impl FnOnce(&'static dyn Platform) -> Result<bool, String> + Send + 'static) {
        let (tx, ctx, platform) = (self.tx.clone(), self.ctx.clone(), self.platform);
        let spawned = std::thread::Builder::new().name("autostart".into()).spawn(move || {
            let _ = tx.send(job(platform));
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
                    self.run(|p| Ok(p.autostart_enabled()));
                }
            }
        }
    }

    /// Turns autostart on or off for the running executable.
    pub fn set(&mut self, on: bool) {
        self.enabled = None;
        self.run(move |p| {
            let exe = if on { Some(std::env::current_exe().map_err(|e| e.to_string())?) } else { None };
            p.set_autostart(exe.as_deref()).map_err(|e| e.to_string())?;
            Ok(p.autostart_enabled())
        });
    }
}
