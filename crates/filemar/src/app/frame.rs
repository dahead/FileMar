//! The window's frame (the window has no system frame): resize handles along the edges, a thin border in the
//! active tab's folder color, the resize grip at the right end of the status bar, and the status bar as a second
//! handle to move the window (double click maximizes, like the title bar).

use super::Root;
use crate::glyphs::{self, Glyph};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::widgets::Tooltip;
use filemar_platform::WindowDrag;
use gpui::{
    AnyElement, App, ClickEvent, Context, CursorStyle, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, ResizeEdge, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

/// Whether the window shows its own frame (neither maximized nor full screen).
fn framed(window: &Window) -> bool {
    !window.is_maximized() && !window.is_fullscreen()
}

impl Root {
    /// Resize handles along the edges and corners, above everything else.
    pub(super) fn resize_edges(&self, window: &Window) -> Option<AnyElement> {
        if !framed(window) {
            return None;
        }
        let b = px(m::RESIZE_BORDER);
        let edge = |id: &'static str, e: ResizeEdge, cursor: CursorStyle| {
            div().id(id).absolute().cursor(cursor).on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                resize(window, cx, e);
            })
        };
        let layer = div()
            .absolute()
            .inset_0()
            .child(edge("edge_top", ResizeEdge::Top, CursorStyle::ResizeUpDown).top_0().left(b).right(b).h(b))
            .child(edge("edge_bottom", ResizeEdge::Bottom, CursorStyle::ResizeUpDown).bottom_0().left(b).right(b).h(b))
            .child(edge("edge_left", ResizeEdge::Left, CursorStyle::ResizeLeftRight).left_0().top(b).bottom(b).w(b))
            .child(edge("edge_right", ResizeEdge::Right, CursorStyle::ResizeLeftRight).right_0().top(b).bottom(b).w(b))
            .child(corner(edge("corner_tl", ResizeEdge::TopLeft, CursorStyle::ResizeUpLeftDownRight)).top_0().left_0())
            .child(
                corner(edge("corner_tr", ResizeEdge::TopRight, CursorStyle::ResizeUpRightDownLeft)).top_0().right_0(),
            )
            .child(
                corner(edge("corner_bl", ResizeEdge::BottomLeft, CursorStyle::ResizeUpRightDownLeft))
                    .bottom_0()
                    .left_0(),
            )
            .child(
                corner(edge("corner_br", ResizeEdge::BottomRight, CursorStyle::ResizeUpLeftDownRight))
                    .bottom_0()
                    .right_0(),
            );
        Some(layer.into_any_element())
    }

    /// The border around the window in the active tab's folder color (the divider color without one). Where the
    /// system draws the border (Windows 11) it gets the color instead (the system's own without a folder color).
    pub(super) fn window_border(&mut self, p: &Palette, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let shared = Shared::get(cx);
        let settings = &shared.settings;
        let color = if settings.folder_colors.is_empty() {
            None
        } else {
            settings.folder_colors.inherited(&self.tabs.active_tab().path)
        };
        if shared.platform.capabilities().system_border {
            let wanted = if window.is_fullscreen() { None } else { color.map(|c| [c.0, c.1, c.2]) };
            if self.chrome.border_sent != Some(wanted)
                && let Some(native) = native_window(window)
            {
                self.chrome.border_sent = Some(wanted);
                shared.platform.set_window_border_color(native, wanted);
            }
            return None;
        }
        if !framed(window) {
            return None;
        }
        let color = color.map_or(p.divider, crate::tabs::menu::rgb);
        Some(div().absolute().inset_0().border_1().border_color(color).into_any_element())
    }

    /// Makes `bar` (the status bar) a handle that moves the window; double click maximizes.
    pub(super) fn move_handle(
        &self,
        bar: Stateful<gpui::Div>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        if window.is_fullscreen() {
            return bar;
        }
        bar.on_mouse_down(MouseButton::Left, cx.listener(|root, _, _, _| root.chrome.title_move = true))
            .on_mouse_up(MouseButton::Left, cx.listener(|root, _, _, _| root.chrome.title_move = false))
            .on_mouse_move(cx.listener(|root, _, window, cx| {
                if std::mem::take(&mut root.chrome.title_move) {
                    drag(window, cx, WindowDrag::Move, |window| window.start_window_move());
                }
            }))
            .on_click(|e: &ClickEvent, window, cx| {
                if e.click_count() == 2 {
                    toggle_maximized(window, cx);
                }
            })
    }

    /// Maximize / restore as the status bar's double click does it (also for the self-test).
    pub(crate) fn toggle_maximized(&self, window: &mut Window, cx: &App) {
        toggle_maximized(window, cx);
    }

    /// The resize grip at the right end of the status bar (only for a framed window).
    pub(super) fn resize_grip(&self, p: &Palette, window: &Window) -> Option<AnyElement> {
        if !framed(window) {
            return None;
        }
        let grip = div()
            .id("resize_grip")
            .absolute()
            .right_0()
            .bottom_0()
            .size(px(m::RESIZE_GRIP))
            .cursor(CursorStyle::ResizeUpLeftDownRight)
            .tooltip(Tooltip::text(filemar_core::i18n::t("window.resize_window")))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                cx.stop_propagation();
                resize(window, cx, ResizeEdge::BottomRight);
            })
            .child(glyphs::glyph(Glyph::Grip, m::RESIZE_GRIP, p.text_secondary));
        Some(grip.into_any_element())
    }
}

/// Resizes the window at `edge` with the pressed left button.
fn resize(window: &mut Window, cx: &App, edge: ResizeEdge) {
    let to = match edge {
        ResizeEdge::Top => WindowDrag::Top,
        ResizeEdge::Bottom => WindowDrag::Bottom,
        ResizeEdge::Left => WindowDrag::Left,
        ResizeEdge::Right => WindowDrag::Right,
        ResizeEdge::TopLeft => WindowDrag::TopLeft,
        ResizeEdge::TopRight => WindowDrag::TopRight,
        ResizeEdge::BottomLeft => WindowDrag::BottomLeft,
        ResizeEdge::BottomRight => WindowDrag::BottomRight,
    };
    drag(window, cx, to, |window| window.start_window_resize(edge));
}

/// Moves or resizes the window with the pressed left button: through the platform where GPUI's own call does
/// nothing (Windows), else with `toolkit`.
fn drag(window: &mut Window, cx: &App, to: WindowDrag, toolkit: impl FnOnce(&mut Window)) {
    let native = native_window(window);
    if !native.is_some_and(|native| Shared::get(cx).platform.begin_window_drag(native, to)) {
        toolkit(window);
    }
}

fn corner(d: Stateful<gpui::Div>) -> Stateful<gpui::Div> {
    d.size(px(m::RESIZE_BORDER * 2.0))
}

/// Whether the system itself maximizes and restores on the caption button and the title bar's double click.
pub(super) fn system_caption(cx: &App) -> bool {
    Shared::get(cx).platform.capabilities().system_caption
}

/// Maximizes the window, or restores it when it is maximized. For places the system does not handle itself (the
/// status bar; title bar and caption button where `system_caption` is off): GPUI's `zoom_window` toggles on X11
/// and Wayland but only ever maximizes on Windows, so the platform gets the first say.
pub(super) fn toggle_maximized(window: &mut Window, cx: &App) {
    let done = native_window(window).is_some_and(|native| Shared::get(cx).platform.toggle_maximized(native));
    if !done {
        window.zoom_window();
    }
}

/// The native handles of `window` for platform calls that need them (border color, drop target).
pub(crate) fn native_window(window: &Window) -> Option<filemar_platform::NativeWindow> {
    use raw_window_handle::HasDisplayHandle as _;
    let handle = raw_window_handle::HasWindowHandle::window_handle(window).ok()?.as_raw();
    let display = window.display_handle().ok()?.as_raw();
    Some(filemar_platform::NativeWindow { window: handle, display })
}
