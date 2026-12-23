//! What on the board the keyboard goes to, in the order it hangs there, and what the keys do with it.

use super::{Pinboard, Pinned, STICKY_SIZE, change, spot, spot_area};
use crate::clockwork;
use crate::current::current;
use crate::keeper::keeper;
use crate::model::{Paging, Sheet, StickyNoteId, TaskId};
use crate::viewer::Turn;
use filemar_audio::sound::Sound;
use filemar_fs::day::Day;
use filemar_ui_base::geom::{V2, v2};
use gpui::App;

impl Pinboard {
    /// The sheet that is thrown away with `pinned`.
    pub(crate) fn sheet_of(&self, pinned: &Pinned, cx: &App) -> Option<Sheet> {
        match pinned {
            Pinned::Task(task) => Some(Sheet::Task(*task)),
            Pinned::StickyNote(note) => Some(Sheet::StickyNote(*note)),
            Pinned::ProjectCard => current(cx).project().map(Sheet::Project),
            Pinned::FileTag | Pinned::Pin(_) | Pinned::SearchStrip => None,
            Pinned::HeldProjectCard | Pinned::StickyPad | Pinned::Editor => None,
        }
    }

    /// All the keyboard goes to; while something is looked for, of the sheets only those found.
    pub(crate) fn stops(&self, cx: &App) -> Vec<Pinned> {
        let office = keeper(cx).office(cx);
        let search = &self.search;
        let is_found = |pinned: &Pinned| match pinned {
            Pinned::Task(id) => office.task(*id).is_some_and(|task| search.finds_task(office, task)),
            Pinned::StickyNote(id) => office.sticky_note(*id).is_some_and(|note| search.finds_note(note)),
            Pinned::ProjectCard => true,
            Pinned::FileTag => !search.is_on(),
            Pinned::Pin(_) | Pinned::SearchStrip | Pinned::HeldProjectCard | Pinned::StickyPad | Pinned::Editor => {
                false
            }
        };
        let papers = self.papers().iter().map(|(_, paper)| paper.clone());
        papers.filter(is_found).collect()
    }

    /// Moves a sheet one step to a side: a task to the day before or after or to another status, a sticky note over the
    /// cork. A task without a day comes to `chosen`. Returns whether it can be moved.
    pub(crate) fn nudge(&mut self, pinned: &Pinned, turn: Turn, chosen: Day, cx: &mut App) -> bool {
        match (pinned, turn) {
            (Pinned::Task(task), Turn::Left) => move_day(*task, Paging::Back, chosen, cx),
            (Pinned::Task(task), Turn::Right) => move_day(*task, Paging::On, chosen, cx),
            (Pinned::Task(task), Turn::Up) => self.move_status(*task, Paging::Back, cx),
            (Pinned::Task(task), Turn::Down) => self.move_status(*task, Paging::On, cx),
            (Pinned::StickyNote(note), _) => push_note(*note, turn, cx),
            (Pinned::ProjectCard | Pinned::FileTag | Pinned::Pin(_) | Pinned::SearchStrip, _) => return false,
            (Pinned::HeldProjectCard | Pinned::StickyPad | Pinned::Editor, _) => return false,
        }
        clockwork::play(Sound::Paper, cx);
        true
    }

    fn move_status(&self, id: TaskId, paging: Paging, cx: &mut App) {
        let status = keeper(cx).office(cx).task(id).and_then(|task| task.status().neighbor(paging));
        if let Some(status) = status {
            change(cx, |office| _ = office.set_task_status(id, status, &self.prefs.hours));
        }
    }
}

fn move_day(id: TaskId, paging: Paging, chosen: Day, cx: &mut App) {
    change(cx, |office| {
        if let Some(task) = office.task_mut(id) {
            let day = task.schedule.day().map_or(chosen, |day| day.plus(paging.sign()));
            task.schedule = task.schedule.moved_to(day);
        }
    });
}

fn push_note(id: StickyNoteId, turn: Turn, cx: &mut App) {
    const STEP: f32 = 0.03;
    let by = match turn {
        Turn::Left => v2(-STEP, 0.0),
        Turn::Right => v2(STEP, 0.0),
        Turn::Up => v2(0.0, -STEP),
        Turn::Down => v2(0.0, STEP),
    };
    let note = keeper(cx).office(cx).sticky_note(id).map(|note| note.spot());
    let Some(corner): Option<V2> = note.map(|at| spot_area(at, STICKY_SIZE).min + by) else { return };
    change(cx, |office| _ = office.move_sticky_note(id, spot(corner, STICKY_SIZE)));
}
