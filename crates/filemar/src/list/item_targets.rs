//! The list as a holder of items (`filemar_view::item_targets`): what an item command acts on, asked of the shown view.

use super::FileList;
use crate::list::view_states::ViewStates;
use filemar_fs::path::Place;
use filemar_view::item_targets::{ItemOp, OpUse, PickMenu, Targets};

impl FileList {
    /// What an item command acts on: the selection, else what the shown view picked.
    pub(in crate::list) fn targets(&self, views: &ViewStates) -> Targets {
        self.read_view(views, |v, vcx| v.targets(vcx))
    }

    /// Whether an item command has something to act on (without building the paths).
    pub(in crate::list) fn has_targets(&self, views: &ViewStates) -> bool {
        self.has_selection() || self.has_view_targets(views)
    }

    /// Whether the targets are what the shown view picked (nothing of the list's own items is selected).
    pub(in crate::list) fn has_view_targets(&self, views: &ViewStates) -> bool {
        !self.has_selection() && self.read_view(views, |v, _| v.picks())
    }

    /// The place the items lie in that an item command acts on: the shown one, or the one the shown view picked in.
    pub(in crate::list) fn items_place(&self, views: &ViewStates) -> Option<Place> {
        match self.has_view_targets(views) {
            true => self.read_view(views, |v, vcx| v.picked_in(vcx)),
            false => self.core.place().cloned(),
        }
    }

    /// The context menu of what the shown view picked; `None` while it picked nothing or the list has a selection.
    pub(in crate::list) fn pick_menu(&self, views: &ViewStates) -> Option<PickMenu> {
        self.has_view_targets(views).then(|| self.read_view(views, |v, _| v.pick_menu()))
    }

    /// Lets the shown view run `op` on `targets` its own way first; returns whether it did.
    pub(in crate::list) fn run_view_op(
        &mut self,
        views: &mut ViewStates,
        op: ItemOp,
        targets: &Targets,
        cx: &mut gpui::Context<Self>,
    ) -> bool {
        self.with_view(views, cx, |v, vcx, cx| v.run_op(vcx, op, targets, cx)) == OpUse::Handled
    }
}
