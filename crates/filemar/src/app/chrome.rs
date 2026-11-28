//! The window frame's state and its bookkeeping: navigation bar and pane, geometry, full screen, the open dialog
//! of the tab bar, and – after every change – the window's entry in the registry (other windows list it), its
//! title and a session save.

use super::Root;
use super::title_bar::Caption;
use crate::nav::NavBar;
use crate::shared::Shared;
use crate::sidebar::{Row, Sidebar};
use crate::tabs::group_name::GroupName;
use crate::tabs::menu::BarAction;
use crate::theme::metrics as m;
use crate::widgets::cursor::{Move, page_rows};
use crate::window_list::{self, TabBundle, WindowInfo};
use filemar_core::session::{WindowGeometry, WindowSession};
use filemar_fs::path::Place;
use gpui::{App, Context, Entity, FocusHandle, Pixels, Subscription, Window, WindowBounds, WindowHandle};
use std::path::PathBuf;

/// A small dialog of the tab bar over the window.
pub(super) enum Overlay {
    GroupName(Entity<GroupName>, #[expect(dead_code, reason = "held to keep the subscription alive")] Subscription),
    /// "Close 5 tabs?" (and the group closed with them)
    ConfirmClose(Vec<u64>, Option<String>),
}

pub(super) struct Chrome {
    pub(super) nav: NavBar,
    pub(super) sidebar: Sidebar,
    sidebar_focus: FocusHandle,
    /// Scrolling of the pane's rows; the keyboard highlight is scrolled into view with it.
    sidebar_scroll: gpui::ScrollHandle,
    /// The keyboard highlight moved: the next draw scrolls it into view.
    sidebar_reveal: bool,
    /// A row of the pane being renamed in place (F2).
    pub(super) side_rename: Option<super::side_rename::SideRename>,
    /// The pane's row the running item command acts on instead of the list's selection (`Root::run_on_row`).
    pane_target: Option<Row>,
    sidebar_width: f32,
    /// Last known position and size, saved with the session.
    geometry: WindowGeometry,
    /// Full screen with the current tab only (Shift+F11): no title, menu, navigation, command or status bar.
    tab_only: bool,
    overlay: Option<Overlay>,
    /// Keyboard focus of the confirmation (Enter, Esc).
    overlay_focus: FocusHandle,
    /// The title bar was pressed: moving the pointer starts moving the window (Linux; Windows does it itself).
    title_move: bool,
    /// The caption button under the pointer (the close glyph turns white on red).
    caption_hover: Option<Caption>,
    /// The OS window title last set.
    title: String,
    /// The window under a detached tab drag, which shows a gap for the tabs.
    hover_target: Option<WindowHandle<Root>>,
    /// The border color last given to the system (Windows 11 draws the border; `None` = nothing sent yet).
    border_sent: Option<Option<[u8; 3]>>,
    /// [`crate::network::NetSnapshot::drives_changed`] as last seen: a new value reads "This PC" again.
    drives_seen: u64,
    /// The settings version and the saved searches (id, name) as last seen: a rename moves tabs not shown yet.
    searches_seen: (u64, Vec<(String, String)>),
    _observers: Vec<Subscription>,
}

impl Chrome {
    pub(super) fn new(session: &WindowSession, cx: &mut Context<Root>) -> Self {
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
            drives_seen: 0,
            searches_seen: (u64::MAX, Vec::new()),
            _observers: Vec::new(),
        }
    }

    /// Remembers position and size of a window that is neither maximized nor full screen.
    fn track_geometry(&mut self, window: &Window, cx: &App) {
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

    /// Per frame: a full screen the system ended ends the tab-only mode, and the OS window title follows the active
    /// tab's `name`. True when the title changed.
    fn sync_frame(&mut self, name: &str, window: &mut Window) -> bool {
        if self.tab_only && !window.is_fullscreen() {
            self.tab_only = false;
        }
        // Compared in place: this runs for every frame of the window.
        let shown = self.title.strip_suffix(filemar_core::APP_NAME).and_then(|t| t.strip_suffix(" – "));
        let title_changed = shown != Some(name);
        if title_changed {
            let title = format!("{name} – {}", filemar_core::APP_NAME);
            window.set_window_title(&title);
            self.title = title;
        }
        title_changed
    }

    /// Full screen with the current tab only.
    pub(super) fn tab_only(&self) -> bool {
        self.tab_only
    }

    /// F11: full screen on or off (always with the tab bar).
    pub(super) fn toggle_full_screen(&mut self, window: &mut Window) {
        self.tab_only = false;
        window.toggle_fullscreen();
    }

    /// Shift+F11: window → full screen with the tab bar → full screen with the current tab only → window.
    pub(super) fn cycle_full_screen(&mut self, window: &mut Window) {
        if !window.is_fullscreen() {
            self.tab_only = false;
            window.toggle_fullscreen();
        } else if !self.tab_only {
            self.tab_only = true;
            self.nav.end_edit();
            self.sidebar.focus = None;
        } else {
            self.tab_only = false;
            window.toggle_fullscreen();
        }
    }

    pub(super) fn sidebar_width(&self) -> f32 {
        self.sidebar_width
    }

    /// The pane's splitter dragged to window x `x`.
    pub(super) fn resize_sidebar(&mut self, x: f32, window: &Window) {
        let max = (f32::from(window.viewport_size().width) - 200.0).max(m::SIDEBAR_MIN_WIDTH);
        self.sidebar_width = x.clamp(m::SIDEBAR_MIN_WIDTH, max.min(600.0));
    }

    pub(super) fn sidebar_focus(&self) -> &FocusHandle {
        &self.sidebar_focus
    }

    pub(super) fn sidebar_scroll(&self) -> &gpui::ScrollHandle {
        &self.sidebar_scroll
    }

    /// The next draw scrolls the pane's keyboard highlight into view.
    pub(super) fn reveal_sidebar(&mut self) {
        self.sidebar_reveal = true;
    }

    /// Scrolls the pane's child `child` (the highlighted row) into view when the highlight moved.
    pub(super) fn scroll_to_revealed(&mut self, child: Option<usize>) {
        if std::mem::take(&mut self.sidebar_reveal)
            && let Some(child) = child
        {
            self.sidebar_scroll.scroll_to_item(child);
        }
    }

    /// Moves the pane's keyboard highlight by `mv` (rows at `zoom`) and scrolls it into view.
    pub(super) fn move_sidebar_focus(&mut self, mv: Move, zoom: f32) {
        let page = page_rows(self.sidebar_scroll.bounds().size.height, m::SIDEBAR_ROW_HEIGHT * zoom);
        self.sidebar.move_focus(mv, page);
        self.sidebar_reveal = true;
    }

    /// Gives the keyboard to the pane, starting at its first row (F6).
    pub(super) fn focus_sidebar(&mut self, window: &mut Window, cx: &mut Context<Root>) {
        if !Shared::get(cx).settings().show_sidebar || self.tab_only {
            return;
        }
        self.sidebar.focus = Some(0);
        self.sidebar_reveal = true;
        window.focus(&self.sidebar_focus, cx);
        cx.notify();
    }

    /// Whether `row` can expand into its subfolders: folders on this computer (not virtual, on a server or inside an
    /// archive, which the platform cannot list) not known to have none.
    pub(super) fn expandable(&self, row: &Row) -> bool {
        !row.file
            && !row.dim
            && !row.unreachable
            && row.action.is_none()
            && crate::archive::kind_of(&row.path).items_local()
            && !self.sidebar.tree.is_leaf(&row.path)
    }

    /// Reads the subfolders of newly expanded folders on a worker; the rows follow when they are there.
    pub(super) fn read_tree_folders(&mut self, cx: &mut Context<Root>) {
        let shared = Shared::get(cx);
        let (reader, hidden) = (filemar_platform::current().dir_reader(), shared.settings().show_hidden);
        let (wanted, batch) = self.sidebar.tree.take_wanted(hidden);
        // The expanded folders are watched, so their rows follow what happens in them.
        let expanded = self.sidebar.tree.expanded_version;
        if self.sidebar.watched_version != expanded {
            self.sidebar.watched_version = expanded;
            let folders = self.sidebar.tree.watched();
            crate::watch::FolderWatch::watch_for_window(cx.weak_entity().into(), folders, cx);
        }
        if wanted.is_empty() {
            return;
        }
        let work =
            move || -> Vec<_> { wanted.into_iter().map(|w| (w.read(reader.as_ref(), hidden), w.folder)).collect() };
        crate::worker::run(cx, "folder-tree", work, move |root, read, cx| {
            let Some(read) = read else { return };
            for (names, folder) in read {
                root.chrome.sidebar.tree.apply_read(folder, names, batch);
            }
            cx.notify();
        });
    }

    /// The pane's row the running item command acts on.
    pub(super) fn pane_target(&self) -> Option<&Row> {
        self.pane_target.as_ref()
    }

    /// Sets the pane's row item commands act on; returns the one before.
    pub(super) fn set_pane_target(&mut self, row: Option<Row>) -> Option<Row> {
        std::mem::replace(&mut self.pane_target, row)
    }

    pub(super) fn overlay(&self) -> Option<&Overlay> {
        self.overlay.as_ref()
    }

    pub(super) fn overlay_focus(&self) -> &FocusHandle {
        &self.overlay_focus
    }

    pub(super) fn open_overlay(&mut self, overlay: Overlay) {
        self.overlay = Some(overlay);
    }

    pub(super) fn take_overlay(&mut self) -> Option<Overlay> {
        self.overlay.take()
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

    /// The window under a detached tab drag is now `target` (with the drop x and the number of tabs): the one before
    /// stops showing the gap, the new one shows it.
    pub(super) fn set_hover_target(
        &mut self,
        target: Option<(WindowHandle<Root>, f32, usize)>,
        cx: &mut Context<Root>,
    ) {
        let previous = self.hover_target.take();
        if let Some(old) = previous.filter(|old| target.as_ref().is_none_or(|(h, _, _)| h != old)) {
            cx.defer(move |cx| {
                let _ = old.update(cx, |root, _, cx| root.tab_hover(None, cx));
            });
        }
        if let Some((handle, x, n)) = target {
            self.hover_target = Some(handle);
            cx.defer(move |cx| {
                let _ = handle.update(cx, |root, _, cx| root.tab_hover(Some((x, n)), cx));
            });
        }
    }

    /// The dragged tabs landed: the window under them took them (it shows no gap any more).
    pub(super) fn forget_hover_target(&mut self) {
        self.hover_target = None;
    }

    /// A tab drag ended (dropped, cancelled, taken): no window shows its gap any more, also not one of another
    /// process (a drop on that one already told it).
    pub(super) fn clear_hover_target(&mut self, cx: &mut Context<Root>) {
        crate::window_list::process(cx).hover_peer(None, 0, cx);
        if let Some(old) = self.hover_target.take() {
            cx.defer(move |cx| {
                let _ = old.update(cx, |root, _, cx| root.tab_hover(None, cx));
            });
        }
    }

    /// Gives the system the border color `wanted` (where it draws the border) when it changed.
    pub(super) fn send_border(&mut self, wanted: Option<[u8; 3]>, window: &Window) {
        if self.border_sent != Some(wanted)
            && let Some(native) = super::frame::native_window(window)
        {
            self.border_sent = Some(wanted);
            filemar_platform::ui_thread().set_window_border_color(native, wanted);
        }
    }

    /// The network snapshot's `drives_changed` is `seen`: true when drives came or went since the last call.
    pub(super) fn drives_changed(&mut self, seen: u64) -> bool {
        std::mem::replace(&mut self.drives_seen, seen) != seen
    }

    /// The saved searches renamed since the last call (here, in another window or by undo) as (old, new) paths.
    /// Runs every frame: compares the settings version first.
    pub(super) fn renamed_searches(&mut self, cx: &App) -> Vec<(PathBuf, PathBuf)> {
        let shared = Shared::get(cx);
        if self.searches_seen.0 == shared.settings_version() {
            return Vec::new();
        }
        let now: Vec<(String, String)> =
            shared.settings().saved_searches.iter().map(|s| (s.id.clone(), s.name.clone())).collect();
        let old = std::mem::replace(&mut self.searches_seen, (shared.settings_version(), now)).1;
        let seen = &self.searches_seen.1;
        (old.iter())
            .filter_map(|(id, name)| {
                let (_, new) = seen.iter().find(|(i, n)| i == id && n != name)?;
                Some((Place::saved_search(name).into_path(), Place::saved_search(new).into_path()))
            })
            .collect()
    }

    /// The back (`true`) or forward button is pressed: held for `metrics::LONG_PRESS`, it opens its history menu
    /// below the bar at `x` (the release then is no click, and releasing over an entry chooses it).
    pub(super) fn hold_start(&mut self, back: bool, x: Pixels, window: &mut Window, cx: &mut Context<Root>) {
        self.nav.held = false;
        let at = gpui::point(x - gpui::px(8.0), gpui::px(m::TITLE_BAR_HEIGHT + m::NAV_BAR_HEIGHT - 4.0));
        self.nav.hold = Some(cx.spawn_in(window, async move |root, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs_f32(m::LONG_PRESS)).await;
            let _ = root.update_in(cx, |root, window, cx| {
                root.chrome.nav.hold = None;
                root.chrome.nav.held = true;
                root.open_history_menu(back, at, true, window, cx);
            });
        }));
    }

    /// The press on back or forward ended before its history menu opened.
    pub(super) fn hold_end(&mut self) {
        self.nav.hold = None;
    }

    /// The press on back or forward opened its history menu: its click is swallowed (once).
    pub(super) fn hold_consumed(&mut self) -> bool {
        std::mem::take(&mut self.nav.held)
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
            root.chrome.track_geometry(window, cx);
            root.publish(window, cx);
            window_list::schedule_save(cx);
        });
        let activation = cx.observe_window_activation(window, |root, window, cx| {
            root.menu_bar.alt_reset(window);
            if window.is_window_active() {
                window_list::activated(&root.id, cx);
            }
        });
        self.chrome._observers = vec![bounds, activation];
        // Windows: GPUI's drop target takes file paths only; virtual files (Outlook attachments) come through
        // the platform's wrapper in front of it.
        if let Some(native) = super::frame::native_window(window) {
            filemar_platform::ui_thread().accept_virtual_files(native);
        }
        self.chrome.track_geometry(window, cx);
        self.publish(window, cx);
    }

    /// Refreshes this window's entry in the registry.
    pub(super) fn publish(&mut self, window: &Window, cx: &mut Context<Self>) {
        let info = WindowInfo {
            id: self.id.clone(),
            title: self.tabs.strip().active_tab().title(cx).into_owned(),
            tabs: self.tabs.strip().tabs().len(),
            groups: self.tabs.places().group_infos(),
            handle: window.window_handle(),
            bounds: window.bounds(),
        };
        window_list::publish(info, cx);
    }

    /// The window's state for the session file.
    pub(crate) fn window_session(&self, cx: &gpui::App) -> WindowSession {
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
    /// sort order (`tabs::session::bundle` has no access to the entities).
    pub(super) fn live_bundle(&self, cx: &gpui::App) -> crate::window_list::TabBundle {
        let mut bundle = crate::tabs::session::bundle(&self.tabs);
        for (state, tab) in bundle.tabs.iter_mut().zip(self.tabs.strip().tabs()) {
            tab.terms().save(state, cx);
        }
        bundle
    }

    /// Bookkeeping before drawing: the active tab's list, the session, the registry and the window title.
    pub(super) fn sync_chrome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = &Shared::get(cx).settings();
        self.tabs.set_confirm_close(settings.confirm_close_tabs);
        self.tabs.strip_mut().set_new_tab_position(settings.new_tab_position);
        self.follow_saved_renames(cx);
        self.ensure_list(window, cx);
        let tabs = self.tabs.strip().tabs();
        self.list_subs.retain(|(id, _)| tabs.iter().any(|t| t.id() == *id));
        let name = self.tabs.strip().active_tab().title(cx);
        let title_changed = self.chrome.sync_frame(&name, window);
        if self.tabs.take_changed() || title_changed {
            self.publish(window, cx);
            window_list::schedule_save(cx);
        }
    }

    /// Tabs dropped onto this window (from another window) at window x `x`, or added at the end.
    pub(crate) fn receive_tabs(
        &mut self,
        bundle: TabBundle,
        x: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tabs.bar_mut().set_incoming(None);
        let len = self.tabs.strip().tabs().len();
        let at = x.map_or(len, |x| self.tabs.bar().tab_index_at(len, x));
        let ids = self.tabs.insert_bundle(bundle, at);
        // Shells of the tabs were parked by the window they come from.
        self.adopt_shells(&ids, window, cx);
        self.activate_tab(self.tabs.strip().active(), window, cx);
    }

    /// Tabs from another window hover over this window's bar at x `x` (`None`: they left or landed).
    pub(crate) fn tab_hover(&mut self, hover: Option<(f32, usize)>, cx: &mut Context<Self>) {
        if self.tabs.bar_mut().set_incoming(hover) {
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
