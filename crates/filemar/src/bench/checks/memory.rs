//! `FILEMAR_BENCH_ONLY=memory`: the memory budget for listings nobody sees (`list/budget.rs`). Opens the 100k test
//! folder in several new tabs: the oldest of them drops its listing once it is in the background, the most recent
//! ones keep theirs; showing the oldest again reads the folder with its selection back. The tabs are closed at the
//! end.

use super::super::check::{Env, StepFn, act, frames, loaded};
use crate::list::budget::RETAINED_BYTES;
use crate::tabs::menu::TabCmd;
use std::path::PathBuf;

/// Tabs opened with the 100k folder: together far more than the budget.
const TABS: usize = 6;
/// Selected in the first tab; it must be selected again after the folder was read again.
const SELECTED: &str = "file 000042.txt";

#[derive(Default)]
pub struct State {
    folder: PathBuf,
    first: usize,
    tabs_before: usize,
}

/// Whether tab `index`'s list dropped its listing.
fn unloaded(e: &Env, index: usize) -> bool {
    e.read(|r, cx| r.tabs.tabs.get(index).and_then(|t| t.list.as_ref()).is_some_and(|l| l.read(cx).is_unloaded()))
}

pub fn steps() -> Vec<StepFn<State>> {
    let mut steps = vec![
        act(|s: &mut State, e: &mut Env| {
            s.folder = super::super::folder::path();
            s.tabs_before = e.tabs(|t| t.tabs.len());
            s.first = s.tabs_before;
            e.note(format!("budget for listings not on screen: {} MB", RETAINED_BYTES >> 20));
            e.open_tab(s.folder.clone());
        }),
        loaded(),
        act(|_, e: &mut Env| e.select(&[SELECTED])),
        frames(1),
    ];
    for _ in 1..TABS {
        steps.push(act(|s: &mut State, e: &mut Env| e.open_tab(s.folder.clone())));
        steps.push(loaded());
    }
    steps.extend([
        // The budget is checked once the update that finished the read is over.
        frames(2),
        act(|s: &mut State, e: &mut Env| {
            let state = |dropped: bool| if dropped { "dropped" } else { "loaded" };
            let oldest = unloaded(e, s.first);
            e.check("the oldest background tab dropped its listing", oldest, state(oldest));
            let previous = unloaded(e, e.tabs(|t| t.tabs.len()) - 2);
            e.check("the most recent background tab keeps its listing", !previous, state(previous));
            let first = e.tab_id(s.first);
            e.tab_cmd(TabCmd::Activate(first));
        }),
        loaded(),
        act(|_, e: &mut Env| {
            let (shown, _, selected) = e.list_names();
            e.check("shown again, the folder is read again", shown.len() == 100_000, format!("{} items", shown.len()));
            e.check("the selection is back", selected == [SELECTED], format!("{selected:?}"));
        }),
        act(|s: &mut State, e: &mut Env| {
            while e.tabs(|t| t.tabs.len()) > s.tabs_before {
                let last = e.tabs(|t| t.tabs.len()) - 1;
                let last = e.tab_id(last);
                e.tab_cmd(TabCmd::Close(last));
            }
        }),
        frames(1),
    ]);
    steps
}
