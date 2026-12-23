//! `TaskTally`: how many of the tasks that hang on a board are done.

use super::task::Task;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TaskTally {
    done: usize,
    open: usize,
}

impl<'a> FromIterator<&'a Task> for TaskTally {
    fn from_iter<I: IntoIterator<Item = &'a Task>>(tasks: I) -> TaskTally {
        tasks.into_iter().fold(TaskTally::default(), |tally, task| match task.status().is_done() {
            true => TaskTally { done: tally.done + 1, ..tally },
            false => TaskTally { open: tally.open + 1, ..tally },
        })
    }
}

impl TaskTally {
    pub fn done(self) -> usize {
        self.done
    }

    pub fn open(self) -> usize {
        self.open
    }

    pub fn all(self) -> usize {
        self.done + self.open
    }

    /// The part that is done, 0 to 1; nothing is done where there is nothing to do.
    pub fn share_done(self) -> f32 {
        self.done as f32 / self.all().max(1) as f32
    }
}
