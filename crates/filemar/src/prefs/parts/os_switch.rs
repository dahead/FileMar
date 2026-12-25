//! Settings whose state lives in the OS, not in the settings file: "Start with the system" (registry run key,
//! `~/.config/autostart`) and "Use filemar as default file manager (OS-wide)" (folder associations). Read and changed
//! on a worker; the check box shows the state once it is known.

use super::super::msg::Msg;
use futures::channel::mpsc::UnboundedSender;
use std::io;
use std::path::Path;

/// A setting kept by the OS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OsSetting {
    /// "Start filemar when you sign in".
    Autostart,
    /// "Use filemar as default file manager (OS-wide)".
    DefaultFileManager,
}

impl OsSetting {
    /// Whether the setting is on for the executable `exe`.
    fn read(self, exe: &Path) -> bool {
        let system = filemar_platform::current().system();
        match self {
            OsSetting::Autostart => system.autostart_enabled(),
            OsSetting::DefaultFileManager => system.default_file_manager(exe),
        }
    }

    /// Turns the setting on for `exe`, or off with `None`.
    fn write(self, exe: Option<&Path>) -> io::Result<()> {
        let system = filemar_platform::current().system();
        match self {
            OsSetting::Autostart => system.set_autostart(exe),
            OsSetting::DefaultFileManager => system.set_default_file_manager(exe),
        }
    }
}

/// What is known of a setting kept by the OS.
#[derive(Debug)]
enum OsSwitchState {
    /// Read for the first time.
    Reading,
    Known(bool),
    /// Being turned on or off.
    Changing,
    /// The last change or read failed; the state read since then, if any. After a failed change the state is read
    /// again once; the reason stays until the next try.
    Failed {
        known: Option<bool>,
        error: io::Error,
    },
}

pub(crate) struct OsSwitch {
    setting: OsSetting,
    tx: UnboundedSender<Msg>,
    state: OsSwitchState,
}

impl OsSwitch {
    fn start(setting: OsSetting, tx: UnboundedSender<Msg>) -> Self {
        let this = OsSwitch { setting, tx, state: OsSwitchState::Reading };
        this.run(move |exe| Ok(setting.read(exe)));
        this
    }

    /// The state, `None` until the OS answered (or while a change is running).
    pub(crate) fn enabled(&self) -> Option<bool> {
        match &self.state {
            OsSwitchState::Known(on) => Some(*on),
            OsSwitchState::Failed { known, .. } => *known,
            OsSwitchState::Reading | OsSwitchState::Changing => None,
        }
    }

    /// Why the last change or read failed.
    pub(crate) fn error(&self) -> Option<&io::Error> {
        match &self.state {
            OsSwitchState::Failed { error, .. } => Some(error),
            _ => None,
        }
    }

    fn run(&self, job: impl FnOnce(&Path) -> io::Result<bool> + Send + 'static) {
        let (tx, setting) = (self.tx.clone(), self.setting);
        filemar_ui_base::worker::spawn("os-setting", move || {
            let result = std::env::current_exe().and_then(|exe| job(&exe));
            let _ = tx.unbounded_send(Msg::Os(setting, result));
        });
    }

    /// The worker's answer: the state, or an error (then the state is read again, once).
    fn answer(&mut self, result: io::Result<bool>) {
        let state = std::mem::replace(&mut self.state, OsSwitchState::Reading);
        self.state = match (state, result) {
            // The state read again after a failure: the reason stays.
            (OsSwitchState::Failed { error, .. }, Ok(on)) => OsSwitchState::Failed { known: Some(on), error },
            // A failed read again is not repeated (it would fail the same way, in a loop: the program's own path
            // not found).
            (OsSwitchState::Failed { .. }, Err(error)) => OsSwitchState::Failed { known: None, error },
            (_, Ok(on)) => OsSwitchState::Known(on),
            (_, Err(error)) => {
                let setting = self.setting;
                self.run(move |exe| Ok(setting.read(exe)));
                OsSwitchState::Failed { known: None, error }
            }
        };
    }

    /// Turns the setting on or off for the running executable.
    pub(crate) fn set(&mut self, on: bool) {
        self.state = OsSwitchState::Changing;
        let setting = self.setting;
        self.run(move |exe| {
            setting.write(on.then_some(exe))?;
            Ok(setting.read(exe))
        });
    }
}

/// The two settings kept by the OS.
pub(crate) struct OsSwitches {
    autostart: OsSwitch,
    default_fm: OsSwitch,
}

impl OsSwitches {
    /// Both switches, each reading its state on a worker that answers through `tx`.
    pub(crate) fn new(tx: &UnboundedSender<Msg>) -> Self {
        OsSwitches {
            autostart: OsSwitch::start(OsSetting::Autostart, tx.clone()),
            default_fm: OsSwitch::start(OsSetting::DefaultFileManager, tx.clone()),
        }
    }

    /// The switch of `setting`.
    pub(crate) fn get(&self, setting: OsSetting) -> &OsSwitch {
        match setting {
            OsSetting::Autostart => &self.autostart,
            OsSetting::DefaultFileManager => &self.default_fm,
        }
    }

    pub(crate) fn get_mut(&mut self, setting: OsSetting) -> &mut OsSwitch {
        match setting {
            OsSetting::Autostart => &mut self.autostart,
            OsSetting::DefaultFileManager => &mut self.default_fm,
        }
    }

    /// A worker's answer for `setting`.
    pub(crate) fn answer(&mut self, setting: OsSetting, result: io::Result<bool>) {
        self.get_mut(setting).answer(result);
    }
}
