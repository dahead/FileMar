//! What the office view does to files ([`WindowDisk`]), done by the window it is shown in: renaming on a worker,
//! deleting as one of the window's operations, and dragging files out as from a list.

use super::Root;
use super::file_ops::{self, Transfers};
use crate::app_state::office_store::OfficeStore;
use filemar_fs::path::{FileName, ItemPath, NameProblem};
use filemar_fs::transfer::{Move, Removal};
use filemar_ui_base::notice::Notice;
use filemar_view_office::disk::{Disk, DragContents};
use filemar_view_office::model::Renaming;
use gpui::{App, Div, Stateful, Window};

pub(crate) struct WindowDisk;

impl Disk for WindowDisk {
    fn file_name(&self, typed: &str) -> Result<FileName, NameProblem> {
        let rules = filemar_platform::current().name_rules();
        let name = rules.clean(typed);
        match rules.problem(name) {
            Some(problem) => Err(problem),
            None => FileName::new(name).ok_or(NameProblem::InvalidCharacters),
        }
    }

    fn rename(&self, renaming: Renaming, window: &mut Window, cx: &mut App) {
        let window = window.window_handle();
        let work = move || {
            let result = crate::ops::rename::rename_item(&renaming.item, &renaming.name);
            (renaming, result)
        };
        filemar_ui_base::worker::run_app(cx, "office-rename", work, move |done, cx| {
            let Some((renaming, result)) = done else { return };
            if result.is_ok() {
                OfficeStore::renamed(&renaming, cx);
            }
            // A window closed meanwhile has no lists and no status bar.
            let _ = window.update(cx, |_, window, cx| {
                let Some(root) = window.root::<Root>().flatten() else { return };
                root.update(cx, |root, cx| match result {
                    Ok(()) => root.with_part(file_ops::at, window, cx, |t, wcx| {
                        let (ItemPath::Local(from), Some(ItemPath::Local(to))) = (&renaming.item, renaming.renamed())
                        else {
                            return;
                        };
                        let folder = from.folder();
                        Transfers::renames_follow(vec![Move { from: from.clone(), to }], wcx);
                        if let Some(folder) = folder {
                            t.refresh_folders(&[folder.into_path_buf()], wcx);
                        }
                    }),
                    Err(e) => root.show_message(Notice::failure(e), cx),
                });
            });
        });
    }

    fn delete(&self, items: Vec<ItemPath>, window: &mut Window, cx: &mut App) {
        let Some(root) = window.root::<Root>().flatten() else { return };
        let origin = root.read(cx).id;
        OfficeStore::deletes(&items, cx);
        crate::ops::remove(Removal::Delete, items, &origin, cx);
    }

    fn drag_out(&self, element: Stateful<Div>, items: DragContents) -> Stateful<Div> {
        crate::drop::drag_out(element, move |cx| items(cx))
    }
}
