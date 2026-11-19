//! Settings whose state lives in the OS, not in the settings file: "Start with the system" (registry run key,
//! `~/.config/autostart`) and "Open folders with filemar" (folder associations). Read and changed on a worker; the
//! check box shows the state once it is known.

use super::Msg;
use filemar_platform::Platform;
use futures::channel::mpsc::UnboundedSender;
use std::io;
use std::path::Path;

type Get = fn(&'static dyn Platform, &Path) -> bool;
type Set = fn(&'static dyn Platform, Option<&Path>) -> io::Result<()>;

pub struct OsSwitch {
    platform: &'static dyn Platform,
    get: Get,
    set: Set,
    /// Wraps a worker's answer into the settings window's message.
    wrap: fn(Result<bool, String>) -> Msg,
    tx: UnboundedSender<Msg>,
    /// `None` until the OS answered (or while a change is running).
    pub enabled: Option<bool>,
    pub error: Option<String>,
    /// The last change failed and the state is being read again.
    failed: bool,
}

impl OsSwitch {
    /// "Start filemar when you sign in".
    pub fn autostart(platform: &'static dyn Platform, tx: UnboundedSender<Msg>) -> Self {
        Self::start(platform, tx, |p, _| p.autostart_enabled(), |p, exe| p.set_autostart(exe), Msg::Autostart)
    }

    /// "Open folders with filemar".
    pub fn default_file_manager(platform: &'static dyn Platform, tx: UnboundedSender<Msg>) -> Self {
        Self::start(
            platform,
            tx,
            |p, exe| p.default_file_manager(exe),
            |p, exe| p.set_default_file_manager(exe),
            Msg::DefaultFm,
        )
    }

    fn start(
        platform: &'static dyn Platform,
        tx: UnboundedSender<Msg>,
        get: Get,
        set: Set,
        wrap: fn(Result<bool, String>) -> Msg,
    ) -> Self {
        let this = OsSwitch { platform, get, set, wrap, tx, enabled: None, error: None, failed: false };
        this.run(move |p, exe| Ok(get(p, exe)));
        this
    }

    fn run(&self, job: impl FnOnce(&'static dyn Platform, &Path) -> Result<bool, String> + Send + 'static) {
        let (tx, platform, wrap) = (self.tx.clone(), self.platform, self.wrap);
        crate::dialogs::spawn_worker("os-setting", move || {
            let result = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| job(platform, &exe));
            let _ = tx.unbounded_send(wrap(result));
        });
    }

    /// The worker's answer: the state, or an error (then the state is read again).
    pub fn answer(&mut self, result: Result<bool, String>) {
        match result {
            Ok(enabled) => {
                self.enabled = Some(enabled);
                // The state read again after a failure: the reason stays until the next try.
                if !std::mem::take(&mut self.failed) {
                    self.error = None;
                }
            }
            // After a failed change the state is read again; a failed read is not repeated (it would fail the same
            // way, in a loop: the program's own path not found).
            Err(e) if self.failed => self.error = Some(e),
            Err(e) => {
                self.error = Some(e);
                self.failed = true;
                let get = self.get;
                self.run(move |p, exe| Ok(get(p, exe)));
            }
        }
    }

    /// Turns the setting on or off for the running executable.
    pub fn set(&mut self, on: bool) {
        self.enabled = None;
        self.error = None;
        self.failed = false;
        let (get, set) = (self.get, self.set);
        self.run(move |p, exe| {
            set(p, on.then_some(exe)).map_err(|e| e.to_string())?;
            Ok(get(p, exe))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reason of a failed change was cleared a moment later by the state that is read again, so the check box
    /// only snapped back.
    #[test]
    fn the_reason_of_a_failure_stays_until_the_next_try() {
        let (tx, _rx) = futures::channel::mpsc::unbounded();
        // Only reads the state of the system (the workers' answers go nowhere).
        let mut switch = OsSwitch::autostart(filemar_platform::current(), tx);
        switch.answer(Err("no permission".into()));
        switch.answer(Ok(false)); // the state read again
        assert_eq!((switch.enabled, switch.error.as_deref()), (Some(false), Some("no permission")));
        switch.answer(Ok(false));
        assert_eq!(switch.error, None, "a later, plain answer clears it");
    }
}
