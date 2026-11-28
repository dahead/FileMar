//! The UI of one window: title bar with the tabs, navigation bar, the
//! active tab's file list and the status bar. Shortcuts go through the command registry ([`keyboard`]); what a
//! command does is in [`commands`]. State shared by all windows lives in the [`Shared`](crate::shared::Shared)
//! global.
#![allow(clippy::multiple_inherent_impl, clippy::partial_pub_fields, reason = "migrated in M8")]

mod address;
mod address_go;
mod archive;
mod chips;
mod chrome;
mod clipboard;
mod command_state;
mod commands;
mod compare;
mod compare_bar;
pub(crate) mod compare_files;
mod compare_result_bar;
mod compare_work;
mod context_menu;
mod dialog;
pub(crate) mod dnd;
mod external;
mod file_ops;
mod filter_field;
mod find_box;
mod focus;
mod folder_open_with;
mod frame;
pub(crate) mod group_host;
mod half_header;
mod items;
mod keyboard;
mod layout;
mod list_glue;
mod menu_bar;
mod menu_extras;
mod nav_bar;
mod navigation;
mod op_cards;
mod ops_commands;
mod ops_view;
mod outside;
mod overlay;
mod palette;
pub(crate) mod parts;
mod preview;
mod remote_clip;
mod remote_connect;
mod remote_edit;
mod saved_searches;
mod shelf;
mod side_column;
mod side_drag;
mod side_empty;
mod side_marks;
mod side_rename;
mod side_row_menu;
mod sidebar;
mod sidebar_menu;
mod split;
mod split_drop;
mod store_notice;
mod sync;
mod tab_actions;
mod tab_bar;
mod tab_drag;
mod tab_drag_out;
pub(crate) mod tab_sessions;
mod tagging;
mod terminal;
mod terminal_actions;
mod title_bar;
mod tool_cycle;
mod toolbar;
mod transfer_to;
mod trash;
mod undo;
mod update_host;
mod update_status;
mod volumes;
mod window_ops;

use crate::list::{FileList, ListEvent};
use crate::shared::Shared;
use crate::tabs::Tabs;
use crate::widgets::menu::{MenuEntry, MenuEvent, PopupMenu};
use filemar_core::session::WindowSession;
use gpui::{
    AppContext as _, BorrowAppContext as _, Context, Entity, FocusHandle, Focusable as _, Pixels, Point, SharedString,
    Subscription, Window,
};

pub(crate) struct Root {
    /// Session id of the window.
    pub(crate) id: String,
    pub(crate) tabs: Tabs,
    /// The open popup menu (context menu, menu bar) and where it is shown.
    menu: Option<(Entity<PopupMenu>, Point<Pixels>, Subscription)>,
    focus: FocusHandle,
    /// UI font family (from the machine cache).
    font: Option<SharedString>,
    menu_bar: menu_bar::MenuBarState,
    /// The drop-downs of the command bar's buttons (`toolbar.rs`).
    tool_menu: toolbar::ToolMenu,
    /// The open command palette / quick jump (`palette.rs`).
    palette: palette::PaletteUi,
    /// Subscriptions to the tabs' lists, by tab id.
    list_subs: Vec<(u64, Subscription)>,
    /// The active tab swapped its list for the jobs view or back: the new one takes the focus once it exists.
    refocus: bool,
    /// File operations of this window: panel, dialogs, undo stack, status message.
    fops: file_ops::FileOpsState,
    /// Preview pane and quick look (`preview.rs`).
    previews: preview::Previews,
    /// The open modal dialog (`dialog.rs`).
    dialogs: dialog::Dialogs,
    /// Title bar, navigation bar and pane, window state (`chrome.rs`).
    chrome: chrome::Chrome,
    /// The search box, the command bar's filter and the quick filter chips (`find_box.rs`, `filter_field.rs`,
    /// `chips.rs`).
    find: crate::find::FindUi,
    /// The split view's splitter (`split.rs`).
    split: split::SplitUi,
    /// Comparing the two lists (`compare.rs`).
    compare: compare::CompareState,
    /// The bars as cached views, made at the first render (`parts.rs`).
    parts: Option<parts::Parts>,
    /// The shelf's button, flyout, drop zone and flights (`shelf.rs`).
    shelf: shelf::ShelfUi,
    /// The right column's width and splitter drags (`side_column.rs`).
    side: side_column::SideColumn,
    /// Drops the popups when the window closes ([`Root::window_closed`]).
    closed: Option<Subscription>,
}

impl Root {
    pub(crate) fn new(
        session: WindowSession,
        font: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let chrome = chrome::Chrome::new(&session, cx);
        let bundle = crate::window_list::TabBundle {
            tabs: session.tabs,
            groups: session.groups,
            active: session.active_tab,
            ..Default::default()
        };
        let find = crate::find::FindUi::new(window, cx, Self::find_event, Self::filter_event);
        let mut root = Root {
            id: if session.id.is_empty() { filemar_fs::ids::new_id() } else { session.id },
            tabs: crate::tabs::session::tabs_from_bundle(bundle),
            menu: None,
            focus: cx.focus_handle(),
            font: font.map(SharedString::from),
            list_subs: Vec::new(),
            refocus: false,
            palette: Default::default(),
            menu_bar: Default::default(),
            tool_menu: Default::default(),
            fops: file_ops::FileOpsState::new(cx),
            previews: preview::Previews::new(window, cx),
            dialogs: Default::default(),
            chrome,
            find,
            split: Default::default(),
            compare: Default::default(),
            parts: None,
            shelf: shelf::ShelfUi::new(cx),
            side: Default::default(),
            closed: None,
        };
        root.init_file_ops(window, cx);
        root.restore_terminals(None, window, cx);
        root.ensure_list(window, cx);
        root.init_chrome(window, cx);
        root.focus_list(window, cx);
        // Settings changes (theme, language, keymap) re-render every window.
        cx.observe_global::<Shared>(|_, cx| cx.notify()).detach();
        let (own, weak) = (window.window_handle().window_id(), cx.weak_entity());
        root.closed = Some(cx.on_window_closed(move |cx, id| {
            if id == own
                && let Some(root) = weak.upgrade()
            {
                root.update(cx, |root, cx| root.window_closed(cx));
            }
        }));
        root
    }

    /// The window is gone. Menu entries, the palette and dialogs hold this root in their closures while it holds
    /// them: dropped here, or a window closed with a menu open would never be freed (nor its shells end).
    /// Its operations' cards and undo entries go too (`Operations::window_closed`).
    fn window_closed(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        self.tool_menu.close();
        self.palette.close();
        self.menu_bar.drop_menu();
        self.dialogs.clear();
        self.closed = None;
        let id = self.id.clone();
        cx.update_global::<crate::ops::Operations, _>(|ops, _| ops.window_closed(&id));
    }

    /// Creates the file lists of the active tab and its other half when they are shown for the first time
    /// (restored tabs load lazily).
    fn ensure_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_list_at(self.tabs.strip().active(), window, cx);
        if let Some(other) = self.tabs.other_half() {
            self.ensure_list_at(other, window, cx);
        }
        if std::mem::take(&mut self.refocus) {
            self.focus_list(window, cx);
        }
    }

    fn ensure_list_at(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.tabs.strip_mut().tab_mut(index);
        // Shell tabs have no file list; the jobs view has its own view.
        if tab.is_jobs() {
            if tab.content().jobs().is_none() {
                tab.content_mut().set_jobs(cx.new(crate::jobs::JobsView::new));
            }
            return;
        }
        if tab.content().list().is_some() || tab.terms().shell_tab() {
            return;
        }
        let path = tab.path().to_path_buf();
        let id = tab.id();
        // An item to select once the folder is read (a folder opened from outside with `/select,`).
        let select = tab.content_mut().take_pending_select();
        // The look the tab had (restored, duplicated); a new tab starts with the defaults.
        let look = tab.saved().look.clone();
        let list = cx.new(|cx| {
            let settings = Shared::get(cx).settings().clone();
            let mut list = FileList::new(&settings, cx);
            if let Some(look) = look {
                list.set_tab_look(look, cx);
            }
            list.show_folder(path, cx);
            list.reselect_names(select.into_iter().collect());
            list
        });
        let sub = cx.subscribe_in(&list, window, move |root, _, event: &ListEvent, window, cx| {
            root.list_event(id, event, window, cx)
        });
        let observe = self.observe_list(&list, cx);
        self.list_subs.push((id, sub));
        self.list_subs.push((id, observe));
        self.tabs.strip_mut().tab_mut(index).content_mut().set_list(list);
    }

    fn list_event(&mut self, tab_id: u64, event: &ListEvent, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(event, ListEvent::AltUsed) {
            return self.menu_bar.alt_used();
        }
        let Some(tab) = self.tabs.strip_mut().tabs_mut().find(|t| t.id() == tab_id) else { return };
        match event {
            ListEvent::Navigated { from, to } => {
                let case = filemar_platform::current().path_case();
                tab.history_mut().navigated(from, to, case);
                tab.set_path(to.clone());
                Shared::visited(to, cx);
                let (from, to) = (from.clone(), to.clone());
                self.tabs.mark_changed();
                if let Some(right) = self.half_of(tab_id) {
                    self.compare_follow(right, &from, &to, cx);
                }
            }
            ListEvent::Shown(folder) => {
                tab.set_path(folder.clone());
                if let Some(list) = tab.content().list().cloned() {
                    tab.saved_mut().look = Some(list.read(cx).own_look());
                }
                self.tabs.mark_changed();
            }
            ListEvent::LookChanged => {
                if let Some(list) = tab.content().list().cloned() {
                    tab.saved_mut().look = Some(list.read(cx).own_look());
                }
                self.tabs.mark_changed();
            }
            ListEvent::ContextMenu(at) => self.show_list_context_menu(*at, window, cx),
            _ => {
                if let Some(list) = tab.content().list().cloned() {
                    self.list_glue_event(list, event, window, cx);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn focus_list(&self, window: &mut Window, cx: &mut Context<Self>) {
        // An open dialog keeps the focus: tab commands from the settings (a group's name, typed key by key) must not
        // take it away from the dialog's field.
        if self.has_dialog() {
            return;
        }
        if let Some(list) = self.active_list() {
            let focus = list.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
        } else if let Some(jobs) = self.tabs.strip().active_tab().content().jobs().cloned() {
            window.focus(&jobs.focus_handle(cx), cx);
        }
    }

    /// Shows tab `index`, creating its list on first show.
    pub(crate) fn activate_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.strip_mut().activate(index);
        self.ensure_list(window, cx);
        self.focus_list(window, cx);
        cx.notify();
    }

    /// Opens a popup menu at window position `at`; it closes itself when an entry is chosen or on a click outside.
    /// What cannot be chosen now is left out (`menu::prune`), and a menu left with nothing does not open.
    pub(crate) fn open_menu(
        &mut self,
        entries: Vec<MenuEntry>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = crate::widgets::menu::prune(entries);
        if entries.is_empty() {
            return;
        }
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
