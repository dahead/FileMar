//! Own title bar (client-side decorations) with the tabs: free space moves the window, a double click on it
//! maximizes; caption buttons on the right (Windows 11 layout), or the system's own on the left (macOS). On Windows the system handles the
//! marked areas itself (moving, snap layouts on the maximize button); elsewhere the window asks the compositor.

use super::Root;
use super::frame;
use super::frame::{Frame, system_caption, toggle_maximized};
use super::part::WinCx;
use super::window_link;
use super::window_link::WindowLink;
use crate::commands::{Cmd, Command};
use crate::glyphs::{self, Glyph};
use crate::tabs::geometry::Strip;
use crate::widgets::Tooltip;
use filemar_i18n::t;
use filemar_platform::CaptionButtons;
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Rgba, StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div,
    prelude::FluentBuilder as _, px,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Caption {
    Minimize,
    Maximize,
    Close,
}

/// The strip the tab bar takes in the title bar (window points): between the left gap and the caption buttons.
pub(super) fn tab_area(window: &Window) -> Strip {
    let width = f32::from(window.viewport_size().width);
    // A fullscreen window has no buttons, whoever draws them.
    let (left, captions) = match filemar_platform::current().capabilities().caption_buttons {
        _ if window.is_fullscreen() => (m::TITLE_BAR_LEFT_GAP, 0.0),
        CaptionButtons::App => (m::TITLE_BAR_LEFT_GAP, 3.0 * m::CAPTION_BUTTON_WIDTH),
        CaptionButtons::SystemLeft => (m::TITLE_BAR_SYSTEM_BUTTONS_GAP, 0.0),
    };
    Strip {
        left,
        right: (width - captions - m::TITLE_BAR_RIGHT_GAP).max(left + 2.0 * m::NEW_TAB_BUTTON),
        top: 0.0,
        bottom: m::TITLE_BAR_HEIGHT,
    }
}

impl Frame {
    /// The title bar around `tabs` (the workspace's tab bar in [`tab_area`]).
    pub(super) fn title_bar(&self, tabs: AnyElement, p: &'static Palette, wcx: &mut WinCx<'_, '_>) -> AnyElement {
        let fullscreen = wcx.window.is_fullscreen();
        let maximized = wcx.window.is_maximized();
        let system_caption = system_caption();
        // The title bar is the system's caption area only where no tab, chip or split handle is under the pointer and
        // no tab is pressed: Windows sends presses in a caption area as non-client messages, without capturing the
        // pointer and without the held button in later moves, so a tab drag ended at once there.
        let caption_area = wcx.read.tabs().bar().idle();
        let cx = &mut *wcx.cx;
        let mut bar = div()
            .id("title_bar")
            .relative()
            .flex()
            .flex_none()
            .justify_end()
            .w_full()
            .h(px(m::TITLE_BAR_HEIGHT))
            .dress(&p.surface(Part::TabStrip, State::Rest))
            .when(caption_area, |d| d.window_control_area(WindowControlArea::Drag))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|root, _, window, cx| root.with_part(frame::at, window, cx, |f, _| f.press_title(true))),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|root, _, window, cx| root.with_part(frame::at, window, cx, |f, _| f.press_title(false))),
            )
            .on_mouse_move(cx.listener(|root, _, window, cx| {
                if root.with_part(frame::at, window, cx, |f, _| f.take_title_press()) {
                    window.start_window_move();
                }
            }))
            .on_click(move |e: &ClickEvent, window, _| {
                // Where the system handles the title bar, its double click already toggled the window.
                if e.click_count() == 2 && !system_caption {
                    toggle_maximized(window);
                }
            })
            .on_mouse_down(MouseButton::Right, |e: &MouseDownEvent, window, _| window.show_window_menu(e.position))
            .child(tabs);
        let own_buttons = filemar_platform::current().capabilities().caption_buttons == CaptionButtons::App;
        if own_buttons && !fullscreen {
            for caption in [Caption::Minimize, Caption::Maximize, Caption::Close] {
                bar = bar.child(self.caption_button(caption, maximized, p, cx));
            }
        }
        bar.into_any_element()
    }

    fn caption_button(
        &self,
        caption: Caption,
        maximized: bool,
        p: &Palette,
        cx: &mut Context<Root>,
    ) -> impl IntoElement {
        let close = caption == Caption::Close;
        let hovered = self.caption_hovered(caption);
        let red = filemar_ui_base::color::SIGNAL_RED;
        // Windows 11: neutral overlay on hover, red for close; pressed is a little dimmer.
        let (hover_fill, press_fill) = if close {
            (red, Rgba { a: 0.85, ..red })
        } else {
            (mix(p.window, p.text, 0.10), mix(p.window, p.text, 0.06))
        };
        let glyph_color = if close && hovered { gpui::white().into() } else { p.text };
        let (glyph, area, tip) = match caption {
            Caption::Minimize => (Glyph::Minimize, WindowControlArea::Min, t("window.minimize").to_owned()),
            Caption::Maximize if maximized => {
                (Glyph::Restore, WindowControlArea::Max, t("window.restore_down").to_owned())
            }
            Caption::Maximize => (Glyph::Maximize, WindowControlArea::Max, t("window.maximize").to_owned()),
            Caption::Close => (
                Glyph::Close,
                WindowControlArea::Close,
                Command::get(Cmd::CloseWindow).tooltip_as(t("common.close"), cx),
            ),
        };
        div()
            .id(("caption", caption as usize))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(m::CAPTION_BUTTON_WIDTH))
            .h_full()
            // On the center line of the tabs, which start below the window's edge.
            .pt(px(m::TAB_TOP_GAP))
            .window_control_area(area)
            .hover(|s| s.bg(hover_fill))
            .active(|s| s.bg(press_fill))
            .tooltip(Tooltip::text(tip))
            .on_hover(cx.listener(move |root, over: &bool, window, cx| {
                let now = if *over { Some(caption) } else { None };
                root.with_part(frame::at, window, cx, |f, wcx| {
                    if f.hover_caption(now) {
                        wcx.cx.notify();
                    }
                });
            }))
            // The app handles every caption button itself: a press it takes never reaches the system (minimize goes
            // to the taskbar, close is the app's own closing) nor the title bar behind (whose window move swallowed
            // the click). On Windows GPUI also consumes the release of a button with a click handler, so the system
            // never toggled on its own: only a double click maximized. `WindowControlArea::Max` stays for the
            // system's hit test, which shows the snap layouts on hover.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |root, _, window, cx| match caption {
                // Into the taskbar, also while filemar runs in the background (like Teams or Slack).
                Caption::Minimize => window.minimize_window(),
                Caption::Maximize => toggle_maximized(window),
                Caption::Close => root.with_part(window_link::at, window, cx, WindowLink::close),
            }))
            .child(glyphs::glyph(glyph, 12.0, glyph_color))
    }
}
