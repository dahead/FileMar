//! The views behind one interface: [`ListView`] is implemented by each view's state in [`ViewStates`] (the classic
//! views share one). Every call goes through [`FileList::with_view`] or [`FileList::read_view`], which hand the
//! view the list's core and run what it asked the list to do afterwards. [`FileList::switch_mode`] is the only place
//! the mode changes; the view that was left gets its `leave` at the next paint, which has the window.

use super::FileList;
use super::geom::{Rect, V2};
use super::view_cx::{ViewMut, ViewRead};
use super::view_states::{Lazy, ViewStates};
use crate::commands::Cmd;
use filemar_core::settings::ViewMode;
use filemar_fs::listing::ItemIx;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Keystroke, Modifiers, Pixels, Point, SharedString, Window};
use std::path::PathBuf;

/// What a view did with a key.
pub(super) enum KeyUse {
    /// Taken: it goes no further.
    Used,
    /// Not taken, but the list's own keys stay off (the window's keymap may take it).
    Unused,
    /// Not taken: the list's own keys (navigation, type-ahead) come next.
    ListKeys,
}

/// What a drag over the list found.
pub(super) struct DragOver {
    /// The folder a drop goes to; `None` refuses it.
    pub(crate) target: Option<PathBuf>,
    /// The view's own drop highlight changed (the list's drop row is compared by the list).
    pub(crate) changed: bool,
}

/// A view's own tooltip: where it points (window coordinates), an id that tells tips apart, and its text.
pub(super) struct ViewTip {
    pub(crate) rect: Rect,
    pub(crate) id: (&'static str, usize),
    pub(crate) text: SharedString,
}

/// What [`ListView::advance`] leaves for the [`ListView::paint`] of the same frame.
#[derive(Clone, Copy)]
pub(super) struct FrameInfo {
    /// The frame's time ([`crate::anim::now`]).
    pub(crate) now: f64,
    /// Another frame follows already (something moved or arrived while advancing).
    pub(crate) more: bool,
}

pub(super) trait ListView {
    /// The view was switched to from `from` (a mode of another view).
    fn enter(&mut self, _vcx: &mut ViewMut<'_>, _from: ViewMode) {}

    /// The view was left: called once, at the first paint after that.
    fn leave(&mut self, _vcx: &mut ViewMut<'_>, _window: &mut Window) {}

    /// The first part of a frame, in a call of its own before [`Self::paint`]: what it asks the list to do (a door
    /// taken to another folder) has happened when the frame is painted. Returns what that paint gets.
    fn advance(
        &mut self,
        _vcx: &mut ViewMut<'_>,
        _bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<FileList>,
    ) -> FrameInfo {
        FrameInfo { now: crate::anim::now(), more: false }
    }

    /// Paints a frame (`frame`: what [`Self::advance`] returned for it) and registers the view's mouse listeners.
    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        frame: FrameInfo,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<FileList>,
    );

    fn key_down(
        &mut self,
        _vcx: &mut ViewMut<'_>,
        _event: &KeyDownEvent,
        _window: &mut Window,
        _cx: &mut Context<FileList>,
    ) -> KeyUse {
        KeyUse::ListKeys
    }

    fn key_up(&mut self, _vcx: &mut ViewMut<'_>, _ks: &Keystroke, _cx: &mut Context<FileList>) {}

    fn modifiers(&mut self, _vcx: &mut ViewMut<'_>, _mods: Modifiers, _cx: &mut Context<FileList>) {}

    /// Type-ahead with the text typed so far; returns whether the view took it (else the list's rows are searched).
    fn type_ahead(
        &mut self,
        _vcx: &mut ViewMut<'_>,
        _prefix: &str,
        _skip_current: bool,
        _cx: &mut Context<FileList>,
    ) -> bool {
        false
    }

    /// The row under window point `p`.
    fn row_at(&self, vcx: &ViewRead<'_>, p: V2) -> Option<usize> {
        vcx.core.viewport().grid_row_at(p, vcx.core.shown().view().len())
    }

    /// A file drag is over window point `p` of a list that takes drops: the view marks its drop target.
    fn drag_over(
        &mut self,
        vcx: &mut ViewMut<'_>,
        p: V2,
        dragged: &[PathBuf],
        _cx: &mut Context<FileList>,
    ) -> DragOver {
        DragOver {
            target: vcx
                .grid_drop_target(p, dragged, |vcx, p| vcx.core.viewport().grid_hit(p, vcx.core.shown().view().len())),
            changed: false,
        }
    }

    /// The drag left or ended (or the list refuses drops): the view's drop highlight goes; returns whether it had one.
    fn drag_left(&mut self, _vcx: &mut ViewMut<'_>, _cx: &mut Context<FileList>) -> bool {
        false
    }

    /// Where a context menu opened with the keyboard appears (window coordinates).
    fn context_anchor(&self, vcx: &ViewRead<'_>) -> Option<Point<Pixels>> {
        vcx.core.cursor_anchor()
    }

    /// Window position of the view's top left corner in the last paint.
    fn origin(&self, vcx: &ViewRead<'_>) -> (f32, f32) {
        vcx.core.viewport().grid_origin(vcx.core.mode())
    }

    /// The view's own tooltip, if one is to show.
    fn tip(&self, _vcx: &ViewRead<'_>) -> Option<ViewTip> {
        None
    }

    /// The tooltip of item `item` (a shortened name).
    fn item_tip(&self, vcx: &ViewRead<'_>, item: ItemIx) -> SharedString {
        SharedString::from(vcx.display_name(item).to_owned())
    }

    /// One zoom step; returns whether this view owns zoom – then it never falls through to the icon sizes, also at
    /// its limit when nothing changed.
    fn zoom(&mut self, _vcx: &mut ViewMut<'_>, _larger: bool, _cx: &mut Context<FileList>) -> bool {
        false
    }

    /// Whether a zoom step changes anything, for a view that owns zoom; `None` leaves it to the icon sizes.
    fn can_zoom(&self, _vcx: &ViewRead<'_>, _larger: bool) -> Option<bool> {
        None
    }

    /// Runs one of the view's own commands (menu bar, palette, context menu); returns whether `cmd` was one.
    fn command(&mut self, _vcx: &mut ViewMut<'_>, _cmd: Cmd, _cx: &mut Context<FileList>) -> bool {
        false
    }

    /// Whether one of the view's own commands can run now; `None`: `cmd` is not one of them.
    fn command_state(&self, _vcx: &ViewRead<'_>, _cmd: Cmd) -> Option<bool> {
        None
    }
}

/// One per view; a bit of [`FileList::left`] each.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewKind {
    Classic,
    Scape,
    Timeline,
    Metro,
    Fps,
    Plat,
    Space,
    Calendar,
    Library,
}

impl ViewKind {
    const ALL: [ViewKind; 9] = [
        Self::Classic,
        Self::Scape,
        Self::Timeline,
        Self::Metro,
        Self::Fps,
        Self::Plat,
        Self::Space,
        Self::Calendar,
        Self::Library,
    ];

    fn of(mode: ViewMode) -> Self {
        match mode {
            ViewMode::Details | ViewMode::List | ViewMode::Tiles | ViewMode::MediumIcons | ViewMode::LargeIcons => {
                Self::Classic
            }
            ViewMode::Landscape | ViewMode::Fsn => Self::Scape,
            ViewMode::Timeline => Self::Timeline,
            ViewMode::Metro => Self::Metro,
            ViewMode::Fps => Self::Fps,
            ViewMode::Platformer => Self::Plat,
            ViewMode::Icicle | ViewMode::Treemap | ViewMode::Sunburst => Self::Space,
            ViewMode::Calendar => Self::Calendar,
            ViewMode::Library => Self::Library,
        }
    }

    fn bit(self) -> u16 {
        1 << self as u16
    }
}

impl ViewStates {
    /// The view `old` was left for `new`: `old` is left at the next paint, `new` (entered again before it) is not.
    fn mark_left(&mut self, old: ViewKind, new: ViewKind) {
        self.left = (self.left | old.bit()) & !new.bit();
    }

    /// The views left since the last paint, one bit each; forgotten here.
    fn take_left(&mut self) -> u16 {
        std::mem::take(&mut self.left)
    }

    /// The state of view `kind`, made if it was not.
    fn view_mut(&mut self, kind: ViewKind) -> &mut dyn ListView {
        match kind {
            ViewKind::Classic => &mut self.classic,
            ViewKind::Scape => &mut *self.scape,
            ViewKind::Timeline => &mut *self.timeline,
            ViewKind::Metro => &mut *self.metro,
            ViewKind::Fps => &mut *self.fps,
            ViewKind::Plat => &mut *self.plat,
            ViewKind::Space => &mut *self.space,
            ViewKind::Calendar => &mut *self.calendar,
            ViewKind::Library => &mut *self.library,
        }
    }

    /// The state of view `kind` if it was made (the classic views' always is).
    fn view_made(&mut self, kind: ViewKind) -> Option<&mut dyn ListView> {
        fn made<T: ListView + super::view_states::Empty>(lazy: &mut Lazy<T>) -> Option<&mut dyn ListView> {
            lazy.made_mut().map(|state| state as &mut dyn ListView)
        }
        match kind {
            ViewKind::Classic => Some(&mut self.classic),
            ViewKind::Scape => made(&mut self.scape),
            ViewKind::Timeline => made(&mut self.timeline),
            ViewKind::Metro => made(&mut self.metro),
            ViewKind::Fps => made(&mut self.fps),
            ViewKind::Plat => made(&mut self.plat),
            ViewKind::Space => made(&mut self.space),
            ViewKind::Calendar => made(&mut self.calendar),
            ViewKind::Library => made(&mut self.library),
        }
    }

    /// The state of view `kind` for reading (one not made reads as empty).
    fn view(&self, kind: ViewKind) -> &dyn ListView {
        match kind {
            ViewKind::Classic => &self.classic,
            ViewKind::Scape => &*self.scape,
            ViewKind::Timeline => &*self.timeline,
            ViewKind::Metro => &*self.metro,
            ViewKind::Fps => &*self.fps,
            ViewKind::Plat => &*self.plat,
            ViewKind::Space => &*self.space,
            ViewKind::Calendar => &*self.calendar,
            ViewKind::Library => &*self.library,
        }
    }
}

impl FileList {
    /// Calls the shown view through [`FileList::with_views`].
    pub(super) fn with_view<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut dyn ListView, &mut ViewMut<'_>, &mut Context<Self>) -> R,
    ) -> R {
        let kind = ViewKind::of(self.core.mode());
        self.with_views(cx, |views, vcx, cx| f(views.view_mut(kind), vcx, cx))
    }

    /// Asks the shown view something that only reads the list.
    pub(super) fn read_view<R>(&self, f: impl FnOnce(&dyn ListView, &ViewRead<'_>) -> R) -> R {
        let kind = ViewKind::of(self.core.mode());
        self.read_views(|views, vcx| f(views.view(kind), vcx))
    }

    /// Runs `cmd` if it is a command of the shown view; returns whether it was.
    pub(crate) fn view_command(&mut self, cmd: Cmd, cx: &mut Context<Self>) -> bool {
        self.with_view(cx, |v, vcx, cx| v.command(vcx, cmd, cx))
    }

    /// Whether `cmd`, a command of the shown view, can run now (`None`: not one of its commands).
    pub(crate) fn view_command_state(&self, cmd: Cmd) -> Option<bool> {
        self.read_view(|v, vcx| v.command_state(vcx, cmd))
    }

    /// Paints the shown view's frame.
    pub(super) fn paint_view(
        &mut self,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let kind = ViewKind::of(self.core.mode());
        // The classic views are the list's own rows: the list paints them, as their painting needs the whole list.
        if kind == ViewKind::Classic {
            return self.paint_classic(bounds, hitbox, window, cx);
        }
        let frame = self.with_view(cx, |v, vcx, cx| v.advance(vcx, bounds, window, cx));
        self.with_view(cx, |v, vcx, cx| v.paint(vcx, bounds, frame, hitbox.clone(), window, cx));
        // Metro's departures board is the list's own rows too: the list paints it after the map.
        if kind == ViewKind::Metro {
            self.paint_metro_board_frame(hitbox, window, cx);
        }
    }

    /// Shows `mode`: the only place the mode changes after the list was made. Leaving the view (not a mode of the
    /// same view) marks it for its `leave` at the next paint; `enter` runs the new view's entry when asked to.
    pub(super) fn switch_mode(&mut self, mode: ViewMode, enter: bool, cx: &mut Context<FileList>) {
        let from = self.core.replace_mode(mode);
        let (old, new) = (ViewKind::of(from), ViewKind::of(mode));
        if old == new {
            return;
        }
        // A view entered again before the next paint was not left.
        self.views.mark_left(old, new);
        if enter {
            self.with_views(cx, |views, vcx, _| views.view_mut(new).enter(vcx, from));
        }
    }

    /// Calls `leave` of the views left since the last paint (one whose state was never made has nothing to leave).
    pub(super) fn leave_views(&mut self, window: &mut Window, cx: &mut Context<FileList>) {
        let left = self.views.take_left();
        for kind in ViewKind::ALL.into_iter().filter(|k| left & k.bit() != 0) {
            self.with_views(cx, |views, vcx, _| views.view_made(kind).map(|v| v.leave(vcx, window)));
        }
    }
}

/// The classic views' trait methods are the defaults, on the list's own grid.
impl ListView for super::view_states::ClassicState {
    /// Never called: the list paints its own rows, as their painting needs the whole list.
    fn paint(
        &mut self,
        _: &mut ViewMut<'_>,
        _: Bounds<Pixels>,
        _: FrameInfo,
        _: Hitbox,
        _: &mut Window,
        _: &mut Context<FileList>,
    ) {
    }
}
