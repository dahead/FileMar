//! The window's workspace: its tabs (with their lists, jobs views and shells) and the parts that work on them: the
//! tabs' views and subscriptions, the shells (lent out as `Shells`), tabs leaving and arriving with the tab drag's end
//! (lent out as `TabMoves`) and the split view's splitter. It owns the tab commands, Split view, Focus other half, Show
//! jobs and the Shell commands, and going somewhere in the active tab; what a tab command asks of the window (close it,
//! move tabs to other windows, name a group) goes back as a request.

use super::Root;
use super::compare;
use super::part::{CommandTarget, MenuRequest, OwnTabs, WinCx, WinRead, WindowRequest};
use super::split::SplitUi;
use super::tab_actions::CloseAnswer;
use super::tab_views::TabViews;
use super::terminal_actions::Shells;
use super::window_ops::TabMoves;
use super::workspace;
use crate::app_state::session_store::SessionStore;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::list::{FileList, ListEvent, ListPane};
use crate::tabs::OpenTab;
use crate::tabs::menu::{self, TabCmd};
use crate::tabs::{Half, Tabs};
use crate::tabs::{TabId, TabScope};
use crate::window_list::GroupCmd;
use filemar_core::navigation::HistoryStep;
use filemar_core::session::GroupId;
use filemar_fs::path::{ItemPath, LocalPath, Place};
use filemar_fs::transfer::{JobId, Move};
use filemar_ui_base::theme::metrics as m;
use gpui::{App, Context, Entity, Window};

pub(super) struct Workspace {
    pub(super) tabs: Tabs,
    /// The split view's splitter and the drop zones at the content's edges.
    pub(super) split: SplitUi,
    /// The tabs' lists and jobs views with the subscriptions to the lists.
    views: TabViews,
}

impl Workspace {
    pub(super) fn new(tabs: Tabs) -> Self {
        Workspace { tabs, split: Default::default(), views: TabViews::default() }
    }

    /// The window starts: the tabs' shells from their saved state, the shown tabs' views.
    pub(super) fn start(&mut self, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        self.shells().restore_terminals(TabScope::All, wcx);
        self.views.ensure(&mut self.tabs, wcx);
    }

    /// The tabs' shells.
    pub(super) fn shells(&mut self) -> Shells<'_> {
        Shells::new(&mut self.tabs, &mut self.views)
    }

    /// Tabs leaving and arriving, the tab drag's end.
    pub(super) fn moves(&mut self) -> TabMoves<'_> {
        TabMoves::new(&mut self.tabs, &mut self.views, &mut self.split)
    }

    /// The active list's pane, the door for calls that may reach the views.
    pub(super) fn active_pane(&self) -> Option<Entity<ListPane>> {
        self.tabs.strip().active_tab().content().pane().cloned()
    }

    /// The list commands act on: the active tab's (the focused half of a split view).
    pub(super) fn active_list(&self) -> Option<Entity<FileList>> {
        self.tabs.strip().active_tab().content().list().cloned()
    }

    /// Frees a pointer the first-person view captured when no list on screen holds it any more (another tab came to
    /// the front or the tab closed): the hidden list does not paint, so it cannot free it itself.
    pub(super) fn release_stray_pointer(&self, window: &mut Window, cx: &App) {
        if window.is_pointer_locked() && !self.tabs.shown_panes().any(|p| p.read(cx).shown(cx).holds_pointer()) {
            window.unlock_pointer();
        }
    }

    /// Bookkeeping before drawing: the tab settings, renamed saved searches, the shown tabs' views, closed tabs'
    /// subscriptions.
    pub(super) fn before_frame(&mut self, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let settings = SettingsStore::read(wcx.cx);
        self.tabs.set_confirm_close(settings.windows.confirm_close_tabs);
        self.tabs.strip_mut().set_new_tab_position(settings.windows.new_tab_position);
        self.views.before_frame(&mut self.tabs, wcx);
    }

    /// Tab `index` shows `place` from scratch (see [`TabViews::show_in_tab`]).
    pub(super) fn show_in_tab(&mut self, index: usize, place: Place) {
        self.views.show_in_tab(&mut self.tabs, index, place);
    }

    /// The tabs showing a renamed or moved folder  or one below it show it under its new path, a tab
    /// not shown yet reads it there, and Back / Forward follow it.
    pub(super) fn lists_follow(&mut self, moved: &[Move<LocalPath>], wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let case = filemar_platform::current().path_case();
        let moved_items: Vec<(ItemPath, ItemPath)> =
            moved.iter().map(|m| (ItemPath::Local(m.from.clone()), ItemPath::Local(m.to.clone()))).collect();
        for tab in self.tabs.strip_mut().tabs_mut() {
            for (from, to) in &moved_items {
                tab.history_mut().moved(from, to, case);
            }
            let moved_to = moved_items.iter().find_map(|(from, to)| tab.place().rebased(from, to, case));
            if tab.content().list().is_none()
                && !tab.terms().shell_tab()
                && let Some(new) = moved_to
            {
                tab.set_place(new);
            }
        }
        self.tabs.mark_changed();
        let panes: Vec<Entity<ListPane>> =
            self.tabs.strip().tabs().iter().filter_map(|t| t.content().pane().cloned()).collect();
        for pane in panes {
            let shown = pane.read(wcx.cx).list().read(wcx.cx).place();
            let Some(new) = shown.and_then(|p| moved_items.iter().find_map(|(from, to)| p.rebased(from, to, case)))
            else {
                continue;
            };
            pane.update(wcx.cx, |p, cx| p.show_folder(new, cx));
        }
    }

    /// Which half of the shown split view tab `id` is.
    pub(super) fn half_of(&self, id: TabId) -> Option<Half> {
        let tabs = self.tabs.strip().tabs();
        let (left, right) = self.tabs.splits().pair_of(tabs, self.tabs.strip().active())?;
        Half::of(id, (tabs[left].id(), tabs[right].id()))
    }

    /// Shows tab `index`, creating its view on first show; it takes the keyboard.
    pub(super) fn activate(&mut self, index: usize, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        filemar_ui_base::trace::begin(filemar_ui_base::trace::Stretch::TabSwitch);
        self.views.activate(&mut self.tabs, index, wcx);
    }

    /// Shows the result of comparison `id`: the tab that shows it, else a new one next to the current tab.
    pub(super) fn show_compare_result(&mut self, id: JobId, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let place = Place::Compare(id);
        let strip = self.tabs.strip();
        let index = match strip.tabs().iter().position(|t| *t.place() == place && !t.terms().shell_tab()) {
            Some(index) => index,
            None => {
                let group = strip.active_tab().group().cloned();
                self.tabs.open(OpenTab::new(place).in_group(group))
            }
        };
        self.activate(index, wcx);
    }

    /// Applies a tab command like the tab bar's own (closing the last tab closes the window).
    pub(super) fn tab_cmd(&mut self, cmd: TabCmd, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        if matches!(cmd, TabCmd::Activate(_)) {
            filemar_ui_base::trace::begin(filemar_ui_base::trace::Stretch::TabSwitch);
        }
        let mut out = Vec::new();
        menu::apply(&mut self.tabs, cmd, &mut out);
        // The command chose the active tab; activating it again would expand a group just collapsed around it.
        self.views.ensure(&mut self.tabs, wcx);
        wcx.request(WindowRequest::FocusList);
        wcx.request(WindowRequest::Notify);
        wcx.request(WindowRequest::BarActions(out));
    }

    /// Closes the tabs `ids` (of group `group`) without asking (the answer to "Close 5 tabs?").
    pub(super) fn close_now(&mut self, ids: &[TabId], group: Option<&GroupId>, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let mut out = Vec::new();
        menu::close_now(&mut self.tabs, ids, group, &mut out);
        wcx.request(WindowRequest::BarActions(out));
    }

    /// The answer to "Close 5 tabs?": closed, the tabs close; then the active tab is shown again.
    pub(super) fn close_answered(
        &mut self,
        ids: &[TabId],
        group: Option<&GroupId>,
        answer: CloseAnswer,
        wcx: &mut WinCx<'_, '_, OwnTabs>,
    ) {
        if answer == CloseAnswer::Close {
            self.close_now(ids, group, wcx);
        }
        // After the tab bar's actions of the close ran.
        wcx.later(at, |w, wcx| w.activate(w.tabs.strip().active(), wcx));
    }

    /// Shows the tab with this id (when it is still open).
    pub(super) fn activate_id(&mut self, id: TabId, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        if let Some(index) = self.tabs.strip().position_of(id) {
            self.activate(index, wcx);
        }
    }

    /// The pane of the tab with this id's list.
    pub(super) fn pane_of(&self, tab_id: TabId) -> Option<Entity<ListPane>> {
        self.tabs.strip().tabs().iter().find(|t| t.id() == tab_id)?.content().pane().cloned()
    }

    /// The list of the tab with this id (none for a tab without one, or a tab that is gone).
    pub(super) fn list_of(&self, tab_id: TabId) -> Option<Entity<FileList>> {
        self.tabs.strip().tabs().iter().find(|t| t.id() == tab_id)?.content().list().cloned()
    }

    /// The tab's own bookkeeping for an event of its list: its history, path and look; a compared half's partner
    /// follows a navigation (the other events are the window's).
    pub(super) fn list_event(&mut self, tab_id: TabId, event: &ListEvent, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let half = self.half_of(tab_id);
        let Some(tab) = self.tabs.strip_mut().tabs_mut().find(|t| t.id() == tab_id) else { return };
        let Some(list) = tab.content().list().cloned() else { return };
        match event {
            ListEvent::Navigated { from, to } => {
                let case = filemar_platform::current().path_case();
                tab.history_mut().navigated(Some(from), to, case);
                tab.set_place(to.place().clone());
                // A search started in the folder stays there: only going to a place is a visit the other half follows.
                if let HistoryStep::Place(to) = to {
                    SessionStore::visited(to.clone(), wcx.cx);
                    if let Some(half) = half {
                        let (from, to) = (from.place().clone(), to.clone());
                        wcx.later(compare::at, move |c, wcx| c.follow(half, &from, &to, wcx.read, wcx.cx));
                    }
                }
            }
            ListEvent::SearchLeft(search) => {
                let case = filemar_platform::current().path_case();
                tab.history_mut().left_search(search, case);
            }
            ListEvent::Shown(place) => {
                tab.set_place(place.clone());
                tab.set_look(Some(list.read(wcx.cx).own_look()));
            }
            ListEvent::LookChanged => tab.set_look(Some(list.read(wcx.cx).own_look())),
            _ => return,
        }
        self.tabs.mark_changed();
    }

    /// Ctrl+Shift+D: splits the active tab (the new half opens in the same folder and gets the focus) or ends its
    /// split view (both tabs stay, side by side).
    pub(super) fn toggle_split(&mut self, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let active = self.tabs.strip().active();
        if self.tabs.splits().partner(self.tabs.strip().tabs(), active).is_some() {
            self.tabs.separate(active);
        } else {
            let place = self.tabs.strip().active_tab().place().clone();
            self.tabs.split(active, place);
        }
        self.activate(self.tabs.strip().active(), wcx);
        crate::window_list::schedule_save(wcx.cx);
    }

    /// Focuses half `index` of the shown split view (a press in it, Tab, F6).
    pub(super) fn focus_half(&mut self, index: usize, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        if index != self.tabs.strip().active() {
            self.activate(index, wcx);
        }
    }

    /// List all tabs: every tab as a menu entry below the caption buttons' left end.
    pub(super) fn tab_list(&mut self, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let send = tab_sender(wcx.cx);
        let entries = crate::tabs::list_menu::entries(&self.tabs, &send, wcx.cx);
        let x = f32::from(wcx.window.viewport_size().width) - m::CAPTION_BUTTON_WIDTH * 3.0 - 320.0;
        let at = gpui::point(gpui::px(x.max(0.0)), gpui::px(m::TITLE_BAR_HEIGHT));
        wcx.request(WindowRequest::Menu(MenuRequest::Entries(
            entries,
            at,
            Some(crate::widgets::menu::MenuSize { width: gpui::px(320.0), max_height: Some(gpui::px(520.0)) }),
        )));
    }

    /// The tab command `cmd` stands for (`None`: not a tab command, or Rename group outside a group).
    fn tab_command(&self, cmd: Cmd) -> Option<TabCmd> {
        let (tabs, active) = (self.tabs.strip().tabs(), self.tabs.strip().active());
        let n = tabs.len();
        let id = |i: usize| tabs[i].id();
        let active_id = id(active);
        Some(match cmd {
            Cmd::NewTab => TabCmd::NewTab,
            Cmd::CloseTab => TabCmd::Close(active_id),
            Cmd::ReopenClosedTab => TabCmd::ReopenClosed,
            Cmd::DuplicateTab => TabCmd::Duplicate(active_id),
            Cmd::PinTab => TabCmd::Pin(active_id, self.tabs.strip().active_tab().pin().toggled()),
            Cmd::NextTab => TabCmd::Activate(id((active + 1) % n)),
            Cmd::PreviousTab => TabCmd::Activate(id((active + n - 1) % n)),
            Cmd::SwitchTab(slot) => TabCmd::Activate(id(slot.tab(n)?)),
            Cmd::MoveTabToNewWindow => TabCmd::MoveToNewWindow(active_id),
            Cmd::CloseOtherTabs => TabCmd::CloseOthers(active_id),
            Cmd::CloseTabsToRight => TabCmd::CloseRight(active_id),
            Cmd::AddTabToNewGroup => TabCmd::AddToNewGroup(active_id),
            Cmd::RemoveTabFromGroup => TabCmd::RemoveFromGroup(active_id),
            Cmd::RenameTabGroup => {
                TabCmd::Group(GroupCmd::StartRename(self.tabs.strip().active_tab().group().cloned()?))
            }
            _ => return None,
        })
    }
}

impl CommandTarget<OwnTabs> for Workspace {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        match cmd {
            Cmd::SplitView => self.toggle_split(wcx),
            Cmd::ShowJobs => self.show_jobs(wcx),
            Cmd::ListAllTabs => self.tab_list(wcx),
            Cmd::TabSessions => self.open_tab_sessions(wcx),
            Cmd::OpenInNewTabGroup => {
                let places = super::items::target_folders(wcx.read.pane_row(), self.active_pane(), wcx.cx);
                self.tab_cmd(TabCmd::OpenInGroup(places, crate::tabs::GroupTarget::New), wcx);
            }
            Cmd::FocusOtherHalf => {
                if let Some(other) = self.tabs.other_half() {
                    self.focus_half(other, wcx);
                }
            }
            Cmd::ToggleShell
            | Cmd::NewShell
            | Cmd::NewShellTab
            | Cmd::ShellsBelow
            | Cmd::RestartShell
            | Cmd::CloseShell
            | Cmd::MoveShellToTab
            | Cmd::MoveShellToFolderTab
            | Cmd::ClearScrollback
            | Cmd::RestartAsAdmin
            | Cmd::ShellAsOtherUser => self.shells().run_command(cmd, wcx),
            _ => {
                if let Some(tab_cmd) = self.tab_command(cmd) {
                    self.tab_cmd(tab_cmd, wcx);
                }
            }
        }
    }

    fn enabled(&self, cmd: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        let tabs = self.tabs.strip();
        let n = tabs.tabs().len();
        Some(match cmd {
            Cmd::ReopenClosedTab => self.tabs.can_reopen(),
            Cmd::FocusOtherHalf => self.tabs.other_half().is_some(),
            Cmd::RemoveTabFromGroup | Cmd::RenameTabGroup => tabs.active_tab().group().is_some(),
            Cmd::MoveTabToNewWindow | Cmd::CloseOtherTabs => n > 1,
            Cmd::CloseTabsToRight => tabs.active() + 1 < n,
            Cmd::NextTab | Cmd::PreviousTab => n > 1,
            Cmd::SwitchTab(slot) => slot.tab(n).is_some(),
            _ => return Shells::command_enabled(&self.tabs, cmd),
        })
    }

    fn checked(&self, cmd: Cmd, _: WinRead<'_>, cx: &App) -> Option<bool> {
        let tabs = self.tabs.strip();
        match cmd {
            Cmd::SplitView => Some(self.tabs.other_half().is_some()),
            Cmd::PinTab => Some(tabs.active_tab().pinned()),
            Cmd::SwitchTab(slot) => Some(slot.marks(tabs.active(), tabs.tabs().len())),
            _ => Shells::command_checked(&self.tabs, cmd, cx),
        }
    }
}

/// The tabs as saved (session, tab sessions): with their live shells and their lists' current view and sort order.
pub(super) fn live_bundle(tabs: &Tabs, cx: &App) -> crate::window_list::TabBundle {
    crate::tabs::session::bundle(tabs, Some(cx))
}

/// What the tab bar's menus call to run a tab command: it goes to the workspace like the bar's own.
pub(super) fn tab_sender(cx: &mut Context<Root>) -> menu::Send {
    let weak = cx.weak_entity();
    std::rc::Rc::new(move |cmd, window, cx| {
        let _ = weak.update(cx, |root, cx| root.with_part(workspace::at, window, cx, |w, wcx| w.tab_cmd(cmd, wcx)));
    })
}

/// The workspace and what it may read of the rest of the window (its own tabs are not lent out again).
pub(super) fn at(root: &mut Root) -> (&mut Workspace, WinRead<'_, OwnTabs>) {
    let facts = root.facts();
    (&mut root.workspace, WinRead::new(&OwnTabs, &root.id, root.panes.pane().pane_target(), facts))
}
