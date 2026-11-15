//! The UI of one window: title bar with the tabs, navigation bar, the
//! active tab's file list and the status bar. Shortcuts go through the command registry ([`keyboard`]); what a
//! command does is in [`commands`]. State shared by all windows lives in the [`Shared`](crate::shared::Shared)
//! global.

mod address;
mod archive;
mod bench;
pub use bench::BarState;
pub use keyboard::fixed_use;
mod canvas_targets;
mod chips;
mod chrome;
mod clipboard;
mod command_state;
mod commands;
mod context_menu;
mod dialog;
mod dnd;
mod external;
mod file_ops;
mod file_tab;
mod find_box;
mod focus;
mod frame;
mod group_host;
mod keyboard;
mod layout;
mod level_offers;
mod list_glue;
mod menu_bar;
mod menu_extras;
mod nav_bar;
mod navigation;
mod node_commands;
pub mod node_favorites;
mod node_open;
mod op_cards;
mod ops_commands;
mod ops_view;
mod outside;
mod overlay;
mod palette;
pub mod parts;
mod plugin_chips;
mod plugin_general;
pub mod plugin_glue;
mod plugin_info;
mod plugin_menus;
mod plugin_order_menu;
mod plugin_progress;
mod plugin_selection;
mod plugin_silent;
pub mod plugin_tabs;
mod plugin_targets;
mod plugin_ui;
mod preview;
mod second;
mod side_row_menu;
mod sidebar;
mod sidebar_menu;
mod surfaces;
mod tab_actions;
mod tab_bar;
mod tab_drag;
pub mod tab_sessions;
mod task_cards;
mod terminal;
mod terminal_actions;
mod title_bar;
mod toolbar;
mod trash;
mod undo;
mod update_host;
mod update_status;
mod volumes;
mod window_ops;

pub use dnd::external_payload;
pub(crate) use frame::native_window;

use crate::list::{FileList, ListEvent};
use crate::shared::Shared;
use crate::tabs::Tabs;
use crate::widgets::menu::{MenuEntry, MenuEvent, PopupMenu};
use filemar_core::session::WindowSession;
use gpui::{
    AppContext as _, BorrowAppContext as _, Context, Entity, FocusHandle, Pixels, Point, SharedString, Subscription,
    Window,
};

pub struct Root {
    /// Session id of the window.
    pub id: String,
    pub tabs: Tabs,
    /// The open popup menu (context menu, menu bar) and where it is shown.
    menu: Option<(Entity<PopupMenu>, Point<Pixels>, Subscription)>,
    focus: FocusHandle,
    /// UI font family (from the machine cache).
    font: Option<SharedString>,
    menu_bar: menu_bar::MenuBarState,
    /// The drop-down open under a command bar button.
    tool_menu: toolbar::ToolMenu,
    /// The open command palette / quick jump.
    palette: Option<(Entity<palette::CommandPalette>, Subscription)>,
    /// Subscriptions to the tabs' lists and file viewers, by tab id.
    list_subs: Vec<(u64, Subscription)>,
    /// What waits for a file's tab to be saved (closing it or the window after "Save").
    after_unsaved: Option<file_tab::AfterUnsaved>,
    /// File operations of this window: panel, dialogs, undo stack, status message.
    pub(crate) fops: file_ops::FileOpsState,
    /// Preview pane and quick look (`preview.rs`).
    previews: preview::Previews,
    /// The open modal dialog (`dialog.rs`).
    dialogs: dialog::Dialogs,
    /// Title bar, navigation bar and pane, window state (`chrome.rs`).
    chrome: chrome::Chrome,
    /// The search box and the quick filter chips (`find_box.rs`, `chips.rs`).
    find: crate::find::FindUi,
    /// The second list (dual pane, `second.rs`) and whether it has the focus.
    second: Option<second::SecondPane>,
    second_focused: bool,
    /// What the plugins last heard about this window (`plugin_ui.rs`).
    plugin_seen: plugin_ui::PluginSeen,
    plugin_selections: plugin_selection::SeenSelections,
    /// The plugins' surfaces in this window (API 0.9).
    surfaces: surfaces::SurfacesUi,
    /// The bars as cached views, made at the first render (`parts.rs`).
    parts: Option<parts::Parts>,
}

impl Root {
    pub fn new(session: WindowSession, font: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let chrome = chrome::Chrome::new(&session, cx);
        let saved_tabs = session.tabs.clone();
        let bundle =
            crate::windows::TabBundle { tabs: session.tabs, groups: session.groups, active: session.active_tab };
        let find = Self::new_find(window, cx);
        let mut root = Root {
            id: if session.id.is_empty() { filemar_core::ids::new_id() } else { session.id },
            tabs: Tabs::from_bundle(bundle),
            menu: None,
            focus: cx.focus_handle(),
            font: font.map(SharedString::from),
            list_subs: Vec::new(),
            after_unsaved: None,
            palette: None,
            menu_bar: Default::default(),
            tool_menu: None,
            fops: file_ops::FileOpsState::new(cx),
            previews: preview::Previews::new(window, cx),
            dialogs: Default::default(),
            chrome,
            find,
            second: None,
            second_focused: false,
            plugin_seen: Default::default(),
            plugin_selections: Default::default(),
            surfaces: Default::default(),
            parts: None,
        };
        root.init_file_ops(window, cx);
        root.restore_terminals(&saved_tabs, window, cx);
        root.ensure_list(window, cx);
        let dual = &root.chrome.dual_pane;
        if dual.visible && !dual.path.is_empty() {
            root.open_second(std::path::PathBuf::from(&dual.path), window, cx);
        }
        root.init_chrome(window, cx);
        root.focus_list(window, cx);
        // Settings changes (theme, language, keymap) re-render every window.
        cx.observe_global::<Shared>(|_, cx| cx.notify()).detach();
        root
    }

    /// Creates the file list of the active tab when it is shown for the first time (restored tabs load lazily).
    fn ensure_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A file's tab has its viewer instead.
        if self.ensure_file_view(window, cx) {
            return;
        }
        let tab = self.tabs.active_tab_mut();
        // Shell tabs have no file list.
        if tab.list.is_some() || tab.terms.shell_tab {
            return;
        }
        let path = tab.path.clone();
        let (view, sort, sort_plugin) = (tab.view, tab.saved.sort, tab.saved.sort_plugin.clone());
        let id = tab.id;
        // An item to select once the folder is read (a folder opened from outside with `/select,`).
        let select = tab.pending_select.take();
        let platform = Shared::get(cx).platform;
        let list = cx.new(|cx| {
            let settings = Shared::get(cx).settings.clone();
            let mut list = FileList::new(platform, &settings, cx);
            list.show_folder(path, cx);
            if let Some(view) = view {
                list.restore_view(view, cx);
            }
            if let Some(sort) = sort {
                list.set_sort(sort, cx);
            }
            if let Some(key) = sort_plugin {
                list.set_plugin_sort(Some(key), sort.is_some_and(|s| s.descending), cx);
            }
            list.reselect_names(select.into_iter().collect());
            list
        });
        let sub = cx.subscribe_in(&list, window, move |root, _, event: &ListEvent, window, cx| {
            root.list_event(id, event, window, cx)
        });
        let observe = self.observe_list(&list, cx);
        self.list_subs.push((id, sub));
        self.list_subs.push((id, observe));
        self.tabs.active_tab_mut().list = Some(list);
    }

    fn list_event(&mut self, tab_id: u64, event: &ListEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.tabs.iter_mut().find(|t| t.id == tab_id) else { return };
        match event {
            ListEvent::Navigated { from, to } => {
                let case = Shared::get(cx).platform.path_case();
                tab.history.navigated(&from.to_string_lossy(), &to.to_string_lossy(), case);
                tab.path = to.clone();
                cx.update_global::<Shared, _>(|shared, _| shared.visited(to));
                let to = to.clone();
                self.terminals_follow(&to, cx);
                self.tabs.changed = true;
            }
            ListEvent::Shown(folder) => {
                tab.path = folder.clone();
                self.tabs.changed = true;
            }
            ListEvent::ContextMenu(at) => {
                self.second_focused = false;
                self.show_list_context_menu(*at, window, cx)
            }
            _ => {
                if let Some(list) = tab.list.clone() {
                    self.list_glue_event(list, event, window, cx);
                }
            }
        }
        cx.notify();
    }

    pub fn focus_list(&self, window: &mut Window, cx: &mut Context<Self>) {
        // An open dialog keeps the focus: tab commands from the settings (a group's name, typed key by key) must not
        // take it away from the dialog's field.
        if self.has_dialog() {
            return;
        }
        if let Some(file) = self.active_file() {
            let focus = gpui::Focusable::focus_handle(file.read(cx), cx);
            window.focus(&focus, cx);
        } else if let Some(focus) = self.view_surface_focus(cx) {
            // A plugin's view in place of the list (API 0.9).
            window.focus(&focus, cx);
        } else if let Some(list) = self.active_list() {
            let focus = list.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
        }
    }

    /// Shows tab `index`, creating its list on first show.
    pub fn activate_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.activate(index);
        self.ensure_list(window, cx);
        self.focus_list(window, cx);
        cx.notify();
    }

    /// Opens a popup menu at window position `at`; it closes itself when an entry is chosen or on a click outside.
    pub fn open_menu(
        &mut self,
        entries: Vec<MenuEntry>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = PopupMenu::open(entries, window, cx);
        let sub = cx.subscribe_in(&menu, window, |root, menu, _: &MenuEvent, window, cx| {
            // The chosen entry may have given the focus elsewhere (address bar, a dialog): it keeps it.
            let menu_focus = gpui::Focusable::focus_handle(menu.read(cx), cx);
            if menu_focus.contains_focused(window, cx) || window.focused(cx).is_none() {
                root.focus_list(window, cx);
            }
            root.menu = None;
            cx.notify();
        });
        self.menu = Some((menu, at, sub));
        cx.notify();
    }
}
