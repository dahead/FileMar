//! The window frame's state and its bookkeeping: navigation bar and pane, geometry, full screen, the open dialog
//! of the tab bar, and – after every change – the window's entry in the registry (other windows list it), its
//! title and a session save.

use super::Root;
use crate::nav::NavBar;
use crate::shared::Shared;
use crate::sidebar::Sidebar;
use crate::tabs::group_name::GroupName;
use crate::tabs::menu::BarAction;
use crate::theme::metrics as m;
use crate::windows::{self, TabBundle, WindowInfo};
use filemar_core::session::{WindowGeometry, WindowSession};
use gpui::{Context, Entity, FocusHandle, Subscription, Window, WindowBounds};

/// A small dialog of the tab bar over the window.
pub enum Overlay {
    GroupName(Entity<GroupName>, #[expect(dead_code, reason = "held to keep the subscription alive")] Subscription),
    /// "Close 5 tabs?" (and the group closed with them)
    ConfirmClose(Vec<u64>, Option<String>),
}

pub struct Chrome {
    pub nav: NavBar,
    pub sidebar: Sidebar,
    pub sidebar_focus: FocusHandle,
    /// Scrolling of the pane's rows; the keyboard highlight is scrolled into view with it.
    pub sidebar_scroll: gpui::ScrollHandle,
    /// The keyboard highlight moved: the next draw scrolls it into view.
    pub sidebar_reveal: bool,
    /// A row of the pane being renamed in place (F2).
    pub side_rename: Option<super::side_rename::SideRename>,
    /// The pane's row the running item command acts on instead of the list's selection (`Root::run_on_row`).
    pub pane_target: Option<crate::sidebar::Row>,
    pub sidebar_width: f32,
    /// Last known position and size, saved with the session.
    pub geometry: WindowGeometry,
    /// Full screen with the current tab only (Shift+F11): no title, menu, navigation, command or status bar.
    pub tab_only: bool,
    pub overlay: Option<Overlay>,
    /// Keyboard focus of the confirmation (Enter, Esc).
    pub overlay_focus: FocusHandle,
    /// The title bar was pressed: moving the pointer starts moving the window (Linux; Windows does it itself).
    pub title_move: bool,
    /// The caption button under the pointer (the close glyph turns white on red).
    pub caption_hover: Option<super::title_bar::Caption>,
    /// The OS window title last set.
    pub title: String,
    /// The window under a detached tab drag, which shows a gap for the tabs.
    pub hover_target: Option<gpui::WindowHandle<Root>>,
    /// The border color last given to the system (Windows 11 draws the border; `None` = nothing sent yet).
    pub border_sent: Option<Option<[u8; 3]>>,
    /// The width the status bar was last laid out with (for the self-test).
    pub status_width: std::rc::Rc<std::cell::Cell<f32>>,
    /// [`crate::network::NetSnapshot::drives_changed`] as last seen: a new value reads "This PC" again.
    pub drives_seen: u64,
    /// The settings version and the saved searches (id, name) as last seen: a rename moves tabs not shown yet.
    pub searches_seen: (u64, Vec<(String, String)>),
    _observers: Vec<Subscription>,
}

impl Chrome {
    pub fn new(session: &WindowSession, cx: &mut Context<Root>) -> Self {
        Chrome {
            nav: NavBar::default(),
            sidebar: Sidebar::default(),
            sidebar_focus: cx.focus_handle(),
            sidebar_scroll: gpui::ScrollHandle::new(),
            sidebar_reveal: false,
            side_rename: None,
            pane_target: None,
            sidebar_width: if session.sidebar_width > 0.0 { session.sidebar_width } else { m::SIDEBAR_WIDTH },
            geometry: session.geometry,
            tab_only: false,
            overlay: None,
            overlay_focus: cx.focus_handle(),
            title_move: false,
            caption_hover: None,
            title: String::new(),
            hover_target: None,
            border_sent: None,
            status_width: Default::default(),
            drives_seen: 0,
            searches_seen: (u64::MAX, Vec::new()),
            _observers: Vec::new(),
        }
    }
}

impl Root {
    /// Connects the window to the registry: closing, moving and resizing, activation.
    pub(super) fn init_chrome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |root, cx| root.close_requested(window, cx)).unwrap_or(true)
        });
        let bounds = cx.observe_window_bounds(window, |root, window, cx| {
            root.track_geometry(window, cx);
            root.publish(window, cx);
            windows::session::schedule_save(cx);
        });
        let activation = cx.observe_window_activation(window, |root, window, cx| {
            root.alt_reset(window);
            if window.is_window_active() {
                windows::activated(&root.id, cx);
            }
        });
        self.chrome._observers = vec![bounds, activation];
        // Windows: GPUI's drop target takes file paths only; virtual files (Outlook attachments) come through
        // the platform's wrapper in front of it.
        if let Some(native) = super::frame::native_window(window) {
            Shared::get(cx).platform.accept_virtual_files(native);
        }
        self.track_geometry(window, cx);
        self.publish(window, cx);
    }

    /// Remembers position and size of a window that is neither maximized nor full screen.
    fn track_geometry(&mut self, window: &Window, cx: &gpui::App) {
        let known = windows::Windows::get(cx).positions_known;
        let g = &mut self.chrome.geometry;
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

    /// Refreshes this window's entry in the registry.
    pub(super) fn publish(&mut self, window: &Window, cx: &mut Context<Self>) {
        let info = WindowInfo {
            id: self.id.clone(),
            title: self.tabs.active_tab().title(cx).into_owned(),
            tabs: self.tabs.tabs.len(),
            groups: self.tabs.group_infos(),
            handle: window.window_handle().downcast::<Root>().expect("a filemar window"),
            bounds: window.bounds(),
        };
        windows::publish(info, cx);
    }

    /// The window's state for the session file.
    pub fn window_session(&self, cx: &gpui::App) -> WindowSession {
        let bundle = self.live_bundle(cx);
        WindowSession {
            id: self.id.clone(),
            tabs: bundle.tabs,
            groups: bundle.groups,
            active_tab: bundle.active,
            geometry: self.chrome.geometry,
            sidebar_width: self.chrome.sidebar_width,
            closed_at: None,
        }
    }

    /// The window's tabs as saved (session, tab sessions): with their shells and their lists' current view and
    /// sort order (`Tabs::bundle` has no access to the entities).
    pub(super) fn live_bundle(&self, cx: &gpui::App) -> crate::windows::TabBundle {
        let mut bundle = self.tabs.bundle();
        for (state, tab) in bundle.tabs.iter_mut().zip(&self.tabs.tabs) {
            tab.terms.save(state, cx);
        }
        bundle
    }

    /// Bookkeeping before drawing: the active tab's list, the session, the registry and the window title.
    pub(super) fn sync_chrome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = &Shared::get(cx).settings;
        self.tabs.confirm_close = settings.confirm_close_tabs;
        self.tabs.new_tab_position = settings.new_tab_position;
        self.follow_saved_renames(cx);
        self.ensure_list(window, cx);
        let tabs = &self.tabs.tabs;
        self.list_subs.retain(|(id, _)| tabs.iter().any(|t| t.id == *id));
        if self.chrome.tab_only && !window.is_fullscreen() {
            self.chrome.tab_only = false;
        }
        // Compared in place: this runs for every frame of the window.
        let name = self.tabs.active_tab().title(cx);
        let shown = self.chrome.title.strip_suffix(filemar_core::APP_NAME).and_then(|t| t.strip_suffix(" – "));
        let title_changed = shown != Some(&*name);
        if title_changed {
            let title = format!("{name} – {}", filemar_core::APP_NAME);
            window.set_window_title(&title);
            self.chrome.title = title;
        }
        if std::mem::take(&mut self.tabs.changed) || title_changed {
            self.publish(window, cx);
            windows::session::schedule_save(cx);
        }
    }

    /// Tabs dropped onto this window (from another window) at window x `x`, or added at the end.
    pub fn receive_tabs(&mut self, bundle: TabBundle, x: Option<f32>, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.set_incoming(None);
        let len = self.tabs.tabs.len();
        let at = x.map_or(len, |x| self.tabs.bar.tab_index_at(len, x));
        let ids = self.tabs.insert_bundle(bundle, at);
        // Shells of the tabs were parked by the window they come from.
        self.adopt_shells(&ids, window, cx);
        self.activate_tab(self.tabs.active, window, cx);
    }

    /// Tabs from another window hover over this window's bar at x `x` (`None`: they left or landed).
    pub fn tab_hover(&mut self, hover: Option<(f32, usize)>, cx: &mut Context<Self>) {
        if self.tabs.bar.incoming != hover {
            self.tabs.set_incoming(hover);
            cx.notify();
        }
    }

    /// Applies what the tab bar asks for.
    pub(super) fn bar_actions(&mut self, actions: Vec<BarAction>, window: &mut Window, cx: &mut Context<Self>) {
        for action in actions {
            self.bar_action(action, window, cx);
        }
    }
}
