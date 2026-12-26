//! The workspace's shells (they are tab content): the Shell commands and what the terminal area asks for – opening,
//! closing, moving and restarting shells, the arrangement, the area's context menus – and following the shells'
//! exits. A part of the workspace, lent out by `Workspace::shells` over the tabs and their views.

use super::part::{MenuRequest, OwnTabs, WinCx, WindowRequest};
use super::tab_views::TabViews;
use super::workspace;
use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::tabs::OpenTab;
use crate::tabs::Tabs;
use crate::tabs::{TabId, TabKind, TabScope};
use crate::terminal::area::{AreaAction, MenuKind};
use crate::terminal::tab::{ShellIx, TabTerminals};
use crate::terminal::{TermEvent, TermSession, TermSessionId, input};
use crate::widgets::context_press::ContextPress;
use filemar_core::keys::{Key, KeyboardShortcut, Modifiers};
use filemar_core::launch::ShellId;
use filemar_core::session::GroupId;
use filemar_core::settings::TerminalPlacement;
use filemar_fs::path::{LocalPath, Place};
use filemar_i18n::{Choice, t};
use filemar_platform::{LaunchRequest, RunAs};
use filemar_ui_base::keys::{AsKeystroke as _, keyboard};
use gpui::{App, Context, Entity, KeyDownEvent, Window};
use gpui_popup_menu::{MenuEntry, MenuItem};

/// The terminal's own copy and paste keys (fixed, not commands), shown in its context menu in the UI language.
fn copy_key() -> KeyboardShortcut {
    let command = keyboard().command();
    // Where Ctrl+C interrupts, only the one with Shift always copies.
    let modifiers = if keyboard().copy_interrupts() { command.plus(Modifiers::SHIFT) } else { command };
    KeyboardShortcut::new(modifiers, Key::C)
}

fn paste_key() -> KeyboardShortcut {
    KeyboardShortcut::new(keyboard().command(), Key::V)
}

/// A shells operation a menu entry runs on shell `usize` of the active tab.
/// What an entry of the terminal area's context menus does.
#[derive(Clone)]
enum ShellMenuOp {
    Copy(ShellIx),
    Paste(ShellIx),
    Restart(ShellIx),
    ClearScrollback(ShellIx),
    /// The shell becomes a shell tab of its own.
    ToTab(ShellIx),
    /// The shell goes beside the list of a tab showing its folder.
    ToFolderTab(ShellIx),
    Close(ShellIx),
    /// The shells stand below or right of the list.
    Place(TerminalPlacement),
    /// A new shell of this kind.
    New(ShellId),
}

/// Where a new shell opens: in the active tab's terminals, or in a shell tab of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ShellTarget {
    Pane,
    Tab,
}

/// The workspace's shells over its tabs (the tabs' views make a tab's list when a shell leaves it).
pub(super) struct Shells<'a> {
    tabs: &'a mut Tabs,
    views: &'a mut TabViews,
}

/// Gives `session` the keyboard.
fn focus_session(session: Option<&Entity<TermSession>>, wcx: &mut WinCx<'_, '_, OwnTabs>) {
    if let Some(s) = session {
        let focus = s.read(wcx.cx).focus_handle().clone();
        wcx.window.focus(&focus, wcx.cx);
    }
}

/// Gives the active tab's shell the keyboard once the closing menu has handed it back to the list.
fn refocus_terminal_later(wcx: &mut WinCx<'_, '_, OwnTabs>) {
    let root = wcx.cx.entity();
    wcx.window.defer(wcx.cx, move |window, cx| {
        root.update(cx, |root, cx| {
            root.with_part(workspace::at, window, cx, |w, wcx| {
                let terms = w.tabs.strip().active_tab().terms();
                let session = terms.active_session().filter(|_| terms.visible()).cloned();
                focus_session(session.as_ref(), wcx);
            })
        })
    });
}

/// Redraws the window when a shell's title changes or it exits; exited shells leave their tabs.
fn watch_session(session: &Entity<TermSession>, wcx: &mut WinCx<'_, '_, OwnTabs>) {
    // Detached: a shell moved to another window is watched there too; the handler is idempotent.
    wcx.cx
        .subscribe_in(session, wcx.window, |root, _, _: &TermEvent, window, cx| {
            root.with_part(workspace::at, window, cx, |w, wcx| w.shells().terminals_changed(wcx))
        })
        .detach();
}

impl<'a> Shells<'a> {
    pub(super) fn new(tabs: &'a mut Tabs, views: &'a mut TabViews) -> Self {
        Self { tabs, views }
    }

    /// The active tab's shell, if it has the keyboard.
    pub(super) fn focused_terminal(tabs: &Tabs, window: &Window, cx: &App) -> Option<Entity<TermSession>> {
        let terms = tabs.strip().active_tab().terms();
        let session = terms.active_session().filter(|_| terms.visible())?;
        session.read(cx).focus_handle().is_focused(window).then(|| session.clone())
    }

    /// A key that a focused shell keeps (the window's shortcut must not run): everything but the reserved shortcuts.
    /// Printable keys reach the window before their text reaches the shell, so the window has to step aside.
    pub(super) fn terminal_keeps_key(tabs: &Tabs, e: &KeyDownEvent, window: &Window, cx: &App) -> bool {
        !input::reserved(&e.keystroke, cx) && Self::focused_terminal(tabs, window, cx).is_some()
    }

    /// Folder for a new shell: the tab's folder (for a folder inside an archive the one the archive lies in; home
    /// for virtual folders and servers; `None` without a home folder).
    fn shell_folder(&self) -> Option<LocalPath> {
        let place = self.tabs.strip().active_tab().place();
        place.shell_folder().or_else(crate::terminal::home_folder)
    }

    /// The shell of a shell tab changes folder (navigation bar, sidebar); false for folder tabs.
    pub(super) fn shell_tab_go(&mut self, path: LocalPath, cx: &mut App) -> bool {
        let tab = self.tabs.strip_mut().active_tab_mut();
        if tab.kind() != TabKind::Shells {
            return false;
        }
        if let Some(s) = tab.terms().active_session().cloned() {
            s.update(cx, |s, _| s.shell_mut().follow(&path));
        }
        tab.set_place(Place::Folder(path));
        self.tabs.mark_changed();
        true
    }

    /// Terminals of the tabs in `scope`, from each tab's own saved state: restored from the session,
    /// or arrived from another window, which parked their running shells. Never by position: tabs that are not
    /// restored (compare views, empty paths) would shift the shells onto other tabs.
    pub(super) fn restore_terminals(&mut self, scope: TabScope<'_>, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        for i in 0..self.tabs.strip().tabs().len() {
            let tab = &self.tabs.strip().tabs()[i];
            if tab.saved_pane().terminals.is_empty() || !scope.has(tab.id()) {
                continue;
            }
            let tab = self.tabs.strip_mut().tab_mut(i);
            let parked = tab.take_parked();
            let terms = TabTerminals::restore(tab.saved_pane(), tab.saved_shells_only(), &parked, wcx.cx);
            for s in terms.sessions() {
                watch_session(s, wcx);
            }
            *self.tabs.strip_mut().tab_mut(i).terms_mut() = terms;
        }
    }

    /// Shows tab `index` (see [`TabViews::activate`]).
    fn activate(&mut self, index: usize, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        self.views.activate(self.tabs, index, wcx);
    }

    fn terminals_changed(&mut self, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let mut changed = false;
        for tab in self.tabs.strip_mut().tabs_mut() {
            changed |= tab.terms_mut().remove_exited(wcx.cx);
        }
        if changed {
            self.close_empty_shell_tabs();
            self.tabs.mark_changed();
            // An exited shell had the keyboard: the active tab's shell (shell tab) or its list takes it.
            if Self::focused_terminal(self.tabs, wcx.window, wcx.cx).is_none() {
                let tab = self.tabs.strip().active_tab();
                match (tab.kind(), tab.terms().active_session().cloned()) {
                    (TabKind::Shells, Some(s)) => focus_session(Some(&s), wcx),
                    _ => self.activate(self.tabs.strip().active(), wcx),
                }
            }
        }
        wcx.request(WindowRequest::Notify);
    }

    /// A new shell tab right of the active tab (in its group; behind its split view and the pinned tabs), showing
    /// `session`.
    fn insert_shell_tab(&mut self, session: Entity<TermSession>, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let group = self.tabs.strip().active_tab().group().cloned();
        self.insert_shell_tab_at(session, self.tabs.strip().active() + 1, group, wcx);
    }

    /// Opens a shell tab for `session` at index `at` in `group` and shows it.
    fn insert_shell_tab_at(
        &mut self,
        session: Entity<TermSession>,
        at: usize,
        group: Option<GroupId>,
        wcx: &mut WinCx<'_, '_, OwnTabs>,
    ) {
        let dir = session.read(wcx.cx).shell().folder().map_or(Place::ThisPc, Place::Folder);
        let at = self.tabs.open(OpenTab::new(dir).at(at).in_group(group).behind());
        let terms = self.tabs.strip_mut().tab_mut(at).terms_mut();
        terms.set_shell_tab(true);
        terms.add(session.clone());
        self.activate(at, wcx);
        focus_session(Some(&session), wcx);
    }

    /// Opens a shell (`shell`: id, `None`: the default one) in the active tab's terminals, or in a new shell tab.
    pub(super) fn open_shell(
        &mut self,
        shell: Option<&ShellId>,
        target: ShellTarget,
        wcx: &mut WinCx<'_, '_, OwnTabs>,
    ) {
        let dir = self.shell_folder();
        let settings = SettingsStore::read(wcx.cx);
        let (default, placement) = (settings.terminal.default_shell.clone(), settings.terminal.placement);
        let session = TermSession::create(shell.cloned().or(default), dir, wcx.cx);
        watch_session(&session, wcx);
        match target {
            ShellTarget::Tab => self.insert_shell_tab(session, wcx),
            ShellTarget::Pane => {
                let terms = self.tabs.strip_mut().active_tab_mut().terms_mut();
                if terms.sessions().is_empty() {
                    terms.set_placement(placement);
                }
                terms.add(session.clone());
                focus_session(Some(&session), wcx);
            }
        }
        self.tabs.mark_changed();
    }

    /// Ctrl+`: opens the default shell, shows hidden shells, focuses them, or hides them when they have the focus.
    fn toggle_shell(&mut self, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let focused = Self::focused_terminal(self.tabs, wcx.window, wcx.cx).is_some();
        let tab = self.tabs.strip_mut().active_tab_mut();
        let kind = tab.kind();
        let terms = tab.terms_mut();
        if terms.sessions().is_empty() {
            self.open_shell(None, ShellTarget::Pane, wcx);
            return;
        }
        // Shells beside a list hide; a shell tab's shells are the tab.
        if focused && kind != TabKind::Shells {
            terms.set_hidden(true);
            wcx.request(WindowRequest::FocusList);
        } else {
            terms.set_hidden(false);
            let session = terms.active_session().cloned();
            focus_session(session.as_ref(), wcx);
        }
        self.tabs.mark_changed();
    }

    /// The command bar's shell button: hides visible shells of a folder tab, otherwise like Ctrl+`.
    pub(super) fn shell_button(&mut self, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let tab = self.tabs.strip_mut().active_tab_mut();
        let kind = tab.kind();
        let terms = tab.terms_mut();
        if terms.visible() && kind != TabKind::Shells {
            terms.set_hidden(true);
            wcx.request(WindowRequest::FocusList);
            self.tabs.mark_changed();
        } else {
            self.toggle_shell(wcx);
        }
        wcx.request(WindowRequest::Notify);
    }

    pub(super) fn run_command(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let index = self.tabs.strip().active_tab().terms().active();
        match cmd {
            Cmd::ToggleShell => self.toggle_shell(wcx),
            Cmd::NewShell => self.open_shell(None, ShellTarget::Pane, wcx),
            Cmd::NewShellTab => self.open_shell(None, ShellTarget::Tab, wcx),
            Cmd::ShellsBelow => self.area_action(AreaAction::TogglePlacement, wcx),
            Cmd::RestartShell => self.restart_shell(index, wcx),
            Cmd::CloseShell => self.area_action(AreaAction::Close(index), wcx),
            Cmd::MoveShellToTab => self.shell_to_tab(index, wcx),
            Cmd::MoveShellToFolderTab => self.shell_to_folder_tab(index, wcx),
            Cmd::ClearScrollback => self.clear_scrollback(index, wcx),
            Cmd::ShellAsOtherUser => shell_as_other_user(wcx.cx),
            Cmd::RestartAsAdmin => crate::window_list::process(wcx.cx).restart_elevated(wcx.cx),
            _ => {}
        }
        wcx.request(WindowRequest::Notify);
    }

    /// Whether a Shell command can run now (`None` for other commands).
    pub(super) fn command_enabled(tabs: &Tabs, cmd: Cmd) -> Option<bool> {
        let tab = tabs.strip().active_tab();
        let terms = tab.terms();
        let has = terms.active_session().is_some();
        let shell_tab = tab.kind() == TabKind::Shells;
        Some(match cmd {
            Cmd::RestartShell | Cmd::CloseShell | Cmd::ClearScrollback => has,
            Cmd::MoveShellToTab => has && (!shell_tab || terms.sessions().len() > 1),
            Cmd::MoveShellToFolderTab => has && shell_tab,
            Cmd::ShellsBelow => !shell_tab,
            _ => return None,
        })
    }

    /// Check marks of the Shell commands (`None` for other commands).
    pub(super) fn command_checked(tabs: &Tabs, cmd: Cmd, cx: &App) -> Option<bool> {
        let terms = tabs.strip().active_tab().terms();
        let s = SettingsStore::read(cx);
        match cmd {
            Cmd::ToggleShell => Some(terms.visible()),
            Cmd::ShellsBelow => {
                let placement = if terms.sessions().is_empty() { s.terminal.placement } else { terms.placement() };
                Some(placement == TerminalPlacement::Below)
            }
            _ => None,
        }
    }

    pub(super) fn area_action(&mut self, action: AreaAction, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let terms = self.tabs.strip_mut().active_tab_mut().terms_mut();
        match action {
            AreaAction::Activate(i) => {
                terms.activate(i);
                let session = terms.active_session().cloned();
                focus_session(session.as_ref(), wcx);
            }
            AreaAction::Close(i) => {
                terms.remove(i);
                let session = terms.active_session().cloned();
                if session.is_some() {
                    focus_session(session.as_ref(), wcx);
                } else {
                    wcx.request(WindowRequest::FocusList);
                }
                self.close_empty_shell_tabs();
                if self.tabs.strip().active() < self.tabs.strip().tabs().len() {
                    self.activate(self.tabs.strip().active(), wcx);
                }
            }
            AreaAction::Move { shell, to } => {
                if let Some(from) = terms.position_of(shell, wcx.cx) {
                    terms.move_shell(from, to);
                }
                // The shell keeps the keyboard (the press on the strip went to the window).
                let session = terms.active_session().cloned();
                focus_session(session.as_ref(), wcx);
            }
            AreaAction::New(shell) => self.open_shell(shell.as_ref(), ShellTarget::Pane, wcx),
            AreaAction::Hide => {
                terms.set_hidden(true);
                wcx.request(WindowRequest::FocusList);
            }
            AreaAction::TogglePlacement | AreaAction::Place(_) => {
                let placement = SettingsStore::change(wcx.cx, |s| {
                    let now = if terms.sessions().is_empty() { s.terminal.placement } else { terms.placement() };
                    s.terminal.placement = match action {
                        AreaAction::Place(placement) => placement,
                        _ => now.other(),
                    };
                    s.terminal.placement
                });
                let terms = self.tabs.strip_mut().active_tab_mut().terms_mut();
                terms.set_placement(placement);
                // The shell keeps the keyboard (the click on the strip went to the window).
                let session = terms.active_session().cloned();
                focus_session(session.as_ref(), wcx);
            }
            AreaAction::Menu(kind, press) => self.area_menu(kind, press, wcx),
            AreaAction::Blur => wcx.request(WindowRequest::FocusListUnlessPopup),
        }
        self.tabs.mark_changed();
        wcx.request(WindowRequest::Notify);
    }

    /// Carries out an entry of the terminal area's context menus.
    fn menu_op(&mut self, op: ShellMenuOp, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        match op {
            ShellMenuOp::Copy(ix) => self.with_session(ix, wcx.cx, |s, cx| s.copy(cx)),
            ShellMenuOp::Paste(ix) => self.with_session(ix, wcx.cx, |s, cx| s.paste(cx)),
            ShellMenuOp::Restart(ix) => self.restart_shell(ix, wcx),
            ShellMenuOp::ClearScrollback(ix) => self.clear_scrollback(ix, wcx),
            ShellMenuOp::ToTab(ix) => self.shell_to_tab(ix, wcx),
            ShellMenuOp::ToFolderTab(ix) => self.shell_to_folder_tab(ix, wcx),
            ShellMenuOp::Close(ix) => self.area_action(AreaAction::Close(ix), wcx),
            ShellMenuOp::Place(placement) => self.area_action(AreaAction::Place(placement), wcx),
            ShellMenuOp::New(shell) => self.area_action(AreaAction::New(Some(shell)), wcx),
        }
    }

    /// Runs `f` on session `index` of the active tab.
    fn with_session(&self, index: ShellIx, cx: &mut App, f: fn(&mut TermSession, &mut Context<TermSession>)) {
        if let Some(s) = self.tabs.strip().active_tab().terms().session(index).cloned() {
            s.update(cx, f);
        }
    }

    fn restart_shell(&mut self, index: ShellIx, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        self.with_session(index, wcx.cx, TermSession::restart);
    }

    fn clear_scrollback(&mut self, index: ShellIx, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        self.with_session(index, wcx.cx, TermSession::clear_history);
    }

    /// Moves session `index` into a tab of its own.
    fn shell_to_tab(&mut self, index: ShellIx, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let Some(session) = self.tabs.strip_mut().active_tab_mut().terms_mut().remove(index) else { return };
        self.insert_shell_tab(session, wcx);
        self.close_empty_shell_tabs();
        self.tabs.mark_changed();
    }

    /// A shell's pill dropped on the tab bar: the shell leaves its tab (the active one or the other half of a split
    /// view) and becomes a shell tab in the gap the bar showed, inside a group only between two of its members.
    pub(super) fn pill_to_tab(&mut self, shell: TermSessionId, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let len = self.tabs.strip().tabs().len();
        let Some(at) = self.tabs.bar_mut().take_shell_pill(len) else { return };
        let from = (self.tabs.strip().tabs().iter().enumerate())
            .find_map(|(i, tab)| Some((i, tab.terms().position_of(shell, wcx.cx)?)));
        let Some((tab, ix)) = from else { return };
        let group = self.tabs.strip().group_at_gap(at).cloned();
        let Some(session) = self.tabs.strip_mut().tab_mut(tab).terms_mut().remove(ix) else { return };
        self.insert_shell_tab_at(session, at, group, wcx);
        self.close_empty_shell_tabs();
        self.tabs.mark_changed();
        wcx.request(WindowRequest::Notify);
    }

    /// Moves session `index` of a shell tab back below the list of a folder tab.
    fn shell_to_folder_tab(&mut self, index: ShellIx, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let Some(session) = self.tabs.strip_mut().active_tab_mut().terms_mut().remove(index) else { return };
        let folder = session.read(wcx.cx).shell().folder();
        let target = self.folder_tab_for(folder.as_ref());
        let target_id = self.tabs.strip().tabs()[target].id();
        let terms = self.tabs.strip_mut().tab_mut(target).terms_mut();
        terms.add(session.clone());
        terms.set_hidden(false);
        self.close_empty_shell_tabs();
        if let Some(i) = self.tabs.strip().tabs().iter().position(|t| t.id() == target_id) {
            self.activate(i, wcx);
        }
        focus_session(Some(&session), wcx);
        self.tabs.mark_changed();
    }

    /// The folder tab a shell from a shell tab moves to: the one showing `folder`, else the nearest folder tab to the
    /// left (then right) of the active tab, else a new folder tab for `folder` (This PC without one) next to it.
    fn folder_tab_for(&mut self, folder: Option<&LocalPath>) -> usize {
        let case = filemar_platform::current().path_case();
        let tabs = self.tabs.strip().tabs();
        let is_folder_tab = |i: usize| tabs[i].kind() == TabKind::Folder;
        let shows = |i: usize| {
            folder.is_some_and(|folder| tabs[i].place().local_folder().is_some_and(|f| f.same(folder, case)))
        };
        if let Some(i) = (0..tabs.len()).find(|&i| is_folder_tab(i) && shows(i)) {
            return i;
        }
        let active = self.tabs.strip().active();
        let left = (0..active).rev().find(|&i| is_folder_tab(i));
        if let Some(i) = left.or_else(|| (active + 1..tabs.len()).find(|&i| is_folder_tab(i))) {
            return i;
        }
        let place = folder.cloned().map_or(Place::ThisPc, Place::Folder);
        self.tabs.open(OpenTab::new(place).at(active + 1).behind())
    }

    /// Shell tabs whose last shell is gone close (the window's last tab becomes a folder tab instead).
    fn close_empty_shell_tabs(&mut self) {
        let empty: Vec<TabId> = (self.tabs.strip().tabs().iter())
            .filter(|t| t.kind() == TabKind::Shells && t.terms().sessions().is_empty())
            .map(|t| t.id())
            .collect();
        for id in empty {
            let Some(i) = self.tabs.strip().tabs().iter().position(|t| t.id() == id) else { continue };
            if !self.tabs.close(i) {
                self.tabs.strip_mut().tab_mut(i).terms_mut().set_shell_tab(false);
            }
        }
    }

    /// The context menus of the terminal area.
    fn area_menu(&mut self, kind: MenuKind, press: ContextPress, wcx: &mut WinCx<'_, '_, OwnTabs>) {
        let entity = wcx.cx.entity();
        let run = move |op: ShellMenuOp| {
            let entity = entity.clone();
            move |window: &mut Window, cx: &mut App| {
                entity.update(cx, |root, cx| {
                    root.with_part(workspace::at, window, cx, |w, wcx| {
                        w.shells().menu_op(op.clone(), wcx);
                        refocus_terminal_later(wcx);
                    })
                })
            }
        };
        let tab = self.tabs.strip().active_tab();
        let terms = tab.terms();
        let shell_tab = tab.kind() == TabKind::Shells;
        let session_entries = |ix: ShellIx| {
            let to_tab = if shell_tab {
                MenuItem::new(t("common.move_shell_folder_tab"), run(ShellMenuOp::ToFolderTab(ix))).into()
            } else {
                MenuItem::new(t("common.move_shell_new_tab"), run(ShellMenuOp::ToTab(ix))).into()
            };
            vec![
                MenuItem::new(t("common.restart_shell"), run(ShellMenuOp::Restart(ix))).into(),
                to_tab,
                MenuItem::new(t("common.close_shell"), run(ShellMenuOp::Close(ix))).into(),
            ]
        };
        let entries = match kind {
            MenuKind::View(ix) => {
                let has_selection = terms.session(ix).is_some_and(|s| s.read(wcx.cx).view().has_selection());
                let mut entries = vec![
                    MenuItem::new(t("common.copy"), run(ShellMenuOp::Copy(ix)))
                        .shortcut(Some(copy_key().keystroke()))
                        .enabled(has_selection)
                        .into(),
                    MenuItem::new(t("common.paste"), run(ShellMenuOp::Paste(ix)))
                        .shortcut(Some(paste_key().keystroke()))
                        .into(),
                    MenuEntry::Separator,
                ];
                entries.extend(session_entries(ix));
                entries.push(MenuItem::new(t("common.clear_scrollback"), run(ShellMenuOp::ClearScrollback(ix))).into());
                entries
            }
            MenuKind::Pill(ix) => session_entries(ix),
            MenuKind::Place => TerminalPlacement::ALL
                .iter()
                .map(|&placement| {
                    MenuItem::new(t(placement.label()), run(ShellMenuOp::Place(placement)))
                        .checked(terms.placement() == placement)
                        .into()
                })
                .collect(),
            MenuKind::Shells => Discovery::get(wcx.cx)
                .shell_list(&SettingsStore::read(wcx.cx).terminal.custom_shells)
                .unwrap_or_default()
                .into_iter()
                .map(|shell| MenuItem::new(shell.name.to_string(), run(ShellMenuOp::New(shell.id))).into())
                .collect(),
        };
        if !entries.is_empty() {
            wcx.request(WindowRequest::Menu(MenuRequest::Context(entries, press)));
        }
    }
}

/// The default shell as another user (Windows asks for the account; it opens in a console of its own).
fn shell_as_other_user(cx: &App) {
    let settings = SettingsStore::read(cx);
    let Some(shells) = Discovery::get(cx).shell_list(&settings.terminal.custom_shells) else { return };
    let Some(shell) = filemar_core::launch::find_shell(&shells, settings.terminal.default_shell.as_ref()) else {
        return;
    };
    // A shell program the system has installed.
    let (platform, exe) = (filemar_platform::current(), shell.program.clone());
    let request = LaunchRequest {
        program: exe.clone().into_os_string(),
        args: Vec::new(),
        dir: exe.parent().map(LocalPath::from_system),
        run_as: RunAs::Unelevated,
    };
    filemar_ui_base::worker::spawn("run-as-user", move || {
        if let Err(e) = platform.launcher().launch(&request) {
            filemar_ui_base::notice::error(filemar_i18n::tf!("terminal.cannot_start_another_user", exe.display(), e));
        }
    });
}
