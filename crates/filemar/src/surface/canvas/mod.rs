//! A canvas surface (API 0.9, `abi::canvas`): the plugin's newest display list painted on a GPUI canvas
//! ([`paint`]), the hit areas of its items ([`hit`]) and the user's input for the plugin ([`input`]). Items with a
//! target are filemar's items: selected with a click (marked with the accent), opened with a double click, their
//! context menu the window's. Nothing is painted while no new list comes; the window paints again when one does.

mod bench;
mod hit;
mod input;
mod paint;

use super::{Body, SurfaceView};
use crate::plugins::surfaces::canvas;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::widgets::Tooltip;
use filemar_plugin_api::abi::CANVAS_PAINT_MAX;
use filemar_plugin_api::canvas::DisplayList;
use filemar_plugin_host::client::{CanvasEvent, CanvasInput, Event, LogLevel};
use gpui::{
    AnyElement, App, BorderStyle, Bounds, ContentMask, Context, Hitbox, HitboxBehavior, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, RenderImage, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, point, px, quad, size,
};
use hit::HitArea;
use std::collections::HashMap;
use std::sync::Arc;

pub(super) struct CanvasPane {
    /// The pointer's moves are told while no button is held too.
    hover: bool,
    /// The list of the last paint and the hit areas of its items (bottom to top), in the canvas's coordinates.
    list: Option<Arc<DisplayList>>,
    hits: Vec<HitArea>,
    /// The canvas's top left corner in the window at the last paint.
    origin: [f32; 2],
    /// What the plugin last heard: the size and scale, whether animations should be calm, whether the canvas has
    /// the keyboard.
    told_size: Option<[f32; 3]>,
    told_reduced: Option<bool>,
    told_focus: bool,
    /// The buttons that went down over the canvas and are held (`BUTTON_*`).
    pressed: u32,
    /// The hit area (index) whose tooltip shows.
    tip: Option<usize>,
    /// The targets of the selected items, and the one clicked last.
    selected: Vec<String>,
    focused: Option<String>,
    /// Counts the selection's changes; one is told when no newer one came during the rest.
    changes: u64,
    /// The images of the last paint, so a replaced one leaves the window's atlas.
    painted: HashMap<String, Arc<RenderImage>>,
    faded: HashMap<(usize, u8), paint::Faded>,
    /// The version of the canvas whose list was logged as too large.
    logged: u64,
}

impl CanvasPane {
    pub(super) fn new(hover: bool) -> Self {
        CanvasPane {
            hover,
            list: None,
            hits: Vec::new(),
            origin: [0.0; 2],
            told_size: None,
            told_reduced: None,
            told_focus: false,
            pressed: 0,
            tip: None,
            selected: Vec::new(),
            focused: None,
            changes: 0,
            painted: HashMap::new(),
            faded: HashMap::new(),
            logged: 0,
        }
    }

    /// The hit of the item of a hit area.
    fn hit_of(&self, area: &HitArea) -> Option<&filemar_plugin_api::canvas::Hit> {
        self.list.as_ref()?.items.get(area.item)?.hit.as_ref()
    }
}

impl SurfaceView {
    pub(super) fn canvas(&mut self) -> &mut CanvasPane {
        match &mut self.body {
            Body::Canvas(pane) => pane,
            _ => unreachable!("only a canvas surface has a canvas pane"),
        }
    }

    /// Tells the plugin about its canvas in this window.
    pub(super) fn canvas_tell(&self, input: CanvasInput, cx: &App) {
        let event = CanvasEvent { surface: self.def.key.id.clone(), window: self.window.clone(), input };
        self.tell(Event::Canvas(event), cx);
    }

    pub(super) fn render_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // A change of the focus or of the motion setting renders the window again.
        let reduced = crate::anim::transitions_off(&Shared::get(cx).settings);
        let focused = self.focus.is_focused(window);
        let pane = self.canvas();
        let motion = (pane.told_reduced != Some(reduced)).then_some(reduced);
        let focus = (pane.told_focus != focused).then_some(focused);
        (pane.told_reduced, pane.told_focus) = (Some(reduced), focused);
        if let Some(reduced) = motion {
            self.canvas_tell(CanvasInput::Motion(reduced), cx);
        }
        if let Some(focused) = focus {
            self.canvas_tell(CanvasInput::Focus(focused), cx);
        }
        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
        let view = cx.entity();
        let element = gpui::canvas(
            move |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| view.update(cx, |v, cx| v.paint_canvas(bounds, hitbox, p, window, cx)),
        )
        .size_full();
        let mut root = div().relative().size_full().overflow_hidden().child(element);
        let pane = self.canvas();
        let tip = pane.tip.and_then(|at| pane.hits.get(at)).and_then(|area| {
            let text = pane.hit_of(area).map(|h| h.tooltip.clone()).filter(|t| !t.is_empty())?;
            Some((area.bounds(), area.item, text))
        });
        if let Some((b, item, text)) = tip {
            let overlay = div().absolute().left(px(b.x)).top(px(b.y)).w(px(b.w)).h(px(b.h));
            root = root.child(overlay.id(("canvas_tip", item)).tooltip(Tooltip::text(SharedString::from(text))));
        }
        root.into_any_element()
    }

    fn paint_canvas(
        &mut self,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = self.def.key.clone();
        let shown = canvas::shown(&key, &self.window);
        let scale = window.scale_factor();
        let told = [f32::from(bounds.size.width), f32::from(bounds.size.height), scale];
        let pane = self.canvas();
        let resized = pane.told_size != Some(told);
        pane.told_size = Some(told);
        // A replaced or removed image, and faded copies of images gone, leave the window's atlas.
        for (id, old) in &pane.painted {
            if shown.images.get(id).is_none_or(|new| !Arc::ptr_eq(new, old)) {
                let _ = window.drop_image(old.clone());
            }
        }
        pane.painted.clone_from(&shown.images);
        pane.faded.retain(|_, (source, copy)| {
            let keep = shown.images.values().any(|i| Arc::ptr_eq(i, source));
            if !keep {
                let _ = window.drop_image(copy.clone());
            }
            keep
        });
        let origin = [f32::from(bounds.origin.x), f32::from(bounds.origin.y)];
        pane.origin = origin;
        let mut painting = paint::Painting {
            origin,
            palette: p,
            images: &shown.images,
            moved: &shown.moved,
            plugin: &key.plugin,
            faded: &mut pane.faded,
        };
        let mask = Some(ContentMask { bounds });
        let painted = match &shown.list {
            Some(list) => window.with_content_mask(mask, |window| painting.paint(list, bounds, window, cx)),
            None => {
                window.paint_quad(quad(
                    bounds,
                    px(0.0),
                    p.content,
                    px(0.0),
                    gpui::transparent_black(),
                    BorderStyle::Solid,
                ));
                paint::Painted { hits: Vec::new(), elements: 0 }
            }
        };
        pane.hits = painted.hits;
        pane.list = shown.list;
        if pane.tip.is_some_and(|at| at >= pane.hits.len()) {
            pane.tip = None;
        }
        // The selected items: one accent frame around all the hit areas of a selected target.
        let mut marks: Vec<(&str, hit::Area)> = Vec::new();
        for area in &pane.hits {
            let Some(h) = pane.hit_of(area).filter(|h| !h.target.is_empty() && pane.selected.contains(&h.target))
            else {
                continue;
            };
            match marks.iter_mut().find(|(t, _)| *t == h.target) {
                Some((_, around)) => *around = around.union(&area.bounds()),
                None => marks.push((&h.target, area.bounds())),
            }
        }
        let marks: Vec<hit::Area> = marks.into_iter().map(|(_, a)| a).collect();
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for a in marks {
                let b = Bounds {
                    origin: point(px(origin[0] + a.x - 2.0), px(origin[1] + a.y - 2.0)),
                    size: size(px(a.w + 4.0), px(a.h + 4.0)),
                };
                let fill = gpui::Rgba { a: 0.15, ..p.accent };
                window.paint_quad(quad(b, px(m::RADIUS_CONTROL as f32), fill, px(2.0), p.accent, BorderStyle::Solid));
            }
        });
        let over = painted.elements > CANVAS_PAINT_MAX && pane.logged != shown.version;
        if over {
            pane.logged = shown.version;
        }
        if resized {
            self.canvas_tell(CanvasInput::Size { width: told[0], height: told[1], scale }, cx);
        }
        if over {
            let text = format!(
                "The canvas “{}” holds {} elements; the first {CANVAS_PAINT_MAX} are painted.",
                key.id, painted.elements
            );
            Shared::get(cx).plugins.push_log(key.plugin.clone(), LogLevel::Warn, text);
        }
        self.canvas_listeners(hitbox, window, cx);
    }
}
