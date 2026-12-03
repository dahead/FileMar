//! Items added to the shelf fly from the list to where the shelf is (its command bar button, or the pinned panel's
//! header) on a gentle arc, shrinking as they go; when they land, the count on the button bumps once. Functional
//! motion (`filemar-ui` §4): it shows where the items went. With reduced motion, or when the shelf is not on screen,
//! nothing flies (the status bar says what happened instead).

use super::{Root, ShelfPart};
use crate::app::part::WinCx;
use crate::app_state::settings_store::SettingsStore;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, Context, IntoElement, ParentElement as _, Pixels, Point, Styled as _, Window, div, img,
    prelude::FluentBuilder as _, px,
};
use std::path::PathBuf;

pub(super) struct Flight {
    from: Point<Pixels>,
    to: Point<Pixels>,
    start: f64,
    /// The first item (its icon flies) and how many items fly.
    item: (PathBuf, bool),
    count: usize,
}

/// A flight at this frame: where the chip is, how large, what it shows.
struct Placed {
    at: Point<Pixels>,
    scale: f32,
    item: (PathBuf, bool),
    count: usize,
}

/// How high the arc rises above the higher of its two ends.
const ARC_RISE: f32 = 48.0;

impl ShelfPart {
    /// Starts a flight of `count` items (the first is `first`) from `from` (the list's cursor item; the list's middle
    /// when it is not shown) to the shelf; returns whether one started.
    pub(super) fn fly(
        &mut self,
        from: Option<Point<Pixels>>,
        first: (PathBuf, bool),
        count: usize,
        wcx: &mut WinCx<'_, '_>,
    ) -> bool {
        let settings = SettingsStore::read(wcx.cx);
        if filemar_ui_base::anim::transitions_off(settings) {
            return false;
        }
        let target = if wcx.read.tab_only() {
            None
        } else if settings.layout.shelf_pinned {
            self.panel.get().map(|b| Point::new(b.center().x, b.top() + px(m::TOOL_BUTTON / 2.0)))
        } else if wcx.read.command_bar_shown(wcx.cx) {
            self.button.get().map(|b| b.center())
        } else {
            None
        };
        let Some(to) = target else { return false };
        let from = from.unwrap_or_else(|| {
            let size = wcx.window.viewport_size();
            Point::new(size.width / 2.0, size.height / 2.0)
        });
        self.flights.push(Flight { from, to, start: filemar_ui_base::anim::now(), item: first, count });
        wcx.window.refresh();
        true
    }

    /// The scale of the count on the button: a short bump after items landed.
    pub(super) fn badge_scale(&self, window: &mut Window, cx: &mut Context<Root>) -> f32 {
        let Some(landed) = self.landed else { return 1.0 };
        let t = ((filemar_ui_base::anim::now() - landed) as f32 / m::MOTION_COLLAPSE.as_secs_f32()).clamp(0.0, 1.0);
        if t >= 1.0 {
            return 1.0;
        }
        filemar_ui_base::anim::request_frame(window, cx);
        1.0 + 0.35 * (t * std::f32::consts::PI).sin()
    }

    /// The flying items, over everything; finished flights end here (and make the count bump).
    pub(in crate::app) fn flights(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) -> Vec<AnyElement> {
        if self.flights.is_empty() {
            return Vec::new();
        }
        let now = filemar_ui_base::anim::now();
        let before = self.flights.len();
        self.flights.retain(|f| ((now - f.start) as f32) < m::SHELF_FLIGHT.as_secs_f32());
        if self.flights.len() < before {
            self.landed = Some(now);
            // The button sits in the cached command bar: it bumps when it is drawn again.
            cx.notify();
        }
        if self.flights.is_empty() {
            window.refresh();
            return Vec::new();
        }
        filemar_ui_base::anim::request_frame(window, cx);
        let placed: Vec<Placed> = self
            .flights
            .iter()
            .map(|f| {
                let t = ((now - f.start) as f32 / m::SHELF_FLIGHT.as_secs_f32()).clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - t).powi(3);
                Placed {
                    at: arc(f.from, f.to, eased),
                    scale: 1.0 - (1.0 - m::SHELF_FLIGHT_END_SCALE) * eased,
                    item: f.item.clone(),
                    count: f.count,
                }
            })
            .collect();
        placed.iter().map(|f| self.flying(f, p, window, cx)).collect()
    }

    /// One flying chip: the first item's icon, with the count when several fly.
    fn flying(&self, f: &Placed, p: &Palette, window: &mut Window, cx: &mut Context<Root>) -> AnyElement {
        let (at, scale, item, count) = (f.at, f.scale, &f.item, f.count);
        let icon_size = m::TILE_ICON * 0.5 * scale;
        // Asked for at its full size, drawn smaller: a size per frame would fill the icon cache.
        let icon = type_icon(item, m::TILE_ICON * 0.5, window, cx);
        let on_accent = if p.dark { gpui::black() } else { gpui::white() };
        let chip = m::TILE_ICON * 0.5 * scale + 2.0 * m::SHELF_PAD * scale;
        div()
            .absolute()
            .left(at.x - px(chip / 2.0))
            .top(at.y - px(chip / 2.0))
            .size(px(chip))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(m::RADIUS_OVERLAY as f32))
            .bg(p.popup)
            .border_1()
            .border_color(mix(p.divider, p.accent, 0.5))
            .shadow_md()
            .when_some(icon, |d, icon| d.child(img(icon.image).size(px(icon_size))))
            .when(count > 1, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(-m::SHELF_BADGE / 3.0))
                        .right(px(-m::SHELF_BADGE / 3.0))
                        .min_w(px(m::SHELF_BADGE))
                        .h(px(m::SHELF_BADGE))
                        .px(px(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(p.accent)
                        .text_color(on_accent)
                        .text_size(px(m::SHELF_BADGE_FONT))
                        .child(count.to_string()),
                )
            })
            .into_any_element()
    }
}

/// The point at `t` (0..1) on a quadratic curve from `from` to `to` that rises above both ends.
fn arc(from: Point<Pixels>, to: Point<Pixels>, t: f32) -> Point<Pixels> {
    let (fx, fy, tx, ty) = (f32::from(from.x), f32::from(from.y), f32::from(to.x), f32::from(to.y));
    let (cx, cy) = ((fx + tx) / 2.0, fy.min(ty) - ARC_RISE);
    let u = 1.0 - t;
    let x = u * u * fx + 2.0 * u * t * cx + t * t * tx;
    let y = u * u * fy + 2.0 * u * t * cy + t * t * ty;
    Point::new(px(x), px(y))
}

/// The item's type icon from the icon cache at `size` points; `None` while it is made.
fn type_icon(item: &(PathBuf, bool), size: f32, window: &Window, cx: &mut Context<Root>) -> Option<crate::icons::Icon> {
    let px_size = (size * window.scale_factor()).round() as u32;
    let (path, dir) = item;
    let ext = if *dir {
        String::new()
    } else {
        path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
    };
    let weak = cx.weak_entity();
    gpui::BorrowAppContext::update_global::<crate::icons::Icons, _>(cx, |icons, _| {
        let icon = icons.type_icon(&ext, *dir, px_size);
        if icon.is_none() {
            icons.wait_window(weak.entity_id());
        }
        icon
    })
}
