//! The icons of a window's bars (tabs, address bar, navigation pane), which come into view as one: when the window
//! opens they are held back briefly and fade in together, whatever bar they are in ([`BarReveal`], one per window, as
//! a list's icons do by their [`IconReveal`]). One that arrives later fades in over the glyph drawn in its place
//! ([`BarIcon`]).

use super::Icons;
use super::images::Icon;
use crate::app_state::settings_store::SettingsStore;
use filemar_ui_base::anim::{self, Motion};
use filemar_view::icon::{Entrance, IconReveal, Thumbnail};
use gpui::{
    AnyElement, App, BorrowAppContext as _, EntityId, IntoElement as _, ParentElement as _, Styled as _, Window, div,
    img, px,
};

/// How the icons of one window's bars come into view.
#[derive(Default)]
pub(super) struct BarReveal {
    reveal: IconReveal,
    /// The frame being drawn: what its bars found so far.
    frame: Option<BarFrame>,
}

/// One frame of a window.
struct BarFrame {
    /// Its time on the animation clock.
    at: f64,
    /// A bar asked for an icon.
    drew: bool,
    /// One was not ready.
    missed: bool,
}

impl BarReveal {
    /// A frame begins at `now`: the last one is over, and what its bars found counts.
    fn begin(&mut self, now: f64) {
        if let Some(last) = self.frame.replace(BarFrame { at: now, drew: false, missed: false }) {
            self.reveal = self.reveal.painted(last.drew, last.missed, last.at, now);
        }
    }
}

/// What a bar shows for an icon in one frame.
pub(crate) enum BarIcon {
    /// The icon, this visible (0…1), over what stood in for it, as visible as `under`.
    Here { icon: Icon, visible: f32, under: f32 },
    /// Something that stands in for it, this visible.
    StandIn(f32),
}

impl BarIcon {
    /// One that is there at once, as the ghost of a dragged tab shows it.
    pub(crate) fn at_once(icon: Option<Icon>) -> BarIcon {
        icon.map_or(BarIcon::StandIn(1.0), |icon| BarIcon::Here { icon, visible: 1.0, under: 0.0 })
    }

    /// `icon` as `entrance` brings it into view.
    fn entering(icon: Option<Icon>, entrance: Entrance) -> BarIcon {
        match icon {
            Some(icon) => {
                let (visible, under) = (entrance.image(icon.arrived), entrance.under(icon.arrived, None));
                BarIcon::Here { icon, visible, under }
            }
            None => BarIcon::StandIn(entrance.stand_in(&Thumbnail::Unasked)),
        }
    }

    /// Whether it is still coming into view.
    fn fades(&self) -> bool {
        match self {
            BarIcon::Here { visible, .. } | BarIcon::StandIn(visible) => *visible < 1.0,
        }
    }

    /// The icon in a box of `size` points, over `stand_in` until it has come into view.
    pub(crate) fn element(self, size: f32, stand_in: impl FnOnce() -> AnyElement) -> AnyElement {
        let (icon, below) = match self {
            BarIcon::Here { icon, visible, under } => (Some((icon, visible)), under),
            BarIcon::StandIn(visible) => (None, visible),
        };
        let below = (below > 0.0).then(|| div().absolute().inset_0().opacity(below).child(stand_in()));
        let icon = icon.map(|(icon, visible)| img(icon.image).absolute().inset_0().size(px(size)).opacity(visible));
        div().relative().flex_none().size(px(size)).children(below).children(icon).into_any_element()
    }
}

impl Icons {
    /// The time since when the bars of the window drawn last hold back arriving icons, while they come into view.
    pub(crate) fn coming_since(&self) -> Option<f64> {
        self.bars.get(&self.drawn?)?.reveal.coming_since(anim::now())
    }
}

/// The window with the root `root` begins to draw a frame.
pub(crate) fn begin_frame(root: EntityId, cx: &mut App) {
    cx.update_global::<Icons, _>(|icons, _| {
        icons.drawn = Some(root);
        icons.bars.entry(root).or_default().begin(anim::now());
    });
}

/// The icon a bar of the window with the root `root` shows, looked up by `find`. While icons are held back or fade
/// in, the bar asks for the next frame; it is drawn again when an icon that is not ready arrives.
pub(crate) fn bar_icon(
    root: EntityId,
    find: impl FnOnce(&mut Icons) -> Option<Icon>,
    window: &mut Window,
    cx: &mut App,
) -> BarIcon {
    let motion = Motion::of(SettingsStore::read(cx));
    let (shown, moves) = cx.update_global::<Icons, _>(|icons, _| {
        let (icon, missed) = icons.look_up(find);
        if missed {
            icons.wait_window(root);
        }
        let bars = icons.bars.entry(root).or_default();
        let now = match &mut bars.frame {
            Some(frame) => {
                frame.drew = true;
                frame.missed |= missed;
                frame.at
            }
            None => anim::now(),
        };
        let entrance = Entrance::new(bars.reveal, now, motion);
        let shown = BarIcon::entering(icon, entrance);
        let moves = shown.fades() || entrance.moves();
        (shown, moves)
    });
    if moves {
        anim::request_frame(window, cx);
    }
    shown
}
