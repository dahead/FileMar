//! The window part for the navigation pane: its rows ([`Sidebar`]), keyboard focus and highlight, scrolling, the row
//! renamed in place, the row an item command acts on while it runs from the pane, and the pane's width. It owns
//! Navigation pane (shown or hidden) and the pane's zoom. It draws the pane (as the window's cached view), builds its
//! menus (with Move up / Move down), takes its own keys, renames and deletes rows and starts the volume operations. A
//! menu entry, click or key that runs a command on a row asks the window with `WindowRequest::RunOnRow`, which routes
//! the command to its owner; the pane's actions are `NavPane::act`.

use super::Root;
use super::nav_pane;
use super::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::sidebar::{Row, Sidebar};
use crate::widgets::cursor::{Move, page_rows};
use filemar_core::session::WindowSession;
use filemar_core::zoom::ZoomStep;
use filemar_ui_base::theme::metrics as m;
use gpui::{App, Context, FocusHandle, Window};

pub(super) struct NavPane {
    pub(super) sidebar: Sidebar,
    sidebar_focus: FocusHandle,
    /// Scrolling of the pane's rows; the keyboard highlight is scrolled into view with it.
    sidebar_scroll: gpui::ScrollHandle,
    /// The keyboard highlight moved: the next draw scrolls it into view.
    sidebar_reveal: bool,
    /// A row of the pane being renamed in place (F2).
    pub(super) side_rename: Option<super::side_rename::SideRename>,
    /// The pane's row the running item command acts on instead of the list's selection (`WindowRequest::RunOnRow`).
    pane_target: Option<Row>,
    sidebar_width: f32,
    /// [`crate::network::NetSnapshot::drives_changed`] as last seen: a new value reads "This PC" again.
    drives_seen: u64,
}

impl NavPane {
    pub(super) fn new(session: &WindowSession, cx: &mut Context<Root>) -> Self {
        NavPane {
            sidebar: Sidebar::default(),
            sidebar_focus: cx.focus_handle(),
            sidebar_scroll: gpui::ScrollHandle::new(),
            sidebar_reveal: false,
            side_rename: None,
            pane_target: None,
            sidebar_width: if session.sidebar_width > 0.0 { session.sidebar_width } else { m::SIDEBAR_WIDTH },
            drives_seen: 0,
        }
    }

    /// One zoom step of the pane (Ctrl+mouse wheel over it, Ctrl+Plus / Ctrl+Minus while it has the keyboard); saved
    /// in the settings.
    pub(super) fn zoom(larger: bool, cx: &mut Context<Root>) {
        SettingsStore::change_if(cx, |s| {
            match filemar_core::zoom::pane_step(
                s.layout.sidebar_zoom.get(),
                if larger { ZoomStep::In } else { ZoomStep::Out },
            ) {
                Some(zoom) => {
                    s.layout.sidebar_zoom = zoom.into();
                    true
                }
                None => false,
            }
        });
        cx.notify();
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
    pub(super) fn focus_sidebar(&mut self, tab_only: bool, window: &mut Window, cx: &mut Context<Root>) {
        if !SettingsStore::read(cx).layout.show_sidebar || tab_only {
            return;
        }
        self.sidebar.set_focus(Some(0));
        self.sidebar_reveal = true;
        window.focus(&self.sidebar_focus, cx);
        cx.notify();
    }

    /// Whether `row` can expand into its subfolders: folders on this computer (not virtual, on a server or inside an
    /// archive, which the platform cannot list) not known to have none.
    pub(super) fn expandable(&self, row: &Row) -> bool {
        !row.file
            && !row.state.dim
            && !row.state.unreachable
            && row.action.is_none()
            && crate::archive::kind_of(&row.path).items_local()
            && !self.sidebar.tree().is_leaf(&row.path)
    }

    /// Reads the subfolders of newly expanded folders on a worker; the rows follow when they are there.
    pub(super) fn read_tree_folders(&mut self, window: &Window, cx: &mut Context<Root>) {
        let settings = SettingsStore::read(cx);
        let (reader, hidden) = (filemar_platform::current().dir_reader(), settings.list.show_hidden);
        let (wanted, batch) = self.sidebar.tree_mut().take_wanted(hidden);
        // The expanded folders are watched, so their rows follow what happens in them.
        if let Some(folders) = self.sidebar.folders_to_watch() {
            crate::watch::FolderWatch::watch_for_window(cx.weak_entity().into(), folders, cx);
        }
        if wanted.is_empty() {
            return;
        }
        let work =
            move || -> Vec<_> { wanted.into_iter().map(|w| (w.read(reader.as_ref(), hidden), w.folder)).collect() };
        filemar_ui_base::worker::run_in(window, cx, "folder-tree", work, move |root, read, window, cx| {
            let Some(read) = read else { return };
            root.with_part(at, window, cx, |p, _| {
                for (names, folder) in read {
                    p.sidebar.tree_mut().apply_read(folder, names, batch);
                }
            });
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

    /// The network snapshot's `drives_changed` is `seen`: true when drives came or went since the last call.
    pub(super) fn drives_changed(&mut self, seen: u64) -> bool {
        std::mem::replace(&mut self.drives_seen, seen) != seen
    }
}

impl CommandTarget for NavPane {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        if let Cmd::Zoom(larger) = cmd {
            Self::zoom(larger, wcx.cx);
            wcx.request(WindowRequest::Notify);
        }
    }

    fn enabled(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }

    fn checked(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }
}

impl Root {
    /// A folder changed (the watcher, for every window): the pane's tree follows.
    pub(crate) fn folder_contents_changed(
        &mut self,
        folder: &std::path::Path,
        entries: Option<&[std::ffi::OsString]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_part(nav_pane::at, window, cx, |p, wcx| p.folder_contents_changed(folder, entries, wcx));
    }
}

pub(super) use super::side_panes::pane_at as at;
