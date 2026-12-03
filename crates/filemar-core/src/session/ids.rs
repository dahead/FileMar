//! The ids of windows and tab groups: unique across runs, kept in the session and sent between processes. Each is
//! its own type so a group id cannot be passed where a window id is meant; on disk both are 32 hex digits.

filemar_fs::uid_type!(
    /// A window's id in the session.
    pub WindowId
);

filemar_fs::uid_type!(
    /// A tab group's id, unique across all windows.
    pub GroupId
);
