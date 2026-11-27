//! The views behind one interface: [`ListView`] is implemented once per view (the classic views share one), and
//! [`view_of`] picks the one for a mode. [`FileList::switch_mode`] is the only place the mode changes; the view
//! that was left gets its `leave` at the next paint, which has the window.

use super::FileList;
use filemar_core::settings::ViewMode;
use gpui::{Bounds, Context, Hitbox, KeyDownEvent, Keystroke, Modifiers, Pixels, Window};

/// What a view did with a key.
pub(super) enum KeyUse {
    /// Taken: it goes no further.
    Used,
    /// Not taken, but the list's own keys stay off (the window's keymap may take it).
    Unused,
    /// Not taken: the list's own keys (navigation, type-ahead) come next.
    ListKeys,
}

pub(super) trait ListView: Sync {
    /// The view was switched to from `from` (a mode of another view).
    fn enter(&self, list: &mut FileList, from: ViewMode);
    /// The view was left: called once, at the first paint after that.
    fn leave(&self, list: &mut FileList, window: &mut Window);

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
}

/// Details, list, tiles and the icon views: the list's own grid.
struct Classic;

impl ListView for Classic {
    fn enter(&self, _: &mut FileList, _: ViewMode) {}

    fn leave(&self, _: &mut FileList, _: &mut Window) {}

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
    pub(super) fn switch_mode(&mut self, mode: ViewMode, enter: bool) {
        let (from, old, new) = (self.mode, ViewKind::of(self.mode), ViewKind::of(mode));
        self.mode = mode;
        if old == new {
            return;
        }
        // A view entered again before the next paint was not left.
        self.left = (self.left | old.bit()) & !new.bit();
        if enter {
            new.view().enter(self, from);
        }
    }

    /// Calls `leave` of the views left since the last paint.
    pub(super) fn leave_views(&mut self, window: &mut Window) {
        let left = std::mem::take(&mut self.left);
        for kind in ViewKind::ALL.into_iter().filter(|k| left & k.bit() != 0) {
            kind.view().leave(self, window);
        }
    }
}
