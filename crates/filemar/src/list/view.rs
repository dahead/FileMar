//! The views behind one interface: [`ListView`] is implemented once per view (the classic views share one), and
//! [`view_of`] picks the one for a mode. [`FileList::switch_mode`] is the only place the mode changes; the view
//! that was left gets its `leave` at the next paint, which has the window.

use super::FileList;
use super::geom::{Rect, V2};
use filemar_core::settings::ViewMode;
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
    pub target: Option<PathBuf>,
    /// The view's own drop highlight changed (the list's drop row is compared by the list).
    pub changed: bool,
}

/// A view's own tooltip: where it points (window coordinates), an id that tells tips apart, and its text.
pub(super) struct ViewTip {
    pub rect: Rect,
    pub id: (&'static str, usize),
    pub text: SharedString,
}

pub(super) trait ListView: Sync {
    /// The view was switched to from `from` (a mode of another view).
    fn enter(&self, list: &mut FileList, from: ViewMode, cx: &mut Context<FileList>);
    /// The view was left: called once, at the first paint after that.
    fn leave(&self, list: &mut FileList, window: &mut Window, cx: &mut Context<FileList>);

    /// Paints a frame and registers the view's mouse listeners for it.
    fn paint(
        &self,
        list: &mut FileList,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut Context<FileList>,
    );

    fn key_down(
        &self,
        _list: &mut FileList,
        _event: &KeyDownEvent,
        _window: &mut Window,
        _cx: &mut Context<FileList>,
    ) -> KeyUse {
        KeyUse::ListKeys
    }

    fn key_up(&self, _list: &mut FileList, _ks: &Keystroke, _cx: &mut Context<FileList>) {}

    fn modifiers(&self, _list: &mut FileList, _mods: Modifiers, _cx: &mut Context<FileList>) {}

    /// Type-ahead with the text typed so far; returns whether the view took it (else the list's rows are searched).
    fn type_ahead(
        &self,
        _list: &mut FileList,
        _prefix: &str,
        _skip_current: bool,
        _cx: &mut Context<FileList>,
    ) -> bool {
        false
    }

    /// The row under window point `p`.
    fn row_at(&self, list: &FileList, p: V2) -> Option<usize> {
        list.grid_row_at(p)
    }

    /// A file drag is over window point `p` of a list that takes drops: the view marks its drop target.
    fn drag_over(&self, list: &mut FileList, p: V2, dragged: &[PathBuf], _cx: &mut Context<FileList>) -> DragOver {
        DragOver { target: list.grid_drop_target(p, dragged, FileList::grid_hit), changed: false }
    }

    /// The drag left or ended (or the list refuses drops): the view's drop highlight goes; returns whether it had one.
    fn drag_left(&self, _list: &mut FileList, _cx: &mut Context<FileList>) -> bool {
        false
    }

    /// Where a context menu opened with the keyboard appears (window coordinates).
    fn context_anchor(&self, list: &FileList) -> Option<Point<Pixels>> {
        list.cursor_anchor()
    }

    /// Window position of the view's top left corner in the last paint.
    fn origin(&self, list: &FileList) -> (f32, f32) {
        list.grid_origin()
    }

    /// The view's own tooltip, if one is to show.
    fn tip(&self, _list: &FileList) -> Option<ViewTip> {
        None
    }

    /// The tooltip of item `item` (a shortened name).
    fn item_tip(&self, list: &FileList, item: u32) -> SharedString {
        SharedString::from(list.display_name(item as usize).to_owned())
    }

    /// One zoom step; returns whether this view owns zoom – then it never falls through to the icon sizes, also at
    /// its limit when nothing changed.
    fn zoom(&self, _list: &mut FileList, _larger: bool, _cx: &mut Context<FileList>) -> bool {
        false
    }

    /// Whether a zoom step changes anything, for a view that owns zoom; `None` leaves it to the icon sizes.
    fn can_zoom(&self, _list: &FileList, _larger: bool) -> Option<bool> {
        None
    }
}

/// Details, list, tiles and the icon views: the list's own grid.
struct Classic;

impl ListView for Classic {
    fn enter(&self, _: &mut FileList, _: ViewMode, _: &mut Context<FileList>) {}

    fn leave(&self, _: &mut FileList, _: &mut Window, _: &mut Context<FileList>) {}

    fn paint(&self, list: &mut FileList, b: Bounds<Pixels>, h: Hitbox, w: &mut Window, cx: &mut Context<FileList>) {
        list.paint_classic(b, h, w, cx);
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

    fn view(self) -> &'static dyn ListView {
        match self {
            Self::Classic => &Classic,
            Self::Scape => &super::scape::ScapeView,
            Self::Timeline => &super::timeline::TimelineView,
            Self::Metro => &super::metro::MetroView,
            Self::Fps => &super::fps::FpsView,
            Self::Plat => &super::plat::PlatView,
            Self::Space => &super::space::SpaceView,
            Self::Calendar => &super::calendar::CalendarView,
            Self::Library => &super::library::LibraryView,
        }
    }

    fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// The view that shows `mode`.
pub(super) fn view_of(mode: ViewMode) -> &'static dyn ListView {
    ViewKind::of(mode).view()
}

impl FileList {
    /// Shows `mode`: the only place the mode changes after the list was made. Leaving the view (not a mode of the
    /// same view) marks it for its `leave` at the next paint; `enter` runs the new view's entry when asked to.
    pub(super) fn switch_mode(&mut self, mode: ViewMode, enter: bool, cx: &mut Context<FileList>) {
        let from = self.core.replace_mode(mode);
        let (old, new) = (ViewKind::of(from), ViewKind::of(mode));
        if old == new {
            return;
        }
        // A view entered again before the next paint was not left.
        self.left = (self.left | old.bit()) & !new.bit();
        if enter {
            new.view().enter(self, from, cx);
        }
    }

    /// Calls `leave` of the views left since the last paint.
    pub(super) fn leave_views(&mut self, window: &mut Window, cx: &mut Context<FileList>) {
        let left = std::mem::take(&mut self.left);
        for kind in ViewKind::ALL.into_iter().filter(|k| left & k.bit() != 0) {
            kind.view().leave(self, window, cx);
        }
    }
}
