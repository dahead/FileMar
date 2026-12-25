//! The window's frame (the window has no system frame): resize handles along the edges, a thin border in the
//! active tab's folder color, the resize grip at the right end of the status bar, and the status bar as a second
//! handle to move the window (double click maximizes, like the title bar).

use super::Root;
use super::frame;
use super::nav_pane;
use super::navigator;
use super::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use super::title_bar::Caption;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::glyphs::{self, Glyph};
use crate::tabs::TabId;
use crate::tabs::group_name::GroupNameDialog;
use crate::widgets::Tooltip;
use crate::window_list;
use crate::windows::GapAt;
use filemar_core::folder_colors::Rgb;
use filemar_core::machine::FontFamily;
use filemar_core::session::GroupId;
use filemar_core::session::{WindowGeometry, WindowSession};
use filemar_core::step::Step;
use filemar_platform::{Handled, WindowDrag};
use filemar_ui_base::color::RgbExt;
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, App, ClickEvent, Context, CursorStyle, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, ResizeEdge, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, WindowBounds, WindowHandle, div, px,
};
use gpui_focus::{FocusTrap, PreviousFocus, Restored};

/// A small dialog of the tab bar over the window.
pub(super) enum Overlay {
    GroupName(
        Entity<GroupNameDialog>,
        #[expect(dead_code, reason = "held to keep the subscription alive")] Subscription,
    ),
    /// "Close 5 tabs?" (and the group closed with them)
    ConfirmClose(Vec<TabId>, Option<GroupId>),
}

/// An overlay with the element that had the keyboard when it opened.
struct OpenOverlay {
    overlay: Overlay,
    previous: PreviousFocus,
}

/// The window's frame as one part: geometry, full screen, the title, the caption buttons, the tab bar's small
/// dialogs, a detached tab drag's target window, the border color and the UI font. It owns Full screen and Full screen
/// with the current tab only.
pub(super) struct Frame {
    /// Last known position and size, saved with the session.
    geometry: WindowGeometry,
    /// Full screen with the current tab only (Shift+F11): no title, menu, navigation, command or status bar.
    tab_only: bool,
    /// The setting "Shell tabs without bars", taken over before every frame (the window's questions about its bars
    /// have no access to the settings).
    shell_tabs_without_bars: bool,
    overlay: Option<OpenOverlay>,
    /// Keyboard focus of the confirmation (Enter, Esc).
    overlay_focus: FocusHandle,
    /// The element around an open overlay that Tab does not leave.
    overlay_trap: FocusTrap,
    /// The title bar was pressed: moving the pointer starts moving the window (Linux; Windows does it itself).
    title_move: bool,
    /// The caption button under the pointer (the close glyph turns white on red).
    caption_hover: Option<Caption>,
    /// The name the OS window title last showed (the title is "{name} – filemar"); `None` before it was set.
    shown_name: Option<String>,
    /// The window under a detached tab drag, which shows a gap for the tabs.
    hover_target: Option<WindowHandle<Root>>,
    /// The border color given to the system (Windows 11 draws the border).
    border: BorderState,
    /// UI font family (from the machine cache).
    font: Option<SharedString>,
}

impl Frame {
    pub(super) fn new(session: &WindowSession, font: Option<FontFamily>, cx: &mut Context<Root>) -> Self {
        Frame {
            geometry: session.geometry,
            tab_only: false,
            shell_tabs_without_bars: SettingsStore::read(cx).terminal.shell_tabs_without_bars,
            overlay: None,
            overlay_focus: cx.focus_handle(),
            overlay_trap: FocusTrap::new(cx),
            title_move: false,
            caption_hover: None,
            shown_name: None,
            hover_target: None,
            border: BorderState::Unsent,
            font: font.map(|f| SharedString::from(f.as_str().to_owned())),
        }
    }

    /// Position and size as saved with the session.
    pub(super) fn geometry(&self) -> WindowGeometry {
        self.geometry
    }

    /// The UI font family, if the machine cache knows it.
    pub(super) fn font(&self) -> Option<SharedString> {
        self.font.clone()
    }

    /// Remembers position and size of a window that is neither maximized nor full screen.
    pub(super) fn track_geometry(&mut self, window: &Window, cx: &App) {
        let known = window_list::Windows::get(cx).positions_known;
        let g = &mut self.geometry;
        match window.window_bounds() {
            WindowBounds::Windowed(b) => {
                g.maximized = false;
                g.width = f32::from(b.size.width).round() as u32;
                g.height = f32::from(b.size.height).round() as u32;
                // Wayland does not tell the position: let the compositor place the window next time.
                g.x = known.then(|| f32::from(b.origin.x).round() as i32);
                g.y = known.then(|| f32::from(b.origin.y).round() as i32);
            }
            WindowBounds::Maximized(_) => g.maximized = true,
            WindowBounds::Fullscreen(_) => {}
        }
    }
    /// Per frame: a full screen the system ended ends the tab-only mode, the setting "Shell tabs without bars"
    /// (`shell_tabs_without_bars`) is taken over, and the OS window title follows the active tab's `name`. True when
    /// the title changed.
    pub(super) fn sync_frame(&mut self, name: &str, shell_tabs_without_bars: bool, window: &mut Window) -> bool {
        self.shell_tabs_without_bars = shell_tabs_without_bars;
        if self.tab_only && !window.is_fullscreen() {
            self.tab_only = false;
        }
        let title_changed = self.shown_name.as_deref() != Some(name);
        if title_changed {
            window.set_window_title(&format!("{name} – {}", filemar_core::APP_NAME));
            self.shown_name = Some(name.to_owned());
        }
        title_changed
    }
    /// The name of the shown folder, as of the last frame.
    pub(super) fn shown_name(&self) -> Option<&str> {
        self.shown_name.as_deref()
    }
    /// Full screen with the current tab only.
    pub(super) fn tab_only(&self) -> bool {
        self.tab_only
    }
    /// The setting "Shell tabs without bars" as of the last frame.
    pub(super) fn shell_tabs_without_bars(&self) -> bool {
        self.shell_tabs_without_bars
    }
    /// F11: full screen on or off (always with the tab bar).
    fn toggle_full_screen(&mut self, window: &mut Window) {
        self.tab_only = false;
        window.toggle_fullscreen();
    }
    /// Shift+F11: window → full screen with the tab bar → full screen with the current tab only → window.
    fn cycle_full_screen(&mut self, wcx: &mut WinCx<'_, '_>) {
        let window = &mut *wcx.window;
        if !window.is_fullscreen() {
            self.tab_only = false;
            window.toggle_fullscreen();
        } else if !self.tab_only {
            self.tab_only = true;
            wcx.later(navigator::at, move |n, _| n.bar.end_edit());
            wcx.later(nav_pane::at, move |p, _| p.sidebar.set_focus(None));
        } else {
            self.tab_only = false;
            window.toggle_fullscreen();
        }
    }
    pub(super) fn overlay(&self) -> Option<&Overlay> {
        self.overlay.as_ref().map(|open| &open.overlay)
    }
    pub(super) fn overlay_focus(&self) -> &FocusHandle {
        &self.overlay_focus
    }
    pub(super) fn overlay_trap(&self) -> &FocusTrap {
        &self.overlay_trap
    }
    /// Shows `overlay`; `previous` (what had the keyboard before it opened) gets it back when the overlay closes.
    pub(super) fn open_overlay(&mut self, overlay: Overlay, previous: PreviousFocus) {
        self.overlay = Some(OpenOverlay { overlay, previous });
    }
    /// Closes the open overlay and gives the keyboard back to the element that had it before (the list when that is
    /// gone), unless the overlay's answer moved it elsewhere.
    pub(super) fn close_overlay(&mut self, wcx: &mut WinCx<'_, '_>) -> Option<Overlay> {
        let open = self.overlay.take()?;
        if open.previous.restore(self.overlay_trap.focus_handle(), wcx.window, wcx.cx) == Restored::Gone {
            wcx.request(WindowRequest::FocusList);
        }
        Some(open.overlay)
    }
    /// The title bar (or the status bar) was pressed or released: moving the pointer meanwhile moves the window.
    pub(super) fn press_title(&mut self, pressed: bool) {
        self.title_move = pressed;
    }
    /// Whether the pointer moves with the title bar pressed (once per press).
    pub(super) fn take_title_press(&mut self) -> bool {
        std::mem::take(&mut self.title_move)
    }
    pub(super) fn caption_hovered(&self, caption: Caption) -> bool {
        self.caption_hover == Some(caption)
    }
    /// The pointer is over caption button `caption` (`None`: over none); true when that changed.
    pub(super) fn hover_caption(&mut self, caption: Option<Caption>) -> bool {
        let changed = self.caption_hover != caption;
        self.caption_hover = caption;
        changed
    }
    /// The window under a detached tab drag is now `target`: the one before stops showing the gap, the new one
    /// shows it.
    pub(super) fn set_hover_target(&mut self, target: Option<GapAt>, cx: &mut Context<Root>) {
        let previous = std::mem::replace(&mut self.hover_target, target.map(|t| t.window));
        crate::windows::move_gap(previous, target, cx);
    }
    /// The dragged tabs landed: the window under them took them (it shows no gap any more).
    pub(super) fn forget_hover_target(&mut self) {
        self.hover_target = None;
    }
    /// A tab drag ended (dropped, cancelled, taken): no window shows its gap any more, also not one of another
    /// process (a drop on that one already told it).
    pub(super) fn clear_hover_target(&mut self, cx: &mut Context<Root>) {
        crate::window_list::process(cx).hover_peer(None, 0, cx);
        crate::windows::move_gap(self.hover_target.take(), None, cx);
    }
    /// Gives the system the border color `wanted` (where it draws the border) when it changed.
    pub(super) fn send_border(&mut self, wanted: Option<Rgb>, window: &Window) {
        if self.border != BorderState::Sent(wanted)
            && let Some(native) = native_window(window)
        {
            self.border = BorderState::Sent(wanted);
            filemar_platform::ui_thread().set_window_border_color(native, wanted);
        }
    }
}

/// What the system was told about the window border's color.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BorderState {
    /// Nothing yet.
    Unsent,
    /// This color (`None`: the system's own).
    Sent(Option<Rgb>),
}

impl CommandTarget for Frame {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        match cmd {
            Cmd::FullScreen => self.toggle_full_screen(wcx.window),
            Cmd::FullScreenCycle => self.cycle_full_screen(wcx),
            // The window moves the keyboard: it knows which of its parts has it.
            Cmd::FocusNextPane => wcx.request(WindowRequest::CycleFocus(Step::Next)),
            Cmd::FocusPreviousPane => wcx.request(WindowRequest::CycleFocus(Step::Previous)),
            _ => {}
        }
    }

    fn enabled(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }

    fn checked(&self, cmd: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        match cmd {
            Cmd::FullScreenCycle => Some(self.tab_only),
            _ => None,
        }
    }
}

/// Whether the window shows its own frame (neither maximized nor full screen).
fn framed(window: &Window) -> bool {
    !window.is_maximized() && !window.is_fullscreen()
}

/// The width of the look's colored frame at the left, right and lower edge of `window`.
pub(super) fn margin(p: &Palette, window: &Window) -> f32 {
    if framed(window) { p.look.sizes().window_frame } else { 0.0 }
}

/// Resize handles along the edges and corners, above everything else.
pub(super) fn resize_edges(window: &Window) -> Option<AnyElement> {
    if !framed(window) {
        return None;
    }
    let b = px(m::RESIZE_BORDER);
    let edge = |id: &'static str, e: ResizeEdge, cursor: CursorStyle| {
        div().id(id).absolute().cursor(cursor).on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            resize(window, e);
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
        .child(corner(edge("corner_tr", ResizeEdge::TopRight, CursorStyle::ResizeUpRightDownLeft)).top_0().right_0())
        .child(
            corner(edge("corner_bl", ResizeEdge::BottomLeft, CursorStyle::ResizeUpRightDownLeft)).bottom_0().left_0(),
        )
        .child(
            corner(edge("corner_br", ResizeEdge::BottomRight, CursorStyle::ResizeUpLeftDownRight)).bottom_0().right_0(),
        );
    Some(layer.into_any_element())
}

impl Frame {
    /// The border around the window in the active tab's folder color (the divider color without one). Where the
    /// system draws the border (Windows 11) it gets the color instead (the system's own without a folder color).
    pub(super) fn border(&mut self, p: &Palette, wcx: &mut WinCx<'_, '_>) -> Option<AnyElement> {
        let settings = SettingsStore::read(wcx.cx);
        let color = if settings.list.folder_colors.is_empty() {
            None
        } else {
            settings.list.folder_colors.inherited(&wcx.read.tabs().strip().active_tab().place().to_path())
        };
        if filemar_platform::current().capabilities().system_border {
            let wanted = if wcx.window.is_fullscreen() { None } else { color };
            self.send_border(wanted, wcx.window);
            return None;
        }
        if !framed(wcx.window) {
            return None;
        }
        let edge = p.surface(Part::WindowEdge, State::Rest);
        let color = color.map_or(edge.border, RgbExt::to_rgba);
        Some(div().absolute().inset_0().border_1().dress(&edge).border_color(color).into_any_element())
    }
}

/// Makes `bar` (the status bar) a handle that moves the window; double click maximizes.
pub(super) fn move_handle(bar: Stateful<gpui::Div>, window: &Window, cx: &mut Context<Root>) -> Stateful<gpui::Div> {
    if window.is_fullscreen() {
        return bar;
    }
    bar.on_mouse_down(
        MouseButton::Left,
        cx.listener(|root, _, window, cx| root.with_part(frame::at, window, cx, |f, _| f.press_title(true))),
    )
    .on_mouse_up(
        MouseButton::Left,
        cx.listener(|root, _, window, cx| root.with_part(frame::at, window, cx, |f, _| f.press_title(false))),
    )
    .on_mouse_move(cx.listener(|root, _, window, cx| {
        if root.with_part(frame::at, window, cx, |f, _| f.take_title_press()) {
            drag(window, WindowDrag::Move, |window| window.start_window_move());
        }
    }))
    .on_click(|e: &ClickEvent, window, _| {
        if e.click_count() == 2 {
            toggle_maximized(window);
        }
    })
}

/// The resize grip at the right end of the status bar (only for a framed window).
pub(super) fn resize_grip(p: &Palette, window: &Window) -> Option<AnyElement> {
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
        .tooltip(Tooltip::text(filemar_i18n::t("window.resize_window")))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            cx.stop_propagation();
            resize(window, ResizeEdge::BottomRight);
        })
        .child(glyphs::glyph(Glyph::Grip, m::RESIZE_GRIP, p.text_tertiary));
    Some(grip.into_any_element())
}

/// Resizes the window at `edge` with the pressed left button.
fn resize(window: &mut Window, edge: ResizeEdge) {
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
    drag(window, to, |window| window.start_window_resize(edge));
}

/// Moves or resizes the window with the pressed left button: through the platform where GPUI's own call does
/// nothing (Windows), else with `toolkit`.
fn drag(window: &mut Window, to: WindowDrag, toolkit: impl FnOnce(&mut Window)) {
    let native = native_window(window);
    let handled = native.map(|native| filemar_platform::ui_thread().begin_window_drag(native, to));
    if handled != Some(Handled::Done) {
        toolkit(window);
    }
}

fn corner(d: Stateful<gpui::Div>) -> Stateful<gpui::Div> {
    d.size(px(m::RESIZE_BORDER * 2.0))
}

/// Whether the system itself maximizes and restores on the caption button and the title bar's double click.
pub(super) fn system_caption() -> bool {
    filemar_platform::current().capabilities().system_caption
}

/// Maximizes the window, or restores it when it is maximized. For places the system does not handle itself (the
/// status bar; title bar and caption button where `system_caption` is off): GPUI's `zoom_window` toggles on X11
/// and Wayland but only ever maximizes on Windows, so the platform gets the first say.
pub(super) fn toggle_maximized(window: &mut Window) {
    let handled = native_window(window).map(|native| filemar_platform::ui_thread().toggle_maximized(native));
    if handled != Some(Handled::Done) {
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

pub(super) use super::bars::frame_at as at;
