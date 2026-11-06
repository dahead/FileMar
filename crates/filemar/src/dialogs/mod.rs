//! Modal dialogs of a window: properties and batch rename.

pub mod batch_rename;
pub mod open_with;
pub mod properties;

pub use batch_rename::{BatchRename, RenameOutcome};
pub use properties::Properties;

pub enum Dialog {
    Properties(Properties),
    Rename(BatchRename),
    ExtractTo(crate::app::ExtractTo),
    Settings(Box<crate::prefs::SettingsDialog>),
    OpenWith(open_with::OpenWith),
    /// Opening this many files at once (more than a few) waits for this question.
    ConfirmOpen(usize),
    /// Quitting while this many file operations run.
    ConfirmExit(usize),
}
