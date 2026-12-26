//! The UI of one window: title bar with the tabs, navigation bar, the
//! active tab's file list and the status bar. Shortcuts go through the command registry ([`keyboard`]); what a
//! command does is in [`commands`]. State shared by all windows lives in the globals of [`crate::app_state`].

mod actions;
mod active_list;
mod address;
mod address_go;
mod archive;
mod backdrop;
mod bar_mode;
mod bars;
mod chips;
mod chrome;
mod clipboard;
pub(crate) mod columns;
mod command_state;
mod commands;
mod compare;
mod compare_bar;
pub(crate) mod compare_files;
mod compare_result_bar;
mod context_menu;
mod delete;
mod dialog;
pub(crate) mod dnd;
mod external;
mod file_ops;
mod filter_field;
mod find_box;
mod focus;
mod found;
mod frame;
mod going;
pub(crate) mod group_host;
mod half_header;
mod item_actions;
mod items;
mod keyboard;
mod layout;
mod list_glue;
mod menu_bar;
mod menu_extras;
mod menu_request;
mod menu_row;
mod menu_target;
mod menu_veil;
mod menus;
mod nav_bar;
mod nav_pane;
mod navigation;
mod navigator;
pub(crate) mod office_disk;
mod op_cards;
mod ops_commands;
mod ops_view;
mod overlay;
mod palette;
mod part;
pub(crate) mod parts;
mod preview;
mod remote_clip;
mod remote_connect;
mod remote_edit;
mod saved_searches;
mod scan;
mod search_ui;
mod shelf;
mod side_column;
mod side_drag;
mod side_empty;
mod side_marks;
mod side_panes;
mod side_rename;
mod side_row_menu;
mod sidebar;
mod sidebar_menu;
mod sort_menu;
mod split;
mod split_drop;
mod status_bar;
mod store_notice;
mod sync;
pub(crate) mod system_menu;
mod tab_actions;
mod tab_bar;
mod tab_drag;
mod tab_drag_out;
mod tab_sessions;
mod tab_views;
mod tagging;
mod terminal;
mod terminal_actions;
mod title_bar;
mod tool_cycle;
mod toolbar;
mod toolbar_fit;
mod toolbar_groups;
mod toolbar_keys;
mod transfer_to;
mod trash;
mod undo;
mod update_host;
pub(crate) mod view_host;
pub(crate) mod views;
mod volumes;
mod window_link;
mod window_ops;
mod workspace;

pub(crate) use remote_edit::ask_upload;

use crate::app_state::session_store::SessionStore;
use crate::app_state::settings_store::SettingsStore;
use filemar_core::machine::FontFamily;
use filemar_core::session::WindowId;
use gpui::{BorrowAppContext as _, Context, FocusHandle, Focusable as _, Window};

pub(crate) struct Root {
    /// The window's session id (other windows and processes name it by that).
    id: WindowId,
    /// The window's subscriptions to the window and its place in the process.
    link: window_link::WindowLink,
    /// The tabs with their lists and shells, the splitter, the lists' subscriptions.
    workspace: workspace::Workspace,
    /// The frame, the menus, the status bar, the palette and the bars' cached views.
    bars: bars::Bars,
    focus: FocusHandle,
    /// File operations of this window: cards, dialogs, undo stack, status message.
    transfers: file_ops::Transfers,
    /// The navigation pane, the preview pane, the shelf and the right column.
    panes: side_panes::SidePanes,
    /// The open modal dialog.
    dialogs: dialog::DialogHost,
    /// Handing items to other programs, comparing, searching and filtering.
    actions: actions::Actions,
    /// The navigation bar.
    navigator: navigator::Navigator,
}

impl Root {
    /// Window `open`.
    pub(crate) fn new(
        open: crate::window_list::OpenWindow,
        font: Option<FontFamily>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let session = open.frame();
        let frame = frame::Frame::new(session, font, cx);
        let panes = side_panes::SidePanes::new(session, window, cx);
        let id = session.id.unwrap_or_else(WindowId::new);
        let mut root = Root {
            id,
            link: window_link::WindowLink::new(),
            workspace: workspace::Workspace::new(crate::tabs::session::tabs_from_bundle(open.into_tabs())),
            focus: cx.focus_handle(),
            bars: bars::Bars::new(frame, cx),
            transfers: file_ops::Transfers::new(cx),
            panes,
            dialogs: Default::default(),
            navigator: Default::default(),
            actions: actions::Actions::new(window, cx),
        };
        root.with_part(file_ops::at, window, cx, file_ops::Transfers::connect);
        root.with_part(workspace::at, window, cx, workspace::Workspace::start);
        root.init_chrome(window, cx);
        root.focus_list(window, cx);
        // Settings changes (theme, language, keymap) and session changes (shelf, tab sessions, sync runs) re-render
        // every window.
        cx.observe_global::<SettingsStore>(|_, cx| cx.notify()).detach();
        cx.observe_global::<SessionStore>(|_, cx| cx.notify()).detach();
        let (own, weak) = (window.window_handle().window_id(), cx.weak_entity());
        root.link.set_closed(Some(cx.on_window_closed(move |cx, id| {
            if id == own
                && let Some(root) = weak.upgrade()
            {
                root.update(cx, |root, cx| root.window_closed(cx));
            }
        })));
        root
    }

    /// The window is gone. Menu entries, the palette and dialogs hold this root in their closures while it holds
    /// them: dropped here, or a window closed with a menu open would never be freed (nor its shells end).
    /// Its operations' cards and undo entries go too (`Operations::window_closed`).
    fn window_closed(&mut self, cx: &mut Context<Self>) {
        self.bars.close_all();
        self.dialogs.clear();
        self.link.set_closed(None);
        let id = self.id;
        cx.update_global::<crate::ops::Operations, _>(|ops, _| ops.window_closed(&id));
        cx.update_global::<crate::icons::Icons, _>(|icons, cx| icons.window_closed(cx.entity_id()));
    }

    pub(crate) fn focus_list(&self, window: &mut Window, cx: &mut Context<Self>) {
        // An open dialog keeps the focus: tab commands from the settings (a group's name, typed key by key) must not
        // take it away from the dialog's field.
        if self.dialogs.is_open() {
            return;
        }
        let tab = self.workspace.tabs.strip().active_tab();
        let focus = match tab.kind() {
            crate::tabs::TabKind::Folder => tab.content().list().map(|l| l.read(cx).focus_handle().clone()),
            crate::tabs::TabKind::Jobs => tab.content().jobs().map(|j| j.focus_handle(cx)),
            // A shell tab has no list: its shell takes the keyboard (after the menu bar, say).
            crate::tabs::TabKind::Shells => tab.terms().active_session().map(|s| s.read(cx).focus_handle().clone()),
        };
        if let Some(focus) = focus {
            window.focus(&focus, cx);
        }
    }
}
