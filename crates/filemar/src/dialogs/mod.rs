//! Modal dialogs of a window: properties, batch rename, open with, tab sessions and questions.

pub mod batch_rename;
pub mod disk_usage;
pub mod group_name;
pub mod open_with;
pub mod properties;
mod props_details;
pub mod tab_sessions;

pub use batch_rename::{BatchRename, RenameOutcome};
pub use properties::Properties;

pub enum Dialog {
    Properties(Properties),
    Rename(BatchRename),
    ExtractTo(crate::app::ExtractTo),
    Settings(Box<crate::prefs::SettingsDialog>),
    OpenWith(open_with::OpenWith),
    TabSessions(tab_sessions::TabSessions),
    DiskUsage(Box<disk_usage::DiskUsage>),
    GroupName(group_name::GroupName),
    /// Opening this many files at once (more than a few) waits for this question.
    ConfirmOpen(usize),
    /// Closing these tabs at once waits for this question.
    ConfirmCloseTabs(Vec<u64>),
    /// Quitting while this many file operations run.
    ConfirmExit(usize),
}
