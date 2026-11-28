//! The Shell commands and what the terminal area asks for: opening, closing, moving and restarting shells, the
//! arrangement, the area's context menus.

use super::Root;
use crate::commands::Cmd;
use crate::commands::keymap;
use crate::keys::{Key, KeyboardShortcut, Modifiers};
use crate::shared::Shared;
use crate::terminal::TermSession;
use crate::terminal::area::{AreaAction, MenuKind};
use crate::widgets::menu::MenuEntry;
use filemar_fs::path::LocalPath;
use filemar_i18n::t;
use filemar_platform::{LaunchRequest, RunAs};
use gpui::{Context, Entity, Pixels, Point, Window};

/// The terminal's own copy and paste keys (fixed, not commands), shown in its context menu in the UI language.
const COPY_KEY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::C);
const PASTE_KEY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::CTRL, Key::V);

impl Root {
    pub(super) fn focus_session(
        &self,
        session: Option<&Entity<TermSession>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = session {
            let focus = s.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
        }
    }

    /// A new shell tab right of the active tab (in its group; behind its split view and the pinned tabs), showing
    /// `session`.
    fn insert_shell_tab(&mut self, session: Entity<TermSession>, window: &mut Window, cx: &mut Context<Self>) {
        let dir = session.read(cx).shell().folder().into_path_buf();
        let group = self.tabs.strip().active_tab().group().map(str::to_owned);
        let at = self.tabs.open(dir, Some(self.tabs.strip().active() + 1), group, false);
        let terms = self.tabs.strip_mut().tab_mut(at).terms_mut();
        terms.set_shell_tab(true);
        terms.add(session.clone());
        self.activate_tab(at, window, cx);
        self.focus_session(Some(&session), window, cx);
    }

    /// Opens a shell (`shell`: id, `None`: the default one) in the active tab's terminals, or in a new shell tab.
    pub(super) fn open_shell(
        &mut self,
        shell: Option<&str>,
        as_tab: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.shell_folder();
        let settings = &Shared::get(cx).settings();
        let (default, below) = (settings.default_shell.clone(), settings.terminal_below);
        let session = TermSession::create(shell.unwrap_or(&default), dir, cx);
        self.watch_session(&session, window, cx);
        if as_tab {
            self.insert_shell_tab(session, window, cx);
        } else {
            let terms = self.tabs.strip_mut().active_tab_mut().terms_mut();
            if terms.sessions().is_empty() {
                terms.set_below(below);
            }
            terms.add(session.clone());
            self.focus_session(Some(&session), window, cx);
        }
        self.tabs.mark_changed();
    }

    /// Ctrl+`: opens the default shell, shows hidden shells, focuses them, or hides them when they have the focus.
    fn toggle_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self.focused_terminal(window, cx).is_some();
        let terms = self.tabs.strip_mut().active_tab_mut().terms_mut();
        if terms.sessions().is_empty() {
            self.open_shell(None, false, window, cx);
            return;
        }
        if focused && !terms.shell_tab() {
            terms.set_hidden(true);
            self.focus_list(window, cx);
        } else {
            terms.set_hidden(false);
            let session = terms.active_session().cloned();
            self.focus_session(session.as_ref(), window, cx);
        }
        self.tabs.mark_changed();
    }

    /// The command bar's shell button: hides visible shells of a folder tab, otherwise like Ctrl+`.
    pub(super) fn shell_button(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let terms = self.tabs.strip_mut().active_tab_mut().terms_mut();
        if terms.visible() && !terms.shell_tab() {
            terms.set_hidden(true);
            self.focus_list(window, cx);
            self.tabs.mark_changed();
        } else {
            self.toggle_shell(window, cx);
        }
        cx.notify();
    }

    pub(super) fn run_shell_command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.tabs.strip().active_tab().terms().active();
        match cmd {
            Cmd::ToggleShell => self.toggle_shell(window, cx),
            Cmd::NewShell => self.open_shell(None, false, window, cx),
            Cmd::NewShellTab => self.open_shell(None, true, window, cx),
            Cmd::ShellsBelow => self.area_action(AreaAction::ToggleBelow, window, cx),
            Cmd::RestartShell => self.restart_shell(index, cx),
            Cmd::CloseShell => self.area_action(AreaAction::Close(index), window, cx),
            Cmd::MoveShellToTab => self.shell_to_tab(index, window, cx),
            Cmd::MoveShellToFolderTab => self.shell_to_folder_tab(index, window, cx),
            Cmd::ClearScrollback => self.clear_scrollback(index, cx),
            Cmd::ShellAsOtherUser => self.shell_as_other_user(cx),
            Cmd::RestartAsAdmin => crate::window_list::process(cx).restart_elevated(cx),
            _ => {}
        }
        cx.notify();
    }

    /// Whether a Shell command can run now (`None` for other commands).
    pub(crate) fn shell_command_enabled(&self, cmd: Cmd) -> Option<bool> {
        let terms = self.tabs.strip().active_tab().terms();
        let has = terms.active_session().is_some();
        Some(match cmd {
            Cmd::RestartShell | Cmd::CloseShell | Cmd::ClearScrollback => has,
            Cmd::MoveShellToTab => has && (!terms.shell_tab() || terms.sessions().len() > 1),
            Cmd::MoveShellToFolderTab => has && terms.shell_tab(),
            Cmd::ShellsBelow => !terms.shell_tab(),
            _ => return None,
        })
    }

    /// Check marks of the Shell commands (`None` for other commands).
    pub(crate) fn shell_command_checked(&self, cmd: Cmd, cx: &gpui::App) -> Option<bool> {
        let terms = self.tabs.strip().active_tab().terms();
        let s = &Shared::get(cx).settings();
        match cmd {
            Cmd::ToggleShell => Some(terms.visible()),
            Cmd::ShellsBelow => Some(if terms.sessions().is_empty() { s.terminal_below } else { terms.below() }),
            _ => None,
        }
    }

    pub(super) fn area_action(&mut self, action: AreaAction, window: &mut Window, cx: &mut Context<Self>) {
        let terms = self.tabs.strip_mut().active_tab_mut().terms_mut();
        match action {
            AreaAction::Activate(i) => {
                terms.activate(i);
                let session = terms.active_session().cloned();
                self.focus_session(session.as_ref(), window, cx);
            }
            AreaAction::Close(i) => {
                terms.remove(i);
                let session = terms.active_session().cloned();
                if session.is_some() {
                    self.focus_session(session.as_ref(), window, cx);
                } else {
                    self.focus_list(window, cx);
                }
                self.close_empty_shell_tabs();
                if self.tabs.strip().active() < self.tabs.strip().tabs().len() {
                    self.activate_tab(self.tabs.strip().active(), window, cx);
                }
            }
            AreaAction::New(shell) => self.open_shell(shell.as_deref(), false, window, cx),
            AreaAction::Hide => {
                terms.set_hidden(true);
                self.focus_list(window, cx);
            }
            AreaAction::ToggleBelow | AreaAction::Below(_) => {
                let below = Shared::change_settings(cx, |s| {
                    let now = if terms.sessions().is_empty() { s.terminal_below } else { terms.below() };
                    s.terminal_below = match action {
                        AreaAction::Below(below) => below,
                        _ => !now,
                    };
                    s.terminal_below
                });
                let terms = self.tabs.strip_mut().active_tab_mut().terms_mut();
                terms.set_below(below);
                // The shell keeps the keyboard (the click on the strip went to the window).
                let session = terms.active_session().cloned();
                self.focus_session(session.as_ref(), window, cx);
            }
            AreaAction::Menu(kind, at) => self.area_menu(kind, at, window, cx),
            AreaAction::Blur => {
                if self.menu.is_none() {
                    self.focus_list(window, cx);
                }
            }
        }
        self.tabs.mark_changed();
        cx.notify();
    }

    /// Runs `f` on session `index` of the active tab.
    fn with_session(&self, index: usize, cx: &mut Context<Self>, f: fn(&mut TermSession, &mut Context<TermSession>)) {
        if let Some(s) = self.tabs.strip().active_tab().terms().sessions().get(index).cloned() {
            s.update(cx, f);
        }
    }

    fn restart_shell(&mut self, index: usize, cx: &mut Context<Self>) {
        self.with_session(index, cx, TermSession::restart);
    }

    fn clear_scrollback(&mut self, index: usize, cx: &mut Context<Self>) {
        self.with_session(index, cx, TermSession::clear_history);
    }

    /// Gives the active tab's shell the keyboard once the closing menu has handed it back to the list.
    fn refocus_terminal_later(&self, window: &mut Window, cx: &mut Context<Self>) {
        let root = cx.entity();
        window.defer(cx, move |window, cx| {
            root.update(cx, |root, cx| {
                let terms = root.tabs.strip().active_tab().terms();
                let session = terms.active_session().filter(|_| terms.visible()).cloned();
                root.focus_session(session.as_ref(), window, cx);
            })
        });
    }

    /// Moves session `index` into a tab of its own.
    fn shell_to_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.tabs.strip_mut().active_tab_mut().terms_mut().remove(index) else { return };
        self.insert_shell_tab(session, window, cx);
        self.close_empty_shell_tabs();
        self.tabs.mark_changed();
    }

    /// Moves session `index` of a shell tab back below the list of a folder tab.
    fn shell_to_folder_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.tabs.strip_mut().active_tab_mut().terms_mut().remove(index) else { return };
        let folder = session.read(cx).shell().folder();
        let target = self.folder_tab_for(&folder);
        let target_id = self.tabs.strip().tabs()[target].id();
        let terms = self.tabs.strip_mut().tab_mut(target).terms_mut();
        terms.add(session.clone());
        terms.set_hidden(false);
        self.close_empty_shell_tabs();
        if let Some(i) = self.tabs.strip().tabs().iter().position(|t| t.id() == target_id) {
            self.activate_tab(i, window, cx);
        }
        self.focus_session(Some(&session), window, cx);
        self.tabs.mark_changed();
    }

    /// The folder tab a shell from a shell tab moves to: the one showing `folder`, else the nearest folder tab to the
    /// left (then right) of the active tab, else a new folder tab for `folder` next to it.
    fn folder_tab_for(&mut self, folder: &std::path::Path) -> usize {
        let case = filemar_platform::current().path_case();
        let key = case.path_key(folder);
        let tabs = self.tabs.strip().tabs();
        let is_folder_tab = |i: usize| !tabs[i].terms().shell_tab();
        if let Some(i) = (0..tabs.len()).find(|&i| is_folder_tab(i) && case.path_key(tabs[i].path()) == key) {
            return i;
        }
        let active = self.tabs.strip().active();
        let left = (0..active).rev().find(|&i| is_folder_tab(i));
        if let Some(i) = left.or_else(|| (active + 1..tabs.len()).find(|&i| is_folder_tab(i))) {
            return i;
        }
        self.tabs.open(folder.to_path_buf(), Some(active + 1), None, false)
    }

    /// Shell tabs whose last shell is gone close (the window's last tab becomes a folder tab instead).
    pub(super) fn close_empty_shell_tabs(&mut self) {
        let empty: Vec<u64> = self
            .tabs
            .strip()
            .tabs()
            .iter()
            .filter(|t| t.terms().shell_tab() && t.terms().sessions().is_empty())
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
    fn area_menu(&mut self, kind: MenuKind, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let entity = cx.entity();
        let run = move |f: fn(&mut Root, usize, &mut Window, &mut Context<Root>), index: usize| {
            let entity = entity.clone();
            move |window: &mut Window, cx: &mut gpui::App| {
                entity.update(cx, |root, cx| {
                    f(root, index, window, cx);
                    root.refocus_terminal_later(window, cx);
                })
            }
        };
        let terms = self.tabs.strip().active_tab().terms();
        let shell_tab = terms.shell_tab();
        let session_entries = |index: usize| {
            let mut entries =
                vec![MenuEntry::item(t("common.restart_shell"), run(|r, i, _, cx| r.restart_shell(i, cx), index))];
            if shell_tab {
                entries.push(MenuEntry::item(t("common.move_shell_folder_tab"), run(Root::shell_to_folder_tab, index)));
            } else {
                entries.push(MenuEntry::item(t("common.move_shell_new_tab"), run(Root::shell_to_tab, index)));
            }
            entries.push(MenuEntry::item(
                t("common.close_shell"),
                run(|r, i, w, cx| r.area_action(AreaAction::Close(i), w, cx), index),
            ));
            entries
        };
        let entries = match kind {
            MenuKind::View(index) => {
                let has_selection = terms.sessions().get(index).is_some_and(|s| s.read(cx).view().has_selection());
                let mut entries = vec![
                    MenuEntry::item(
                        t("common.copy"),
                        run(|r, i, _, cx| r.with_session(i, cx, |s, cx| s.copy(cx)), index),
                    )
                    .shortcut(Some(keymap::label(COPY_KEY)))
                    .enabled(has_selection),
                    MenuEntry::item(
                        t("common.paste"),
                        run(|r, i, _, cx| r.with_session(i, cx, |s, cx| s.paste(cx)), index),
                    )
                    .shortcut(Some(keymap::label(PASTE_KEY))),
                    MenuEntry::Separator,
                ];
                entries.extend(session_entries(index));
                entries.push(MenuEntry::item(
                    t("common.clear_scrollback"),
                    run(|r, i, _, cx| r.clear_scrollback(i, cx), index),
                ));
                entries
            }
            MenuKind::Pill(index) => session_entries(index),
            MenuKind::Place => [(true, t("common.below_list")), (false, t("common.right_list"))]
                .into_iter()
                .map(|(below, label)| {
                    // `run` takes plain functions: the place travels as the index (1 = below).
                    let place = run(|r, i, w, cx| r.area_action(AreaAction::Below(i == 1), w, cx), usize::from(below));
                    MenuEntry::item(label, place).checked(terms.below() == below)
                })
                .collect(),
            MenuKind::Shells => {
                let shells = Shared::get(cx).shell_list().unwrap_or_default();
                let entity = cx.entity();
                shells
                    .into_iter()
                    .map(|shell| {
                        let entity = entity.clone();
                        MenuEntry::item(shell.name.clone(), move |window, cx| {
                            entity.update(cx, |root, cx| {
                                root.area_action(AreaAction::New(Some(shell.id.clone())), window, cx);
                                root.refocus_terminal_later(window, cx);
                            })
                        })
                    })
                    .collect()
            }
        };
        if !entries.is_empty() {
            self.open_menu(entries, at, window, cx);
        }
    }

    /// The default shell as another user (Windows asks for the account; it opens in a console of its own).
    fn shell_as_other_user(&self, cx: &Context<Self>) {
        let shared = Shared::get(cx);
        let Some(shells) = shared.shell_list() else { return };
        let Some(shell) = filemar_core::launch::find_shell(&shells, &shared.settings().default_shell) else { return };
        // A shell program the system has installed.
        let (platform, exe) = (filemar_platform::current(), shell.program.clone());
        let request = LaunchRequest {
            program: exe.clone().into_os_string(),
            args: Vec::new(),
            dir: exe.parent().map(LocalPath::from_system),
            run_as: RunAs::Unelevated,
        };
        let _ = crate::worker::start("run-as-user", move || {
            if let Err(e) = platform.launcher().launch(&request) {
                crate::notice::error(filemar_i18n::tf!("terminal.cannot_start_another_user", exe.display(), e));
            }
        });
    }
}
