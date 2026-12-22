//! The way from the view to the files themselves ([`Disk`]): the app implements it with its own file operations and sets
//! it once at the start ([`set_disk`]). And looking whether a project's files are still there ([`look_for_files`]).

use crate::keeper::keeper;
use crate::model::{Presence, ProjectId, Renaming};
use filemar_fs::listing::stat_std;
use filemar_fs::path::{FileName, ItemPath, NameProblem};
use filemar_view::view_roles::DraggedItem;
use gpui::{App, Div, Global, Stateful, Window};
use std::rc::Rc;

/// What a drag carries, asked when it starts.
pub type DragContents = Rc<dyn Fn(&App) -> Vec<DraggedItem>>;

/// What the office does to files on the disk. Every call returns at once; what fails is told in the window's status bar.
pub trait Disk: Sync {
    /// The name the user typed as this system takes it, or why it does not.
    fn file_name(&self, typed: &str) -> Result<FileName, NameProblem>;

    /// Gives an item another name. The projects and all else in the program that knows it follow, and the office's
    /// history gets the way back.
    fn rename(&self, renaming: Renaming, window: &mut Window, cx: &mut App);

    /// Deletes items for good, not into the trash. Those that are gone then leave the projects and the history.
    fn delete(&self, items: Vec<ItemPath>, window: &mut Window, cx: &mut App);

    /// Makes `element` something to drag files out with, into the folders of filemar and into other programs; `items`
    /// says which when the drag starts.
    fn drag_out(&self, element: Stateful<Div>, items: DragContents) -> Stateful<Div>;
}

struct Installed(&'static dyn Disk);

impl Global for Installed {}

/// Makes `disk` the way to the files.
pub fn set_disk(disk: &'static dyn Disk, cx: &mut App) {
    cx.set_global(Installed(disk));
}

pub(crate) fn disk(cx: &App) -> &'static dyn Disk {
    cx.global::<Installed>().0
}

/// Looks on a worker which of a project's files on this computer are there. Those on servers are left as they are
/// known: asking would connect to them.
pub(crate) fn look_for_files(project: ProjectId, cx: &mut App) {
    let Some(shown) = keeper(cx).office(cx).project(project) else { return };
    let files: Vec<ItemPath> = shown.files.iter().map(|file| file.path().clone()).filter(ItemPath::is_local).collect();
    if files.is_empty() {
        return;
    }
    let look = move || {
        let presence = |path: &ItemPath| match path.local().and_then(|path| stat_std(path.as_path())) {
            Some(_) => Presence::Present,
            None => Presence::Missing,
        };
        files.into_iter().map(|path| (path.clone(), presence(&path))).collect::<Vec<_>>()
    };
    filemar_ui_base::worker::run_app(cx, "office-files", look, move |seen, cx| {
        if let Some(seen) = seen {
            keeper(cx).saw(project, &seen, cx);
        }
    });
}
