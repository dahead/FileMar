//! Operations a plugin started: who hears their progress and end, and which items `OPF_SELECT` selects.

use super::task::Task;
use filemar_core::file_ops::{OpOutcome, Phase};
use filemar_core::undo::UndoEntry;
use filemar_plugin_api::abi::{RESULT_CANCELLED, RESULT_FAILED, RESULT_OK};
use filemar_plugin_host::client::{Event, ListRef};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// `EVENT_OPERATION_PROGRESS` is sent at most this often per operation.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

/// The plugin that started an operation.
#[derive(Clone, Debug)]
pub struct PluginOwner {
    pub plugin: String,
    /// The plugin's id of the operation.
    pub id: u64,
    /// `OPF_SELECT`: the list the results are selected in when the operation is done.
    pub select: Option<ListRef>,
}

/// How a plugin's operation ended.
pub struct PluginResult {
    pub owner: PluginOwner,
    /// `RESULT_*`.
    pub result: u32,
    /// The errors, one "path: message" per line.
    pub text: String,
    /// What the operation made (new, moved, renamed or changed items), for `OPF_SELECT`.
    pub paths: Vec<PathBuf>,
}

impl PluginResult {
    /// A result for an operation that could not start.
    pub fn failed(owner: PluginOwner, text: String) -> Self {
        PluginResult { owner, result: RESULT_FAILED, text, paths: Vec::new() }
    }

    pub(super) fn of(owner: PluginOwner, outcome: &OpOutcome, errors: &str, undo: Option<&UndoEntry>) -> Self {
        let result = match (outcome.cancelled, outcome.errors.is_empty()) {
            (true, _) => RESULT_CANCELLED,
            (false, true) => RESULT_OK,
            (false, false) => RESULT_FAILED,
        };
        let paths = match (&owner.select, undo) {
            (Some(_), Some(entry)) => result_paths(entry),
            _ => Vec::new(),
        };
        PluginResult { owner, result, text: errors.to_owned(), paths }
    }
}

/// The items a step's operation left behind: what it created, moved, renamed or changed (nothing for the trash).
pub fn result_paths(entry: &UndoEntry) -> Vec<PathBuf> {
    match entry {
        UndoEntry::Created { paths } => paths.clone(),
        UndoEntry::Move { pairs } => pairs.iter().map(|(_, to)| to.clone()).collect(),
        UndoEntry::Rename { folder, pairs } => pairs.iter().map(|(_, new)| folder.join(new)).collect(),
        UndoEntry::Attributes { previous } => previous.iter().map(|(p, _)| p.clone()).collect(),
        UndoEntry::Batch(entries) => entries.iter().flat_map(result_paths).collect(),
        UndoEntry::Trashed { .. } => Vec::new(),
    }
}

impl Task {
    /// The progress event for the owning plugin, when one is due (at most every [`PROGRESS_EVERY`], only while
    /// the operation runs and only when something moved).
    pub(super) fn plugin_progress(&mut self, now: Instant) -> Option<(String, Event)> {
        let owner = self.owner.as_ref()?;
        if self.is_finished() || self.progress_sent.is_some_and(|(at, _)| now.duration_since(at) < PROGRESS_EVERY) {
            return None;
        }
        let s = &self.snapshot;
        let fraction = if s.phase == Phase::Scanning { -1.0 } else { f64::from(s.fraction()) };
        let moved = (s.done_bytes, s.done_items);
        if self.progress_sent.is_some_and(|(_, last)| last == moved) {
            return None;
        }
        self.progress_sent = Some((now, moved));
        let event = Event::OperationProgress {
            id: owner.id,
            fraction,
            text: s.current.to_string_lossy().into_owned(),
            done_bytes: s.done_bytes,
            total_bytes: s.total_bytes,
        };
        Some((owner.plugin.clone(), event))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_are_what_the_step_left_behind() {
        let rename = UndoEntry::Rename { folder: "/a".into(), pairs: vec![("x".into(), "y".into())] };
        let moved = UndoEntry::Move { pairs: vec![("/a/m".into(), "/b/m".into())] };
        let batch = UndoEntry::Batch(vec![rename, moved]);
        assert_eq!(result_paths(&batch), vec![PathBuf::from("/a/y"), PathBuf::from("/b/m")]);
        assert!(result_paths(&UndoEntry::Trashed { paths: vec!["/a/z".into()] }).is_empty());
    }
}
