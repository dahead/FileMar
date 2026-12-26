//! The veil a context menu lays over the window: everything but the menu and what it is about turns soft and pale. It
//! fades in when the menu opens and out when it closed, and is left out where decorative transitions are.

use crate::app_state::settings_store::SettingsStore;
use crate::widgets::context_press::MenuSubject;
use filemar_ui_base::anim::{self, Anim, Motion};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, App, ClearArea, Corners, Hsla, IntoElement as _, ParentElement as _, Styled as _, Veil, canvas, div, px,
};
use gpui_popup::Layer;

/// How far the veil smears details, in logical pixels: text can still be recognized as text.
const BLUR: f32 = 1.4;
/// How strongly the veil tints the window, on dark and on light grounds.
const TINT_ON_DARK: f32 = 0.30;
const TINT_ON_LIGHT: f32 = 0.38;

#[derive(Default)]
pub(super) struct MenuVeil {
    /// What the last context menu was about; kept while the veil fades out.
    about: MenuSubject,
    /// From 0 (no veil) to 1.
    strength: Anim,
}

impl MenuVeil {
    /// A context menu about `about` opened.
    pub(super) fn lay(&mut self, about: MenuSubject, cx: &App) {
        self.about = about;
        self.strength.set(1.0, anim::now(), fade(cx));
    }

    /// No context menu is open any more.
    pub(super) fn lift(&mut self, cx: &App) {
        self.strength.set(0.0, anim::now(), fade(cx));
    }

    /// The veil over the window, below the menus; a child of the window's root before them.
    pub(super) fn overlay(&self, p: &'static Palette, cx: &App) -> Option<AnyElement> {
        if anim::transitions_off(SettingsStore::read(cx)) {
            return None;
        }
        let (now, duration) = (anim::now(), fade(cx));
        let (strength, moving) = (self.strength.get(now, duration), self.strength.is_moving(now, duration));
        if strength <= 0.0 && !moving {
            return None;
        }
        let veil = Veil { blur: px(BLUR), tint: tint(p), clear: self.clear_areas(p) };
        let picture = canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                window.paint_veil(bounds, &veil);
                if moving {
                    anim::request_frame(window, cx);
                }
            },
        );
        let over_window = div().absolute().top_0().left_0().size_full().opacity(strength).child(picture.size_full());
        Some(Layer::WINDOW.popup().deferred(over_window).into_any_element())
    }

    /// What the menu is about, with the corners of highlights.
    fn clear_areas(&self, p: &Palette) -> Vec<ClearArea> {
        let corner_radii = Corners::all(px(p.control_radius()));
        self.about.areas().iter().map(|area| ClearArea { bounds: area.bounds(), corner_radii }).collect()
    }
}

/// How long the veil takes to appear and to go.
fn fade(cx: &App) -> f32 {
    Motion::of(SettingsStore::read(cx)).duration(m::MOTION_MOVE)
}

/// The window's own ground, so that what lies beneath sinks into it.
fn tint(p: &Palette) -> Hsla {
    Hsla::from(p.window).opacity(p.brightness.dark_or(TINT_ON_DARK, TINT_ON_LIGHT))
}
