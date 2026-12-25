//! Opening what the shown view picked apart from the list's own selection ([`filemar_view::item_targets::Targets`] of
//! [`TargetSource::View`]): a folder opens in the list, files with their default applications.

use super::{FileList, ListEvent};
use crate::list::view_states::ViewStates;
use filemar_fs::path::{ItemLocation, ItemPath};
use filemar_view::item_targets::{TargetSource, Targets};
use filemar_view::view_cx::ViewEvent;
use gpui::Context;

impl FileList {
    /// Opens the view's targets: one folder or archive in the list, files with their default applications (many only after
    /// [`ListEvent::ConfirmOpen`]).
    pub(in crate::list) fn open_view_targets(
        &mut self,
        views: &mut ViewStates,
        targets: Targets,
        confirmed: bool,
        cx: &mut Context<Self>,
    ) {
        debug_assert_eq!(targets.source, TargetSource::View);
        if let [one] = &targets.items[..]
            && let Some(place) = crate::archive::place_of(&one.path)
            && let Some(place) = crate::archive::opens_as(place, one.kind)
        {
            return self.navigate(views, place, cx);
        }
        let files: Vec<ItemLocation> = targets
            .items
            .iter()
            .filter(|t| !t.is_folder())
            .filter_map(|t| crate::archive::item_location(&t.path))
            .collect();
        if files.is_empty() {
            return;
        }
        if files.len() > super::actions::MAX_OPEN_AT_ONCE && !confirmed {
            return cx.emit(ListEvent::ConfirmOpen(files.len()));
        }
        // Files inside an archive or on a server have no lasting local path: they are not remembered.
        let lasting = files.iter().filter_map(ItemLocation::local).cloned().map(ItemPath::Local);
        cx.emit(ListEvent::View(ViewEvent::Opened(lasting.collect())));
        self.open_files(files);
    }

    /// Open file location of the view's one target: its folder is shown with it selected.
    pub(in crate::list) fn open_view_target_location(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        let targets = self.targets(views);
        let [one] = &targets.items[..] else { return };
        let (Some(folder), Some(name)) = (one.path.parent(), one.path.file_name()) else { return };
        let name = name.to_os_string();
        self.navigate_path(views, folder, cx);
        self.browsing.reselect(vec![name]);
    }
}
