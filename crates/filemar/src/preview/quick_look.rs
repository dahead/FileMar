//! Quick look (Space): a large preview over the list. The list keeps the keyboard, so the arrow keys move on through
//! the items and the preview follows; Space or Esc closes it, Enter opens the item (the window routes those keys,
//! `app/preview.rs`). Opening and closing fade and grow quickly unless Reduce motion is on. Types with a system
//! preview handler (Windows: PDF, Office, mail) are shown by it in a native window over the preview area.

use super::{Content, HasPreview, Preview};
use crate::commands::{Cmd, with_shortcut};
use crate::shared::Shared;
use crate::theme::{self, metrics as m, mix};
use crate::widgets::Tooltip;
use filemar_core::i18n::t;
use filemar_platform::preview_host::{PixelRect, PreviewHost};
use gpui::{
    AnyElement, Bounds, Context, EventEmitter, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Pixels, Render, StatefulInteractiveElement as _, Styled as _, Task, Window, div, hsla, px, size,
};
use std::path::PathBuf;
use std::time::Instant;

/// What the user asked quick look for; the window carries it out.
pub enum QuickLookEvent {
    Close,
    Open,
}

pub struct QuickLook {
    open: bool,
    preview: Preview,
    /// The opening animation: started at, value then (0 = closed, 1 = open).
    anim: Option<(Instant, f32)>,
    /// Current value of the animation.
    t: f32,
    host: Option<Box<dyn PreviewHost>>,
    _host_pump: Option<Task<()>>,
}

impl EventEmitter<QuickLookEvent> for QuickLook {}

impl HasPreview for QuickLook {
    fn preview(&mut self) -> &mut Preview {
        &mut self.preview
    }
}

impl QuickLook {
    /// Quick look of one window; attaches the system's preview host to `window` where there is one.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let platform = Shared::get(cx).platform;
        let (host, pump) = attach_host(platform, window, cx);
        QuickLook { open: false, preview: Preview::new(platform, true, cx), anim: None, t: 0.0, host, _host_pump: pump }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens or closes (animated unless Reduce motion is on).
    pub fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }
        self.open = open;
        self.anim = Some((Instant::now(), self.t));
        cx.notify();
    }

    /// Shows `target` while open (closing keeps the last preview while it fades out).
    pub fn set_target(&mut self, target: Option<(PathBuf, bool)>, cx: &mut Context<Self>) {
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
        let k = if reduced { 1.0 } else { (start.elapsed().as_secs_f32() / m::MOTION_FAST).min(1.0) };
        let eased = 1.0 - (1.0 - k) * (1.0 - k);
        self.t = from + (target - from) * eased;
        if k >= 1.0 {
            self.anim = None;
            self.t = target;
        }
        self.anim.is_some()
    }

    /// Puts the native preview over `area` once quick look is fully open, else hides it.
    fn place_native(&mut self, area: Option<Bounds<Pixels>>, scale: f32) {
        let Some(host) = self.host.as_mut() else { return };
        self.preview.native_state = host.state();
        match (area.filter(|_| self.open && self.t >= 1.0), self.preview.target()) {
            (Some(area), Some(path)) => host.show(path, pixel_rect(area, scale)),
            _ => host.hide(),
        }
    }

    fn header(&self, p: &'static theme::Palette, cx: &mut Context<Self>) -> AnyElement {
        let name = self
            .preview
            .target()
            .map(|path| path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy()).into_owned());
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
            .child(t("Open"))
            .tooltip(Tooltip::text(with_shortcut(t("Open"), Cmd::Open)))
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
            .tooltip(Tooltip::text(with_shortcut(t("Close"), Cmd::QuickLook)))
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
        let shared = Shared::get(cx);
        let reduced = crate::anim::transitions_off(&shared.settings);
        let p = theme::palette(shared.settings.theme, window);
        if self.step(reduced) {
            crate::anim::request_frame(window, cx);
        }
        let k = self.t;
        if k <= 0.0 {
            self.preview.clear(window);
            self.place_native(None, 1.0);
            return div().into_any_element();
        }
        let screen = window.viewport_size();
        let grow = 0.96 + 0.04 * k;
        let panel_size =
            size(screen.width * (m::QUICK_LOOK_SHARE * grow), screen.height * (m::QUICK_LOOK_SHARE * grow));
        let header = self.header(p, cx);
        let body = self.preview.body(t("Nothing selected"), p, window, cx);
        // After this frame's layout: the native preview follows the reserved area.
        let area = self.preview.native_area();
        if area.is_none() && matches!(self.preview.content, Content::Native) {
            // The area is known after this frame's layout.
            window.request_animation_frame();
        }
        let scale = window.scale_factor();
        self.place_native(area, scale);
        let panel = div()
            .id("quick_look")
            .flex()
            .flex_col()
            .w(panel_size.width)
            .h(panel_size.height)
            .rounded(px(m::RADIUS_OVERLAY as f32))
            .bg(p.popup)
            .border_1()
            .border_color(p.divider)
            .shadow_lg()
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

/// The system's preview host for `window` (Windows); its state changes repaint quick look.
fn attach_host(
    platform: &'static dyn filemar_platform::Platform,
    window: &mut Window,
    cx: &mut Context<QuickLook>,
) -> (Option<Box<dyn PreviewHost>>, Option<Task<()>>) {
    use futures::StreamExt as _;
    use raw_window_handle::{HasDisplayHandle as _, HasWindowHandle as _};
    let (Ok(w), Ok(d)) = (window.window_handle(), window.display_handle()) else { return (None, None) };
    let native = filemar_platform::NativeWindow { window: w.as_raw(), display: d.as_raw() };
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
    let repaint: filemar_platform::Repaint = std::sync::Arc::new(move || {
        let _ = tx.unbounded_send(());
    });
    let host = platform.attach_preview_host(native, repaint);
    if host.is_none() {
        return (None, None);
    }
    let pump = cx.spawn(async move |this, cx| {
        while rx.next().await.is_some() {
            while rx.try_recv().is_ok() {}
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        }
    });
    (host, Some(pump))
}

/// `rect` (window pixels) in physical pixels of the window's client area.
fn pixel_rect(rect: Bounds<Pixels>, scale: f32) -> PixelRect {
    let x0 = (f32::from(rect.origin.x) * scale).round();
    let y0 = (f32::from(rect.origin.y) * scale).round();
    let x1 = (f32::from(rect.origin.x + rect.size.width) * scale).round();
    let y1 = (f32::from(rect.origin.y + rect.size.height) * scale).round();
    PixelRect { x: x0 as i32, y: y0 as i32, width: (x1 - x0) as i32, height: (y1 - y0) as i32 }
}
