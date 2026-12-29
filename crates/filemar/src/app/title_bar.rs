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
use crate::glyphs;
use crate::tabs::geometry::Strip;
use crate::widgets::{Tooltip, corner, modal};
use filemar_i18n::t;
use filemar_platform::CaptionButtons;
use filemar_ui_base::theme::look::{self, Dress as _, DressControl as _, Part, State, TitleBarForm};
use filemar_ui_base::theme::{self, Palette, metrics as m};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, SystemWindowButtons, Window, WindowButton,
    WindowButtonLook, WindowButtonMetrics, WindowButtonSide, WindowControlArea, div, prelude::FluentBuilder as _, px,
};

/// The part a look's own `button` is.
fn part(button: WindowButton) -> Part {
    match button {
        WindowButton::Minimize => Part::CaptionMinimize,
        WindowButton::Maximize => Part::CaptionMaximize,
        WindowButton::Close => Part::CaptionClose,
    }
}

/// Who shows the window's buttons in the title bar, and how.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Buttons {
    /// The system shows its own at the left; the title bar leaves them room.
    Native,
    /// The look's own, drawn here.
    Look(look::Caption),
    /// The system's, which maynard draws where the system has them, in a bar `bar` high.
    System { buttons: SystemWindowButtons, bar: f32 },
}

impl Buttons {
    /// As the system and the look of `p` have them.
    fn of(p: &Palette, cx: &App) -> Self {
        let sizes = p.look.sizes();
        match (filemar_platform::current().capabilities().caption_buttons, sizes.buttons) {
            (CaptionButtons::SystemLeft, _) => Buttons::Native,
            (CaptionButtons::App, look::WindowButtons::Own { caption, .. }) => Buttons::Look(caption),
            (CaptionButtons::App, look::WindowButtons::System) => {
                let bar = match sizes.title_bar {
                    TitleBarForm::Joined => p.title_bar_height(),
                    TitleBarForm::Headed { head, .. } => head_height(head),
                };
                Buttons::System { buttons: cx.window_buttons(), bar }
            }
        }
    }

    /// The sizes of the system's buttons in a bar `bar` high.
    fn metrics(buttons: SystemWindowButtons, bar: f32) -> WindowButtonMetrics {
        buttons.manner.metrics(px(bar))
    }

    /// The buttons drawn at `side` of the bar, from left to right: none in full screen.
    fn at(self, side: WindowButtonSide, window: &Window) -> Vec<WindowButton> {
        if window.is_fullscreen() {
            return Vec::new();
        }
        match self {
            Buttons::Native => Vec::new(),
            Buttons::Look(form) => form.place.layout().on(side),
            Buttons::System { buttons, .. } => buttons.layout.on(side),
        }
    }

    /// Space between two buttons.
    fn gap(self) -> f32 {
        match self {
            Buttons::Native => 0.0,
            Buttons::Look(form) => form.gap,
            Buttons::System { buttons, bar } => f32::from(Self::metrics(buttons, bar).gap),
        }
    }

    /// Space between the outermost button and the window's edge.
    fn edge(self) -> f32 {
        match self {
            Buttons::Native => 0.0,
            Buttons::Look(form) => form.end,
            Buttons::System { buttons, bar } => f32::from(Self::metrics(buttons, bar).edge),
        }
    }

    /// Width of one button that does not close.
    fn width(self) -> f32 {
        match self {
            Buttons::Native => 0.0,
            Buttons::Look(form) => form.button.x,
            Buttons::System { buttons, bar } => f32::from(Self::metrics(buttons, bar).button.width),
        }
    }

    /// A row for buttons side by side.
    fn row(self) -> Div {
        match self {
            Buttons::Native | Buttons::Look(_) => div().flex().flex_none().gap(px(self.gap())),
            Buttons::System { buttons, bar } => gpui::window_button_row(buttons.manner, px(bar)).h_full(),
        }
    }

    /// Where the tabs begin, and what the buttons at the bar's end take of it.
    fn beside_tabs(self, window: &Window) -> (f32, f32) {
        if window.is_fullscreen() {
            return (m::TITLE_BAR_LEFT_GAP, 0.0);
        }
        match self {
            Buttons::Native => (m::TITLE_BAR_SYSTEM_BUTTONS_GAP, 0.0),
            Buttons::Look(form) => match form.place.layout().on(WindowButtonSide::Left).len() {
                0 => (m::TITLE_BAR_LEFT_GAP, 3.0 * m::CAPTION_BUTTON_WIDTH),
                at_start => (form.room(at_start) + BESIDE_CAPTIONS, 0.0),
            },
            Buttons::System { buttons, bar } => {
                let metrics = Self::metrics(buttons, bar);
                let room = |side| f32::from(metrics.row(buttons.layout.on(side).len()));
                let left = match room(WindowButtonSide::Left) {
                    0.0 => m::TITLE_BAR_LEFT_GAP,
                    taken => taken + BESIDE_CAPTIONS,
                };
                (left, room(WindowButtonSide::Right))
            }
        }
    }
}

/// Space between the window's buttons at the start of the title bar and the first tab.
const BESIDE_CAPTIONS: f32 = 14.0;

/// Height of the bar with the title above the tabs: at least as high as the system's own buttons need it.
fn head_height(head: f32) -> f32 {
    match filemar_platform::current().capabilities().caption_buttons {
        CaptionButtons::App => head,
        CaptionButtons::SystemLeft => head.max(m::TITLE_BAR_HEIGHT),
    }
}

/// Height of the title bar with the tabs.
pub(super) fn height(p: &Palette) -> f32 {
    match p.look.sizes().title_bar {
        TitleBarForm::Joined => p.title_bar_height(),
        TitleBarForm::Headed { head, tabs } => head_height(head) + tabs,
    }
}

/// [`height`] in `window` now.
pub(super) fn height_in(window: &Window, cx: &App) -> f32 {
    height(theme::palette(theme::chosen(cx), window, cx))
}

/// The strip the tab bar takes in the title bar (window points): between the left gap and the caption buttons, or
/// the row of its own below the title.
pub(super) fn tab_area(p: &Palette, window: &Window, cx: &App) -> Strip {
    let width = f32::from(window.viewport_size().width);
    if let TitleBarForm::Headed { head, .. } = p.look.sizes().title_bar {
        /// Space between the window's frame and the tabs.
        const BESIDE: f32 = 6.0;
        let side = frame::margin(p, window) + BESIDE;
        let right = (width - side).max(side + 2.0 * m::NEW_TAB_BUTTON);
        return Strip { left: side, right, top: head_height(head), bottom: height(p) };
    }
    let (left, captions) = Buttons::of(p, cx).beside_tabs(window);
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
        let maximized = wcx.window.is_maximized();
        let system_caption = system_caption();
        // The title bar is the system's caption area only where no tab, chip or split handle is under the pointer and
        // no tab is pressed: Windows sends presses in a caption area as non-client messages, without capturing the
        // pointer and without the held button in later moves, so a tab drag ended at once there.
        let caption_area = wcx.read.tabs().bar().idle();
        let cx = &mut *wcx.cx;
        let bar = div()
            .id("title_bar")
            .relative()
            .flex()
            .flex_none()
            .w_full()
            .h(px(height(p)))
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
            .on_mouse_down(MouseButton::Right, |e: &MouseDownEvent, window, _| window.show_window_menu(e.position));
        let buttons = Buttons::of(p, cx);
        let active = wcx.window.is_window_active();
        let mut side = |side: WindowButtonSide| -> Vec<AnyElement> {
            let shown = buttons.at(side, wcx.window);
            shown.into_iter().map(|b| self.button(buttons, b, maximized, active, p, cx)).collect()
        };
        let (start, end) = (side(WindowButtonSide::Left), side(WindowButtonSide::Right));
        match p.look.sizes().title_bar {
            TitleBarForm::Joined => {
                // Buttons at the start stand on the middle line of the bar, off the window's edge.
                let first = buttons.row().absolute().left(px(buttons.edge())).top_0().bottom_0().items_center();
                let last = buttons.row().mr(px(buttons.edge()));
                bar.justify_end().child(tabs).child(first.children(start)).child(last.children(end))
            }
            TitleBarForm::Headed { head, .. } => {
                let side = frame::margin(p, wcx.window) - 1.0;
                // The line the tabs stand on: the upper one around the window's body.
                let line = div().absolute().bottom_0().left(px(side)).right(px(side)).h(px(1.0));
                let line = line.bg(p.surface(Part::TabStrip, State::Rest).border);
                bar.child(self.head(head_height(head), buttons, start, end, p, wcx.window)).child(line).child(tabs)
            }
        }
        .into_any_element()
    }

    /// `button` of the window as `buttons` have it; `active`: the window is the active one.
    fn button(
        &self,
        buttons: Buttons,
        button: WindowButton,
        maximized: bool,
        active: bool,
        p: &Palette,
        cx: &mut Context<Root>,
    ) -> AnyElement {
        match buttons {
            // The system shows them itself.
            Buttons::Native => gpui::Empty.into_any_element(),
            Buttons::Look(form) => self.caption_button(form, button, maximized, p, cx).into_any_element(),
            Buttons::System { buttons, bar } => {
                let look = WindowButtonLook { ink: p.text.into(), height: px(bar), maximized, active, in_corner: None };
                // A press never reaches the title bar behind, whose window move swallowed the click; the area
                // stays for the system's hit test, which shows the snap layouts over the button that maximizes.
                gpui::window_button(button, buttons.manner, look)
                    .window_control_area(button.control_area())
                    .tooltip(Tooltip::text(Self::tip(button, maximized, cx)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |root, _, window, cx| root.press_button(button, window, cx)))
                    .into_any_element()
            }
        }
    }

    /// The bar with the window's title above the tabs, `height` high, with the buttons at its `start` and `end`.
    fn head(
        &self,
        height: f32,
        buttons: Buttons,
        start: Vec<AnyElement>,
        end: Vec<AnyElement>,
        p: &'static Palette,
        window: &Window,
    ) -> impl IntoElement {
        let gap = buttons.gap();
        let skin = p.surface(Part::DialogTitle, State::Rest);
        // The title stands in the middle of the window, whatever lies beside it.
        let beside = |shown: Vec<AnyElement>| buttons.row().items_center().children(shown);
        let width = |shown: &[AnyElement]| shown.len() as f32 * (buttons.width() + gap);
        let lean = width(&end) - width(&start);
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(height))
            .px(px(buttons.edge() + frame::margin(p, window)))
            .flex()
            .items_center()
            .gap(px(gap))
            .dress(&skin)
            .child(beside(start))
            .child(modal::titled(
                self.shown_name().unwrap_or(filemar_core::APP_NAME).to_owned(),
                Part::DialogTitle,
                lean,
                p,
            ))
            .child(beside(end))
    }

    /// What the tooltip of `button` says.
    fn tip(button: WindowButton, maximized: bool, cx: &App) -> String {
        match button {
            WindowButton::Minimize => t("window.minimize").to_owned(),
            WindowButton::Maximize if maximized => t("window.restore_down").to_owned(),
            WindowButton::Maximize => t("window.maximize").to_owned(),
            WindowButton::Close => Command::get(Cmd::CloseWindow).tooltip_as(t("common.close"), cx),
        }
    }

    /// The look's own button for `caption`, in the look's `form`.
    fn caption_button(
        &self,
        form: look::Caption,
        caption: WindowButton,
        maximized: bool,
        p: &Palette,
        cx: &mut Context<Root>,
    ) -> impl IntoElement {
        let close = caption == WindowButton::Close;
        let hovered = self.caption_hovered(caption);
        let (part, size) = (part(caption), if close { form.close } else { form.button });
        let glyph_color = p.surface(part, if hovered { State::Hovered } else { State::Rest }).mark_or(p.text);
        let tip = Self::tip(caption, maximized, cx);
        div()
            .id(("caption", caption as usize))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(size.x))
            .h(px(size.y))
            // Where the button is as high as the bar, its glyph is on the center line of the tabs, which start below
            // the window's edge.
            .pt(px(2.0 * form.drop))
            .window_control_area(caption.control_area())
            .dress_as(part, State::Rest, p)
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
            .on_click(cx.listener(move |root, _, window, cx| root.press_button(caption, window, cx)))
            .children(corner::mark(form.marks, caption, maximized).map(|g| glyphs::glyph(g, form.mark, glyph_color)))
    }
}

impl Root {
    /// What a click on `button` of the window does.
    fn press_button(&mut self, button: WindowButton, window: &mut Window, cx: &mut Context<Self>) {
        match button {
            // Into the taskbar, also while filemar runs in the background (like Teams or Slack).
            WindowButton::Minimize => window.minimize_window(),
            WindowButton::Maximize => toggle_maximized(window),
            WindowButton::Close => self.with_part(window_link::at, window, cx, WindowLink::close),
        }
    }
}
