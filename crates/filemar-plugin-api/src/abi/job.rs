//! Jobs (API 0.9): everything that takes long, with one vocabulary – progress, cancel, pause, resume, end.
//!
//! | A job is | It starts with | Progress | It ends with |
//! |---|---|---|---|
//! | a request of filemar ([`super::request`], [`super::file`]) | the request, which carries its number | [`super::FmHostApi::job_progress`] | the plugin's answer |
//! | work the plugin starts itself | [`super::FmHostApi::job_start`] | [`super::FmHostApi::job_progress`] | [`super::FmHostApi::job_end`] |
//! | a file operation the plugin asked for ([`super::ops`]) | its function (`op_copy`, …) | [`super::EVENT_JOB_PROGRESS`] | [`super::EVENT_JOB_ENDED`] |
//!
//! filemar shows the plugin's own work as a card (or in the status bar) and its file operations among the user's.
//! When the user cancels a job the plugin works on, or nobody waits for a request any more,
//! [`super::EVENT_JOB_CANCELLED`] says so – the plugin stops and, for its own work, calls `job_end`. The plugin
//! cancels a file operation it asked for with [`super::FmHostApi::job_cancel`]. [`super::EVENT_JOB_PAUSED`] and
//! [`super::EVENT_JOB_RESUMED`] come for jobs whose card offers Pause.
//!
//! Job numbers are unique among all jobs of a plugin, whoever started them, and never 0.

use super::FmStr;

/// [`FmJobStart::flags`]: the user can cancel the work (a Cancel button on its card, a ✕ in the status bar):
/// [`super::EVENT_JOB_CANCELLED`] follows.
pub const JOB_CANCELLABLE: u32 = 1 << 0;
/// The work shows as a slim bar with its text in the status bar of every window, next to the file operations'
/// progress, instead of as a card. Several at once show as "2 tasks" with a tooltip listing them.
pub const JOB_STATUS_BAR: u32 = 1 << 1;
/// All job flags this API version knows.
pub const JOB_ALL: u32 = JOB_CANCELLABLE | JOB_STATUS_BAR;

/// Work the plugin starts itself ([`super::FmHostApi::job_start`]).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmJobStart {
    pub size: usize,
    /// What the work is, in filemar's language (`"Searching for duplicates"`).
    pub title: FmStr,
    /// `JOB_*` flags.
    pub flags: u32,
}
