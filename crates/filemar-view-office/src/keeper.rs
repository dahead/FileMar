//! The way from the view to the one office of the program ([`OfficeKeeper`]): the app keeps it, with its file and the
//! history of its changes, and sets itself as the keeper once at the start ([`set_keeper`]).

use crate::model::{ChangeId, Office};
use gpui::{App, Global};

/// Who keeps the office for all windows.
pub trait OfficeKeeper: Sync {
    fn office<'a>(&self, cx: &'a App) -> &'a Office;

    /// A number that differs after every change of the office, whoever made it.
    fn version(&self, cx: &App) -> u64;

    /// Changes the office through `f`, as a part of the change `id` that is taken back as one; it is saved, and every
    /// window follows.
    fn change(&self, id: ChangeId, f: &mut dyn FnMut(&mut Office), cx: &mut App);

    /// Takes back the newest change; returns whether there was one.
    fn undo(&self, cx: &mut App) -> bool;

    /// Does the change taken back last again; returns whether there was one.
    fn redo(&self, cx: &mut App) -> bool;
}

struct Keeper(&'static dyn OfficeKeeper);

impl Global for Keeper {}

/// Makes `keeper` the one that keeps the office.
pub fn set_keeper(keeper: &'static dyn OfficeKeeper, cx: &mut App) {
    cx.set_global(Keeper(keeper));
}

pub(crate) fn keeper(cx: &App) -> &'static dyn OfficeKeeper {
    cx.global::<Keeper>().0
}
