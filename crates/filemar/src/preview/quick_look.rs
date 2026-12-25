//! Quick look (Space): a large preview over the list. The list keeps the keyboard, so the arrow keys move on through
//! the items and the preview follows; Space or Esc closes it, Enter opens the item (the window routes those
//! keys). Opening and closing fade and grow quickly unless Reduce motion is on. Types with a system
//! preview handler (Windows, macOS: PDF, Office, mail) are shown by it in a native window over the preview area.

use super::load::PreviewSource;
use super::model::{HasPreview, Preview};
use super::native::NativeSlot;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::widgets::Tooltip;
use filemar_fs::path::Item;
use filemar_i18n::t;
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{self, metrics as m, mix};
use gpui::{
    AnyElement, Context, EventEmitter, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window, div, hsla, px, size,
};
use std::time::Instant;

/// What the user asked quick look for; the window carries it out.
#[derive(Clone, Copy)]
pub(crate) enum QuickLookEvent {
    Close,
    Open,
}

pub(crate) struct QuickLook {
    open: bool,
    preview: Preview,
    /// The opening animation: started at, value then (0 = closed, 1 = open).
    anim: Option<(Instant, f32)>,
    /// Current value of the animation.
    t: f32,
    native: Option<NativeSlot>,
}

impl EventEmitter<QuickLookEvent> for QuickLook {}

impl HasPreview for QuickLook {
    fn preview(&mut self) -> &mut Preview {
        &mut self.preview
    }
}

impl QuickLook {
    /// Quick look of one window; attaches the system's preview host to `window` where there is one.
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let native = NativeSlot::attach(window, cx);
        QuickLook { open: false, preview: Preview::new(PreviewSource::System, cx), anim: None, t: 0.0, native }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Opens or closes (animated unless Reduce motion is on).
    pub(crate) fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }
        self.open = open;
        self.anim = Some((Instant::now(), self.t));
        cx.notify();
    }

    /// Shows `target` while open (closing keeps the last preview while it fades out).
    pub(crate) fn set_target(&mut self, target: Option<Item>, cx: &mut Context<Self>) {
        if self.open && self.preview.set_target(target) {
            cx.notify();
        }
    }

    /// Advances the animation; true while it runs.
    fn step(&mut self, reduced: bool) -> bool {
        let target = if self.open { 1.0 } else { 0.0 };
        let Some((start, from)) = self.anim else {
            self.t = target;
            return false;
        };
        let k = if reduced { 1.0 } else { start.elapsed().div_duration_f32(m::MOTION_FAST).min(1.0) };
        let eased = 1.0 - (1.0 - k) * (1.0 - k);
        self.t = from + (target - from) * eased;
        if k >= 1.0 {
            self.anim = None;
            self.t = target;
        }
        self.anim.is_some()
    }

    /// Puts the native preview over its area once quick look is fully open, else hides it.
    fn place_native(&mut self, window: &mut Window) {
        let visible = self.open && self.t >= 1.0;
        if let Some(native) = self.native.as_mut() {
            native.place(&mut self.preview, visible, window);
        }
    }

    fn header(&self, p: &'static theme::Palette, cx: &mut Context<Self>) -> AnyElement {
        let name = self.preview.target().map(|path| filemar_ui_base::format::path_title(path).into_owned());
        let caption = self.preview.caption();
        let mut left = div().flex().flex_1().min_w_0().items_center().gap(px(12.0)).pl(px(16.0));
        if let Some(name) = name {
            left = left.child(div().min_w_0().whitespace_nowrap().text_ellipsis_middle().child(name));
        }
        if let Some(caption) = caption {
            left =
                left.child(div().flex_none().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).child(caption));
        }
        let open = div()
            .id("ql_open")
            .flex()
            .items_center()
            .justify_center()
            .w(px(72.0))
            .h(px(28.0))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .bg(mix(p.popup, p.text, 0.06))
            .hover(|s| s.bg(mix(p.popup, p.text, 0.12)))
            .child(t("common.open"))
            .tooltip(Tooltip::text(Command::get(Cmd::Open).tooltip_as(t("common.open"), cx)))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(QuickLookEvent::Open)));
        let close = div()
            .id("ql_close")
            .flex()
            .items_center()
            .justify_center()
            .size(px(30.0))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .hover(|s| s.bg(mix(p.popup, p.text, 0.08)))
            .child("✕")
            .tooltip(Tooltip::text(Command::get(Cmd::QuickLook).tooltip_as(t("common.close"), cx)))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(QuickLookEvent::Close)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(44.0))
            .pr(px(11.0))
            .gap(px(8.0))
            .border_b_1()
            .border_color(p.divider)
            .child(left)
            .child(open)
            .child(close)
            .into_any_element()
    }
}

impl Render for QuickLook {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = SettingsStore::read(cx);
        let reduced = filemar_ui_base::anim::transitions_off(settings);
        let p = theme::palette(settings.appearance.theme, window, cx);
        if self.step(reduced) {
            filemar_ui_base::anim::request_frame(window, cx);
        }
        let k = self.t;
        if k <= 0.0 {
            self.preview.clear(window);
            if let Some(native) = self.native.as_mut() {
                native.hide();
            }
            return div().into_any_element();
        }
        let screen = window.viewport_size();
        let grow = 0.96 + 0.04 * k;
        let panel_size =
            size(screen.width * (m::QUICK_LOOK_SHARE * grow), screen.height * (m::QUICK_LOOK_SHARE * grow));
        let header = self.header(p, cx);
        let body = self.preview.body(t("preview.nothing_selected"), p, window, cx);
        // The native preview follows the area the body reserved.
        self.place_native(window);
        let panel = div()
            .id("quick_look")
            .flex()
            .flex_col()
            .w(panel_size.width)
            .h(panel_size.height)
            .rounded(px(m::RADIUS_OVERLAY as f32))
            .border_1()
            .dress(&p.surface(Part::Dialog, State::Rest))
            .opacity(k)
            .text_color(p.text)
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(div().flex_1().min_h_0().px(px(12.0)).pb(px(12.0)).child(body));
        div()
            .id("quick_look_dim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(hsla(0.0, 0.0, 0.0, 90.0 / 255.0 * k))
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(QuickLookEvent::Close)))
            .child(panel)
            .into_any_element()
    }
}
