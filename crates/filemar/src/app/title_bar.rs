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
use crate::widgets::{Tooltip, modal};
use filemar_i18n::t;
use filemar_platform::CaptionButtons;
use filemar_ui_base::theme::look::{
    CaptionMarks, CaptionPlace, Dress as _, DressControl as _, Part, State, TitleBarForm,
};
use filemar_ui_base::theme::{self, Palette, metrics as m};
use gpui::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div,
    prelude::FluentBuilder as _, px,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Caption {
    Minimize,
    Maximize,
    Close,
}

impl Caption {
    const ALL: [Caption; 3] = [Caption::Minimize, Caption::Maximize, Caption::Close];

    /// Whether it stands at the start of the title bar.
    fn at_start(self, place: CaptionPlace) -> bool {
        match place {
            CaptionPlace::AtEnd => false,
            CaptionPlace::CloseFirst => self == Caption::Close,
            CaptionPlace::AtStart => true,
        }
    }

    /// How many of the window's buttons stand at the start of the title bar.
    fn count_at_start(place: CaptionPlace) -> usize {
        Caption::ALL.iter().filter(|caption| caption.at_start(place)).count()
    }

    /// The part its button is.
    fn part(self) -> Part {
        match self {
            Caption::Minimize => Part::CaptionMinimize,
            Caption::Maximize => Part::CaptionMaximize,
            Caption::Close => Part::CaptionClose,
        }
    }

    /// Its place among those at the same end.
    fn order(self, place: CaptionPlace) -> u8 {
        match (place, self) {
            (CaptionPlace::AtEnd, Caption::Minimize)
            | (CaptionPlace::CloseFirst, Caption::Maximize)
            | (CaptionPlace::AtStart, Caption::Close) => 0,
            (CaptionPlace::AtEnd, Caption::Maximize)
            | (CaptionPlace::CloseFirst | CaptionPlace::AtStart, Caption::Minimize) => 1,
            (CaptionPlace::AtEnd | CaptionPlace::CloseFirst, Caption::Close)
            | (CaptionPlace::AtStart, Caption::Maximize) => 2,
        }
    }

    /// What its button shows; `maximized`: the window is.
    fn glyph(self, marks: CaptionMarks, maximized: bool) -> Option<Glyph> {
        match (marks, self) {
            (CaptionMarks::Symbols, Caption::Minimize) => Some(Glyph::Minimize),
            (CaptionMarks::Symbols, Caption::Maximize) if maximized => Some(Glyph::Restore),
            (CaptionMarks::Symbols, Caption::Maximize) => Some(Glyph::Maximize),
            (CaptionMarks::Symbols, Caption::Close) => Some(Glyph::Close),
            (CaptionMarks::Boxes, Caption::Minimize) => Some(Glyph::FoldBox),
            (CaptionMarks::Boxes, Caption::Maximize) => Some(Glyph::ZoomBox),
            (CaptionMarks::Boxes, Caption::Close) => None,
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
pub(super) fn tab_area(p: &Palette, window: &Window) -> Strip {
    let width = f32::from(window.viewport_size().width);
    if let TitleBarForm::Headed { head, .. } = p.look.sizes().title_bar {
        /// Space between the window's frame and the tabs.
        const BESIDE: f32 = 6.0;
        let side = frame::margin(p, window) + BESIDE;
        let right = (width - side).max(side + 2.0 * m::NEW_TAB_BUTTON);
        return Strip { left: side, right, top: head_height(head), bottom: height(p) };
    }
    let form = p.look.sizes().caption;
    let at_start = Caption::count_at_start(form.place);
    // A fullscreen window has no buttons, whoever draws them.
    let (left, captions) = match filemar_platform::current().capabilities().caption_buttons {
        _ if window.is_fullscreen() => (m::TITLE_BAR_LEFT_GAP, 0.0),
        CaptionButtons::App if at_start > 0 => (form.room(at_start) + BESIDE_CAPTIONS, 0.0),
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
        let own_buttons = filemar_platform::current().capabilities().caption_buttons == CaptionButtons::App;
        let captions: &[Caption] = if own_buttons && !fullscreen { &Caption::ALL } else { &[] };
        let place = p.look.sizes().caption.place;
        let mut side = |at_start: bool| -> Vec<AnyElement> {
            let mut captions: Vec<Caption> =
                captions.iter().copied().filter(|caption| caption.at_start(place) == at_start).collect();
            captions.sort_by_key(|caption| caption.order(place));
            captions.into_iter().map(|c| self.caption_button(c, maximized, p, cx).into_any_element()).collect()
        };
        let (start, end) = (side(true), side(false));
        match p.look.sizes().title_bar {
            TitleBarForm::Joined => {
                let form = p.look.sizes().caption;
                // Buttons at the start stand on the middle line of the bar, off the window's edge.
                let first = div().absolute().left(px(form.end)).top_0().bottom_0().flex().items_center();
                let first = first.gap(px(form.gap)).children(start);
                bar.justify_end().child(tabs).child(first).children(end)
            }
            TitleBarForm::Headed { head, .. } => {
                let side = frame::margin(p, wcx.window) - 1.0;
                // The line the tabs stand on: the upper one around the window's body.
                let line = div().absolute().bottom_0().left(px(side)).right(px(side)).h(px(1.0));
                let line = line.bg(p.surface(Part::TabStrip, State::Rest).border);
                bar.child(self.head(head_height(head), start, end, p, wcx.window)).child(line).child(tabs)
            }
        }
        .into_any_element()
    }

    /// The bar with the window's title above the tabs, `height` high, with the buttons at its `start` and `end`.
    fn head(
        &self,
        height: f32,
        start: Vec<AnyElement>,
        end: Vec<AnyElement>,
        p: &'static Palette,
        window: &Window,
    ) -> impl IntoElement {
        let gap = p.look.sizes().caption.gap;
        let skin = p.surface(Part::DialogTitle, State::Rest);
        // The title stands in the middle of the window, whatever lies beside it.
        let beside = |buttons: Vec<AnyElement>| div().flex().flex_none().items_center().gap(px(gap)).children(buttons);
        let form = p.look.sizes().caption;
        let width = |buttons: &[AnyElement]| buttons.len() as f32 * (form.button.x + form.gap);
        let lean = width(&end) - width(&start);
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(height))
            .px(px(p.look.sizes().caption.end + frame::margin(p, window)))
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

    fn caption_button(
        &self,
        caption: Caption,
        maximized: bool,
        p: &Palette,
        cx: &mut Context<Root>,
    ) -> impl IntoElement {
        let close = caption == Caption::Close;
        let hovered = self.caption_hovered(caption);
        let form = p.look.sizes().caption;
        let (part, size) = (caption.part(), if close { form.close } else { form.button });
        let glyph_color = p.surface(part, if hovered { State::Hovered } else { State::Rest }).mark_or(p.text);
        let (area, tip) = match caption {
            Caption::Minimize => (WindowControlArea::Min, t("window.minimize").to_owned()),
            Caption::Maximize if maximized => (WindowControlArea::Max, t("window.restore_down").to_owned()),
            Caption::Maximize => (WindowControlArea::Max, t("window.maximize").to_owned()),
            Caption::Close => {
                (WindowControlArea::Close, Command::get(Cmd::CloseWindow).tooltip_as(t("common.close"), cx))
            }
        };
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
            .when(close && form.place == CaptionPlace::AtEnd, |d| d.mr(px(form.end)))
            .window_control_area(area)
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
            .on_click(cx.listener(move |root, _, window, cx| match caption {
                // Into the taskbar, also while filemar runs in the background (like Teams or Slack).
                Caption::Minimize => window.minimize_window(),
                Caption::Maximize => toggle_maximized(window),
                Caption::Close => root.with_part(window_link::at, window, cx, WindowLink::close),
            }))
            .children(caption.glyph(form.marks, maximized).map(|glyph| glyphs::glyph(glyph, form.mark, glyph_color)))
    }
}
