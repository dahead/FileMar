//! The views behind one interface: [`ListView`] is implemented by each view's state in [`ViewStates`] (the classic
//! views share one), found by the shown mode's position in the registry (`filemar_view::registry`). The states are
//! the pane's, which hands them to every call of the list that may reach a view: the list holds no view.
//! Every call goes through [`FileList::with_view`] or [`FileList::read_view`], which hand the view the list's core
//! and run what it asked the list to do afterwards. [`FileList::switch_mode`] is the only place the mode changes;
//! the view that was left gets its `leave` at the next paint, which has the window. The mouse reaches the shown view
//! through one set of listeners (the pane's, routed through the list's view mouse).

use super::FileList;
use super::view_states::ViewStates;
use crate::app::views::registry;
use filemar_core::settings::ModeId;
use filemar_view::view_cmd::ViewCmd;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_link::ViewEnvelope;
use gpui::{App, Bounds, Context, Hitbox, Pixels, Window};

use filemar_view::view_roles::{
    FrameInfo, ItemTargets, ListChange, ListView, ViewCommands, ViewDrop, ViewKeys, ViewLife, ViewPaint, ViewQueries,
    ViewRename,
};

/// The registry position of the view that shows `mode` (an unknown one is the classic views').
fn shown_view(mode: ModeId) -> usize {
    registry().shown_index(mode)
}

impl FileList {
    /// Calls the shown view through [`FileList::with_views`].
    pub(super) fn with_view<R>(
        &mut self,
        views: &mut ViewStates,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut dyn ListView, &mut ViewMut<'_>, &mut Context<Self>) -> R,
    ) -> R {
        let ix = shown_view(self.core.mode());
        self.with_views(views, cx, |views, vcx, cx| f(views.view_mut(ix, vcx, cx), vcx, cx))
    }

    /// Asks the shown view something that only reads the list.
    pub(super) fn read_view<R>(&self, views: &ViewStates, f: impl FnOnce(&dyn ListView, &ViewRead<'_>) -> R) -> R {
        let ix = shown_view(self.core.mode());
        self.read_views(views, |views, vcx| f(views.view(ix), vcx))
    }

    /// Hands a view's worker message to the view it is addressed to (made if it was not).
    pub(super) fn view_receive(&mut self, views: &mut ViewStates, envelope: ViewEnvelope, cx: &mut Context<Self>) {
        let ViewEnvelope { view, msg } = envelope;
        let Some(ix) = registry().index_of_id(view) else { return };
        self.with_views(views, cx, |views, vcx, cx| views.view_mut(ix, vcx, cx).receive(vcx, msg, cx));
    }

    /// Runs `cmd` if it is a command of the shown view; returns whether it was.
    pub(in crate::list) fn view_command(
        &mut self,
        views: &mut ViewStates,
        cmd: ViewCmd,
        cx: &mut Context<Self>,
    ) -> bool {
        self.with_view(views, cx, |v, vcx, cx| v.command(vcx, cmd, cx))
    }

    /// Whether `cmd`, a command of the shown view, can run now (`None`: not one of its commands).
    pub(in crate::list) fn view_command_state(&self, views: &ViewStates, cmd: ViewCmd) -> Option<bool> {
        self.read_view(views, |v, vcx| v.command_state(vcx, cmd))
    }

    /// Whether `cmd`, a toggle of the shown view, is on (`None`: not one of its toggles).
    pub(in crate::list) fn view_checked(&self, views: &ViewStates, cmd: ViewCmd) -> Option<bool> {
        self.read_view(views, |v, vcx| v.checked(vcx, cmd))
    }

    /// The shown view's own count of the filter's matches ([`ListView::filter_matches`]).
    pub(in crate::list) fn view_filter_matches(&self, views: &ViewStates) -> Option<usize> {
        self.read_view(views, |v, vcx| v.filter_matches(vcx))
    }

    /// Whether the shown view holds the pointer captured.
    pub(in crate::list) fn holds_pointer(&self, views: &ViewStates) -> bool {
        self.read_view(views, |v, vcx| v.holds_pointer(vcx))
    }

    /// Lays out the elements of the shown view's frame (the classic views have none).
    pub(super) fn prepaint_view(
        &mut self,
        views: &mut ViewStates,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_view(views, cx, |v, vcx, cx| v.prepaint(vcx, bounds, window, cx));
    }

    /// Paints the shown view's frame.
    pub(super) fn paint_view(
        &mut self,
        views: &mut ViewStates,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ix = shown_view(self.core.mode());
        // The classic views are the list's own rows: the list lays them out and paints them with the rows component.
        if views.is_classic(ix) {
            self.paint_classic(views, bounds, hitbox.clone(), window, cx);
        } else {
            let frame = self.with_view(views, cx, |v, vcx, cx| v.advance(vcx, bounds, window, cx));
            let page = self.page_frame(window, cx);
            let ((), part) = page.paint(window, |window| {
                self.with_view(views, cx, |v, vcx, cx| v.paint(vcx, bounds, frame, hitbox, window, cx));
            });
            self.page.painted(part);
        }
        // The paint asked for the thumbnails in view; the rest of the list's files follow behind them.
        self.thumbnails_ahead(cx);
    }

    /// Shows `mode`: the only place the mode changes after the list was made. Leaving the view (not a mode of the
    /// same view) marks it for its `leave` at the next paint; `enter` runs the new view's entry when asked to.
    pub(super) fn switch_mode(
        &mut self,
        views: &mut ViewStates,
        mode: ModeId,
        enter: bool,
        cx: &mut Context<FileList>,
    ) {
        let mode = registry().known(mode);
        let from = self.core.replace_mode(mode);
        let (old, new) = (shown_view(from), shown_view(mode));
        if old == new {
            return;
        }
        // A view entered again before the next paint was not left.
        views.mark_left(old, new);
        if enter {
            self.with_views(views, cx, |views, vcx, cx| views.view_mut(new, vcx, cx).enter(vcx, from));
        }
    }

    /// Tells every view that was made about `change`, in registry order (their requests run afterwards), while the
    /// list is still as `change` says: the views read the folder being left and the items being removed.
    pub(super) fn broadcast(&mut self, views: &mut ViewStates, change: ListChange<'_>, cx: &mut Context<Self>) {
        self.with_views(views, cx, |views, vcx, cx| {
            for ix in 0..registry().specs().len() {
                if let Some(view) = views.view_made(ix) {
                    view.on_change(vcx, &change, cx);
                }
            }
        });
    }

    /// The user refreshed the list: the folder is read again and the views read the settings again.
    pub(in crate::list) fn refresh_by_user(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        self.refresh(cx);
        self.settings_to_views(views, cx);
    }

    /// Tells every view that was made that the settings are new to it (a settings change, or the user refreshed
    /// the list); a view made later hears of them when it is made.
    pub(in crate::list) fn settings_to_views(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        self.with_views(views, cx, |views, vcx, cx| {
            for ix in 0..registry().specs().len() {
                if let Some(view) = views.view_made(ix) {
                    view.settings_changed(vcx, cx);
                }
            }
        });
    }

    /// Calls `leave` of the views left since the last paint (one whose state was never made has nothing to leave).
    pub(super) fn leave_views(&mut self, views: &mut ViewStates, window: &mut Window, cx: &mut Context<FileList>) {
        for ix in views.take_left() {
            self.with_views(views, cx, |views, vcx, _| views.view_made(ix).map(|v| v.leave(vcx, window)));
        }
    }
}

/// The classic views' trait methods are the defaults, on the list's own grid.
impl ViewPaint for super::view_states::ClassicState {
    /// Never called: the list paints its own rows (on its canvas, with the rows component).
    fn paint(&mut self, _: &mut ViewMut<'_>, _: Bounds<Pixels>, _: FrameInfo, _: Hitbox, _: &mut Window, _: &mut App) {}
}

impl ViewKeys for super::view_states::ClassicState {}

impl ViewDrop for super::view_states::ClassicState {}

impl ViewCommands for super::view_states::ClassicState {}

impl ViewLife for super::view_states::ClassicState {}

impl ViewQueries for super::view_states::ClassicState {}

impl ItemTargets for super::view_states::ClassicState {}

impl ViewRename for super::view_states::ClassicState {}
