//! The UI of one window (the GPUI port of `crates/filemar/src/app/`): title bar with the tabs, navigation bar, the
//! active tab's file list and the status bar. Shortcuts go through the command registry ([`keyboard`]); what a
//! command does is in [`commands`]. State shared by all windows lives in the [`Shared`](crate::shared::Shared)
//! global.

mod archive;
mod clipboard;
mod command_state;
mod commands;
mod context_menu;
mod dialog;
mod dnd;
mod external;
mod file_ops;
mod keyboard;
mod layout;
mod menu_bar;
mod ops_commands;
mod ops_view;
mod palette;
mod process;
mod update_host;

pub use process::install_update;
mod toolbar;

pub use dnd::external_payload;
mod list_glue;
mod preview;
mod terminal;
mod terminal_actions;

use crate::list::{FileList, ListEvent};
use crate::shared::Shared;
use crate::tabs::{Tab, Tabs};
use crate::widgets::menu::{MenuEntry, MenuEvent, PopupMenu};
use filemar_core::session::WindowSession;
use gpui::{
    AppContext as _, BorrowAppContext as _, Context, Entity, FocusHandle, Pixels, Point, SharedString, Subscription,
    Window,
};
use std::path::PathBuf;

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
    /// Subscriptions to the tabs' lists, by tab id.
    list_subs: Vec<(u64, Subscription)>,
    /// File operations of this window: panel, dialogs, undo stack, status message.
    pub(crate) fops: file_ops::FileOpsState,
    /// Preview pane and quick look (`preview.rs`).
    previews: preview::Previews,
    /// The open modal dialog (`dialog.rs`).
    dialogs: dialog::Dialogs,
}

impl Root {
    pub fn new(session: WindowSession, font: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tabs = session.tabs.iter().map(|t| Tab::new(PathBuf::from(&t.path))).collect();
        let mut root = Root {
            id: if session.id.is_empty() { filemar_core::ids::new_id() } else { session.id },
            tabs: Tabs::new(tabs, session.active_tab),
            menu: None,
            focus: cx.focus_handle(),
            font: font.map(SharedString::from),
            list_subs: Vec::new(),
            palette: None,
            menu_bar: Default::default(),
            tool_menu: None,
            fops: file_ops::FileOpsState::new(cx),
            previews: preview::Previews::new(window, cx),
            dialogs: Default::default(),
        };
        root.init_file_ops(window, cx);
        root.restore_terminals(&session.tabs, window, cx);
        root.ensure_list(window, cx);
        root.focus_list(window, cx);
        // Settings changes (theme, language, keymap) re-render every window.
        cx.observe_global::<Shared>(|_, cx| cx.notify()).detach();
        root
    }

    /// Creates the file list of the active tab when it is shown for the first time (restored tabs load lazily).
    fn ensure_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.tabs.active_tab_mut();
        if tab.list.is_some() {
            return;
        }
        let path = tab.path.clone();
        let id = tab.id;
        let platform = Shared::get(cx).platform;
        let list = cx.new(|cx| {
            let settings = Shared::get(cx).settings.clone();
            let mut list = FileList::new(platform, &settings, cx);
            list.show_folder(path, cx);
            list
        });
        let sub = cx.subscribe_in(&list, window, move |root, _, event: &ListEvent, window, cx| {
            root.list_event(id, event, window, cx)
        });
        let observe = cx.observe(&list, |_, _, cx| cx.notify());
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
            ListEvent::ContextMenu(at) => self.show_list_context_menu(*at, window, cx),
            _ => {
                if let Some(list) = tab.list.clone() {
                    self.list_glue_event(list, event, window, cx);
                }
            }
        }
        cx.notify();
    }

    pub fn active_list(&self) -> Option<Entity<FileList>> {
        self.tabs.active_list().cloned()
    }

    pub fn focus_list(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(list) = self.active_list() {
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
        let sub = cx.subscribe_in(&menu, window, |root, _, _: &MenuEvent, window, cx| {
            root.menu = None;
            root.focus_list(window, cx);
            cx.notify();
        });
        self.menu = Some((menu, at, sub));
        cx.notify();
    }
}
