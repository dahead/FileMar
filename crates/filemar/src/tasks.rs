//! Small background jobs of a file list that are not file operations ("Copy hash"): each shows a slim rounded card
//! at the bottom of the window's file list with its text and a progress bar, "Cancel" (ends the job) and ✕ (hides
//! the card; the job goes on and reports in the status bar). The worker counts its progress in a shared
//! [`TaskProgress`]; the window reads it while drawing (`app/task_cards.rs`).

use crate::ops::progress::Glide;
use filemar_core::control::Control;
use gpui::{App, EntityId, Global};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// What a task's worker reports; read by the window while drawing.
#[derive(Default)]
pub struct TaskProgress {
    /// Bytes (or steps) done of [`TaskProgress::total`].
    pub done: AtomicU64,
    /// 0: unknown how far.
    pub total: AtomicU64,
    /// The item being worked on.
    pub current: Mutex<String>,
    /// The worker ended (its result went to the list); the card goes away.
    pub finished: AtomicBool,
}

impl TaskProgress {
    pub fn set_current(&self, text: &str) {
        if let Ok(mut current) = self.current.lock() {
            current.clear();
            current.push_str(text);
        }
    }

    /// Done share, `None` while the total is unknown.
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0).then(|| (self.done.load(Ordering::Relaxed) as f64 / total as f64).min(1.0) as f32)
    }
}

pub struct Task {
    pub id: u64,
    /// The file list that started it: the window showing that list shows the card.
    pub list: EntityId,
    pub title: String,
    pub progress: Arc<TaskProgress>,
    pub control: Control,
    /// ✕ was pressed: the job goes on without a card.
    pub hidden: bool,
    pub glide: Glide,
}

#[derive(Default)]
pub struct Tasks {
    pub list: Vec<Task>,
    next: u64,
}

impl Global for Tasks {}

impl Tasks {
    /// Registers a job of list `list`; its worker reports into the returned progress and obeys the control.
    pub fn start(list: EntityId, title: String, cx: &mut App) -> (Arc<TaskProgress>, Control) {
        let tasks = cx.default_global::<Tasks>();
        tasks.next += 1;
        let (progress, control) = (Arc::new(TaskProgress::default()), Control::new());
        tasks.list.push(Task {
            id: tasks.next,
            list,
            title,
            progress: progress.clone(),
            control: control.clone(),
            hidden: false,
            glide: Glide::default(),
        });
        (progress, control)
    }

    /// Drops the finished jobs and moves the bars towards the reported progress; true while any job runs.
    pub fn tick(cx: &mut App) -> bool {
        if !cx.has_global::<Tasks>() {
            return false;
        }
        let now = Instant::now();
        let tasks = cx.global_mut::<Tasks>();
        tasks.list.retain(|t| !t.progress.finished.load(Ordering::Relaxed));
        for task in &mut tasks.list {
            if let Some(fraction) = task.progress.fraction() {
                task.glide.set(fraction, now);
            }
        }
        !tasks.list.is_empty()
    }

    pub fn cancel(id: u64, cx: &mut App) {
        if let Some(task) = cx.default_global::<Tasks>().list.iter().find(|t| t.id == id) {
            task.control.cancel();
        }
    }

    pub fn hide(id: u64, cx: &mut App) {
        if let Some(task) = cx.default_global::<Tasks>().list.iter_mut().find(|t| t.id == id) {
            task.hidden = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TaskProgress;
    use std::sync::atomic::Ordering;

    #[test]
    fn fraction_is_unknown_without_a_total_and_never_above_one() {
        let progress = TaskProgress::default();
        assert_eq!(progress.fraction(), None);
        progress.total.store(200, Ordering::Relaxed);
        progress.done.store(50, Ordering::Relaxed);
        assert_eq!(progress.fraction(), Some(0.25));
        progress.done.store(500, Ordering::Relaxed);
        assert_eq!(progress.fraction(), Some(1.0));
    }
}
