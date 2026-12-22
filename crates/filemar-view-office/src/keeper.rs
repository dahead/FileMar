//! The way from the view to the one office of the program ([`OfficeKeeper`]): the app keeps it, with its file and the
//! history of its changes, and sets itself as the keeper once at the start ([`set_keeper`]).

use crate::model::{ChangeId, Furnishing, Office, Place, Presence, ProjectId, Sheet, Stepped, WasteBasket, Worked};
use filemar_fs::path::ItemPath;
use gpui::{App, Global};

/// Who keeps the office for all windows.
pub trait OfficeKeeper: Sync {
    fn office<'a>(&self, cx: &'a App) -> &'a Office;

    /// A number that differs after every change of the office, whoever made it.
    fn version(&self, cx: &App) -> u64;

    /// Changes the office through `f`, as a part of the change `id` that is taken back as one; it is saved, and every
    /// window follows.
    fn change(&self, id: ChangeId, f: &mut dyn FnMut(&mut Office), cx: &mut App);

    /// Throws a sheet into the waste basket, as a part of the change `id`.
    fn throw_away(&self, sheet: Sheet, id: ChangeId, cx: &mut App);

    /// Hangs up again what was thrown away last; nothing happens with an empty basket.
    fn fetch_back(&self, cx: &mut App);

    fn basket<'a>(&self, cx: &'a App) -> &'a WasteBasket;

    /// The files of a project were looked for: notes which are there. That is no change to take back.
    fn saw(&self, project: ProjectId, seen: &[(ItemPath, Presence)], cx: &mut App);

    /// Puts what the timer measured on the time sheet of its project. That is no change to take back.
    fn write_down(&self, worked: Worked, cx: &mut App);

    /// The user moved or turned a furnishing, as a part of the change `id`: remembers it to take it back. The places
    /// themselves are the view's settings.
    fn moved(&self, id: ChangeId, thing: Furnishing, before: Place, after: Place, cx: &mut App);

    /// Takes back the newest change; `None` where there is none. The name of a file is still to be given back on the
    /// [`Disk`](crate::disk::Disk), and a furnishing to be put back to its place.
    fn undo(&self, cx: &mut App) -> Option<Stepped>;

    /// Does the change taken back last again, in the same way.
    fn redo(&self, cx: &mut App) -> Option<Stepped>;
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
