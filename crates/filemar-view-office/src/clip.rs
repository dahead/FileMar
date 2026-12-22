//! Clipping files to a project ([`Clip`]), the same for those chosen on the computer and those dropped on a name plate,
//! a project's board or the computer.

use crate::keeper::keeper;
use crate::model::{ChangeId, ProjectId};
use filemar_fs::path::PathCase;
use filemar_i18n::tf;
use filemar_view::view_roles::{DraggedItem, DropTaker};
use gpui::{App, SharedString};

/// A project that takes files.
pub(crate) struct Clip {
    project: ProjectId,
    name: SharedString,
    case: PathCase,
}

impl Clip {
    /// `None` when the project is gone.
    pub(crate) fn to(project: ProjectId, case: PathCase, cx: &App) -> Option<Clip> {
        let name = keeper(cx).office(cx).project(project)?.name.to_string().into();
        Some(Clip { project, name, case })
    }

    /// Adds `items` to the project, as one change to take back; returns how many it did not have yet.
    pub(crate) fn add(&self, items: &[DraggedItem], cx: &mut App) -> usize {
        let mut added = 0;
        keeper(cx).change(
            ChangeId::new(),
            &mut |office| {
                if let Some(project) = office.project_mut(self.project) {
                    let new = items.iter().filter(|item| project.files.add(item.path.clone(), item.kind, self.case));
                    added = new.count();
                }
            },
            cx,
        );
        added
    }
}

impl DropTaker for Clip {
    fn label(&self) -> SharedString {
        tf!("office.pc_clip_to", self.name).into()
    }

    fn take(&self, items: Vec<DraggedItem>, cx: &mut App) {
        self.add(&items, cx);
    }
}
