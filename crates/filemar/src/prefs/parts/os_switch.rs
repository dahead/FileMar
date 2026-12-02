//! Settings whose state lives in the OS, not in the settings file: "Start with the system" (registry run key,
//! `~/.config/autostart`) and "Open folders with filemar" (folder associations). Read and changed on a worker; the
//! check box shows the state once it is known.

use super::super::msg::Msg;
use futures::channel::mpsc::UnboundedSender;
use std::io;
use std::path::Path;

type Get = fn(&Path) -> bool;
type Set = fn(Option<&Path>) -> io::Result<()>;

pub(crate) struct OsSwitch {
    get: Get,
    set: Set,
    /// Wraps a worker's answer into the settings window's message.
    wrap: fn(Result<bool, String>) -> Msg,
    tx: UnboundedSender<Msg>,
    /// `None` until the OS answered (or while a change is running).
    enabled: Option<bool>,
    error: Option<String>,
    /// The last change failed and the state is being read again.
    failed: bool,
}

impl OsSwitch {
    /// "Start filemar when you sign in".
    pub(crate) fn autostart(tx: UnboundedSender<Msg>) -> Self {
        Self::start(
            tx,
            |_| filemar_platform::current().system().autostart_enabled(),
            |exe| filemar_platform::current().system().set_autostart(exe),
            Msg::Autostart,
        )
    }

    /// "Open folders with filemar".
    pub(crate) fn default_file_manager(tx: UnboundedSender<Msg>) -> Self {
        Self::start(
            tx,
            |exe| filemar_platform::current().system().default_file_manager(exe),
            |exe| filemar_platform::current().system().set_default_file_manager(exe),
            Msg::DefaultFm,
        )
    }

    fn start(tx: UnboundedSender<Msg>, get: Get, set: Set, wrap: fn(Result<bool, String>) -> Msg) -> Self {
        let this = OsSwitch { get, set, wrap, tx, enabled: None, error: None, failed: false };
        this.run(move |exe| Ok(get(exe)));
        this
    }

    /// The state, `None` until the OS answered (or while a change is running).
    pub(crate) fn enabled(&self) -> Option<bool> {
        self.enabled
    }

    /// Why the last change or read failed.
    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn run(&self, job: impl FnOnce(&Path) -> Result<bool, String> + Send + 'static) {
        let (tx, wrap) = (self.tx.clone(), self.wrap);
        filemar_ui_base::worker::spawn("os-setting", move || {
            let result = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| job(&exe));
            let _ = tx.unbounded_send(wrap(result));
        });
    }

    /// The worker's answer: the state, or an error (then the state is read again).
    pub(crate) fn answer(&mut self, result: Result<bool, String>) {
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
                self.run(move |exe| Ok(get(exe)));
            }
        }
    }

    /// Turns the setting on or off for the running executable.
    pub(crate) fn set(&mut self, on: bool) {
        self.enabled = None;
        self.error = None;
        self.failed = false;
        let (get, set) = (self.get, self.set);
        self.run(move |exe| {
            set(on.then_some(exe)).map_err(|e| e.to_string())?;
            Ok(get(exe))
        });
    }
}

/// The two settings kept by the OS.
pub(crate) struct OsSwitches {
    pub(crate) autostart: OsSwitch,
    pub(crate) default_fm: OsSwitch,
}

impl OsSwitches {
    /// Both switches, each reading its state on a worker that answers through `tx`.
    pub(crate) fn new(tx: &UnboundedSender<Msg>) -> Self {
        OsSwitches {
            autostart: OsSwitch::autostart(tx.clone()),
            default_fm: OsSwitch::default_file_manager(tx.clone()),
        }
    }
}
