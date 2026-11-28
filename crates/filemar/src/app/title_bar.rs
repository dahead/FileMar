//! Own title bar (client-side decorations) with the tabs: free space moves the window, a double click on it
//! maximizes; caption buttons on the right (Windows 11 layout on every platform). On Windows the system handles the
//! marked areas itself (moving, snap layouts on the maximize button); elsewhere the window asks the compositor.

use super::Root;
use super::frame::{system_caption, toggle_maximized};
use crate::commands::{Cmd, with_shortcut};
use crate::glyphs::{self, Glyph};
use crate::tabs::bar::Strip;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::Tooltip;
use filemar_core::i18n::t;
use gpui::{
    ClickEvent, Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Rgba,
    StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div, prelude::FluentBuilder as _, px,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Caption {
    Minimize,
    Maximize,
    Close,
}

impl Root {
    pub(super) fn title_bar(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let fullscreen = window.is_fullscreen();
        let width = f32::from(window.viewport_size().width);
        let captions = if fullscreen { 0.0 } else { 3.0 * m::CAPTION_BUTTON_WIDTH };
        let area = Strip {
            left: m::TITLE_BAR_LEFT_GAP,
            right: (width - captions - m::TITLE_BAR_RIGHT_GAP).max(m::TITLE_BAR_LEFT_GAP + 2.0 * m::NEW_TAB_BUTTON),
            top: 0.0,
            bottom: m::TITLE_BAR_HEIGHT,
        };
        let tabs = self.tab_bar(area, p, window, cx);
        let maximized = window.is_maximized();
        let system_caption = system_caption(cx);
        // The title bar is the system's caption area only where no tab, chip or split handle is under the pointer and
        // no tab is pressed: Windows sends presses in a caption area as non-client messages, without capturing the
        // pointer and without the held button in later moves, so a tab drag ended at once there.
        let bar_state = &self.tabs.bar;
        let caption_area = bar_state.hovered.is_none() && bar_state.pending.is_none() && bar_state.drag.is_none();
        let mut bar = div()
            .id("title_bar")
            .relative()
            .flex()
            .flex_none()
            .justify_end()
            .w_full()
            .h(px(m::TITLE_BAR_HEIGHT))
            .bg(p.window)
            .when(caption_area, |d| d.window_control_area(WindowControlArea::Drag))
            .on_mouse_down(MouseButton::Left, cx.listener(|root, _, _, _| root.chrome.title_move = true))
            .on_mouse_up(MouseButton::Left, cx.listener(|root, _, _, _| root.chrome.title_move = false))
            .on_mouse_move(cx.listener(|root, _, window, _| {
                if std::mem::take(&mut root.chrome.title_move) {
                    window.start_window_move();
                }
            }))
            .on_click(move |e: &ClickEvent, window, cx| {
                // Where the system handles the title bar, its double click already toggled the window.
                if e.click_count() == 2 && !system_caption {
                    toggle_maximized(window, cx);
                }
            })
            .on_mouse_down(MouseButton::Right, |e: &MouseDownEvent, window, _| window.show_window_menu(e.position))
            .child(tabs);
        if !fullscreen {
            for caption in [Caption::Minimize, Caption::Maximize, Caption::Close] {
                bar = bar.child(self.caption_button(caption, maximized, p, cx));
            }
        }
        bar
    }

    fn caption_button(
        &self,
        caption: Caption,
        maximized: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let close = caption == Caption::Close;
        let hovered = self.chrome.caption_hover == Some(caption);
        let red: Rgba = gpui::rgb(0xC42B1C);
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
            Caption::Close => {
                (Glyph::Close, WindowControlArea::Close, with_shortcut(t("common.close"), Cmd::CloseWindow, cx))
            }
        };
        div()
            .id(("caption", caption as usize))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(m::CAPTION_BUTTON_WIDTH))
            .h_full()
            .window_control_area(area)
            .hover(|s| s.bg(hover_fill))
            .active(|s| s.bg(press_fill))
            .tooltip(Tooltip::text(tip))
            .on_hover(cx.listener(move |root, over: &bool, _, cx| {
                let now = if *over { Some(caption) } else { None };
                if root.chrome.caption_hover != now {
                    root.chrome.caption_hover = now;
                    cx.notify();
                }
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
                Caption::Maximize => toggle_maximized(window, cx),
                Caption::Close => root.close_window(window, cx),
            }))
            .child(glyphs::glyph(glyph, 12.0, glyph_color))
    }
}
