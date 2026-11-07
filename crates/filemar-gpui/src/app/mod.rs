//! The UI of one window (the GPUI port of `crates/filemar/src/app/`): title bar with the tabs, navigation bar, the
//! active tab's file list and the status bar. Shortcuts go through the command registry ([`keyboard`]); what a
//! command does is in [`commands`]. State shared by all windows lives in the [`Shared`](crate::shared::Shared)
//! global.

mod address;
mod chrome;
mod commands;
mod frame;
mod keyboard;
mod layout;
mod nav_bar;
mod navigation;
mod overlay;
mod sidebar;
mod tab_actions;
mod tab_bar;
mod tab_drag;
pub mod tab_sessions;
mod title_bar;
mod window_ops;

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
    /// Subscriptions to the tabs' lists, by tab id.
    list_subs: Vec<(u64, Subscription)>,
    /// Title bar, navigation bar and pane, window state (`chrome.rs`).
    chrome: chrome::Chrome,
}

impl Root {
    pub fn new(session: WindowSession, font: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let chrome = chrome::Chrome::new(&session, cx);
        let bundle =
            crate::windows::TabBundle { tabs: session.tabs, groups: session.groups, active: session.active_tab };
        let mut root = Root {
            id: if session.id.is_empty() { filemar_core::ids::new_id() } else { session.id },
            tabs: Tabs::from_bundle(bundle),
            menu: None,
            focus: cx.focus_handle(),
            font: font.map(SharedString::from),
            list_subs: Vec::new(),
            chrome,
        };
        root.ensure_list(window, cx);
        root.init_chrome(window, cx);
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
                self.tabs.changed = true;
            }
            ListEvent::Shown(folder) => {
                tab.path = folder.clone();
                self.tabs.changed = true;
            }
            ListEvent::ContextMenu(at) => {
                let entries = self.list_menu_entries(cx);
                self.open_menu(entries, *at, window, cx);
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

    /// Entries of the file list's context menu: commands from the registry.
    fn list_menu_entries(&self, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        use crate::commands::{Cmd, Command};
        let entity = cx.entity();
        let item = |cmd: Cmd| {
            let entity = entity.clone();
            let command = Command::get(cmd);
            MenuEntry::item(command.text(), move |window, cx| {
                entity.update(cx, |root, cx| root.run_command(cmd, window, cx));
            })
            .shortcut(command.shortcut_label())
        };
        vec![
            item(Cmd::Open),
            item(Cmd::OpenInNewTab),
            MenuEntry::Separator,
            item(Cmd::SelectAll),
            item(Cmd::InvertSelection),
            MenuEntry::Separator,
            item(Cmd::Refresh),
        ]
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
