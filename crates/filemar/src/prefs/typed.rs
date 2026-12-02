//! Changes typed into the settings window's fields wait for a pause in typing (or the window closing) and are then
//! applied together: each application saves and redraws every window, so not once per keystroke.

use filemar_core::settings::Settings;
use gpui::Task;

/// A change of the settings waiting to be applied.
pub(crate) type SettingsChange = Box<dyn FnOnce(&mut Settings)>;

/// How long typing in a settings field pauses before the change is applied.
pub(crate) const TYPING_PAUSE: std::time::Duration = std::time::Duration::from_millis(300);

/// The typed changes waiting for the pause, and the pause's task.
#[derive(Default)]
pub(crate) struct TypedEdits {
    changes: Vec<SettingsChange>,
    flush: Option<Task<()>>,
}

impl TypedEdits {
    /// Adds a change; `flush` is the new pause (the one before is dropped, so the pause starts again).
    pub(crate) fn push(&mut self, change: SettingsChange, flush: Task<()>) {
        self.changes.push(change);
        self.flush = Some(flush);
    }

    /// The waiting changes, in the order typed; the pause ends.
    pub(crate) fn take(&mut self) -> Vec<SettingsChange> {
        self.flush = None;
        std::mem::take(&mut self.changes)
    }

    /// Forgets the waiting changes (the settings were replaced).
    pub(crate) fn clear(&mut self) {
        self.changes.clear();
        self.flush = None;
    }
}
