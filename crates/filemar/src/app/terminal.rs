//! Shells in the window: the tab's area with the file list and its terminals (beside or below, resizable) or a
//! shell tab, keyboard routing to a focused terminal, and the Shell commands.

use super::{App, Shared};
use crate::commands::Cmd;
use crate::terminal::area::{self, AreaAction, AreaEnv};
use crate::terminal::tab::TabTerminals;
use crate::terminal::{TermSession, input};
use crate::theme::{Palette, metrics as m};
use egui::{Id, Key, Modifiers, Rect, Sense};
use std::path::PathBuf;

/// Shortcuts that stay with the app while a terminal has the keyboard: Ctrl+Shift combinations (except copy and
/// paste), tab switching, the shell toggle and closing the window. Everything else goes to the shell.
fn reserved(key: Key, physical: Option<Key>, m: Modifiers) -> bool {
    let backtick = key == Key::Backtick || physical == Some(Key::Backtick);
    (m.ctrl && m.shift && !matches!(key, Key::C | Key::V | Key::PageUp | Key::PageDown))
        || (m.ctrl && (key == Key::Tab || backtick))
        || (m.alt && key == Key::F4)
}

/// Size of the terminal part: `ratio` of the space, keeping both parts at least the minimum size.
fn terminal_size(terms: &TabTerminals, avail: f32) -> (f32, f32) {
    let min = m::TERMINAL_MIN_SIZE.min(avail / 2.0);
    ((terms.ratio * avail).clamp(min, (avail - min).max(min)).round(), min)
}

/// The tab's area split into the list part and the terminal part (beside or below).
fn split_rects(full: Rect, terms: &TabTerminals) -> (Rect, Rect) {
    if terms.below {
        let y = full.bottom() - terminal_size(terms, full.height()).0;
        (full.with_max_y(y), full.with_min_y(y))
    } else {
        let x = full.right() - terminal_size(terms, full.width()).0;
        (full.with_max_x(x), full.with_min_x(x))
    }
}

/// The draggable divider between list and terminals; true when a drag ended (the new ratio should be saved).
fn divider(ui: &egui::Ui, full: Rect, terms: &mut TabTerminals, tab_id: u64, p: &Palette) -> bool {
    let below = terms.below;
    let avail = if below { full.height() } else { full.width() };
    let (size, min) = terminal_size(terms, avail);
    let grip = m::SPLITTER_GRIP;
    let handle = if below {
        Rect::from_center_size(egui::pos2(full.center().x, full.bottom() - size), egui::vec2(full.width(), grip))
    } else {
        Rect::from_center_size(egui::pos2(full.right() - size, full.center().y), egui::vec2(grip, full.height()))
    };
    let resp = ui.interact(handle, Id::unique(("terminal_split", tab_id, below)), Sense::drag());
    if resp.hovered() || resp.dragged() {
        let icon = if below { egui::CursorIcon::ResizeVertical } else { egui::CursorIcon::ResizeHorizontal };
        ui.ctx().set_cursor_icon(icon);
    }
    if resp.dragged()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let size = if below { full.bottom() - pos.y } else { full.right() - pos.x };
        terms.ratio = (size.clamp(min, (avail - min).max(min)) / avail.max(1.0)).clamp(0.05, 0.95);
    }
    let color = if resp.hovered() || resp.dragged() { p.accent } else { p.divider };
    let stroke = egui::Stroke::new(if resp.dragged() { 2.0 } else { 1.0 }, color);
    if below {
        ui.painter().hline(full.x_range(), handle.center().y, stroke);
    } else {
        ui.painter().vline(handle.center().x, full.y_range(), stroke);
    }
    resp.drag_stopped()
}

/// Ctrl+` / Ctrl+Shift+` by key position (left of 1), so they work on layouts where that key is not a backtick.
pub(super) fn take_backtick(i: &mut egui::InputState) -> Option<Cmd> {
    let (pos, shift) = i.events.iter().enumerate().find_map(|(n, e)| match e {
        egui::Event::Key { physical_key: Some(Key::Backtick), pressed: true, modifiers, .. }
            if modifiers.ctrl && !modifiers.alt =>
        {
            Some((n, modifiers.shift))
        }
        _ => None,
    })?;
    let cmd = if shift { Cmd::NewShellTab } else { Cmd::ToggleShell };
    // Only while the command keeps its default shortcut: a changed one is matched like any other.
    if crate::commands::keymap::shortcut(cmd) != crate::commands::Command::get(cmd).default_shortcut {
        return None;
    }
    i.events.remove(pos);
    Some(cmd)
}

impl App {
    /// The active tab's focused terminal, if one has the keyboard.
    fn focused_session(&mut self, ctx: &egui::Context) -> Option<&mut TermSession> {
        let terms = &mut self.tabs.active_tab_mut().terms;
        if !terms.visible() {
            return None;
        }
        let session = terms.active_session_mut()?;
        ctx.memory(|m| m.has_focus(session.widget_id())).then_some(session)
    }

    pub(super) fn terminal_has_focus(&mut self, ctx: &egui::Context) -> bool {
        self.focused_session(ctx).is_some()
    }

    /// Hands this frame's keyboard input to a focused terminal (before the app's shortcuts see it).
    pub(super) fn terminal_keys(&mut self, ctx: &egui::Context) {
        let Some(session) = self.focused_session(ctx) else { return };
        let outcome = input::keyboard(ctx, session, &|k, p, m| reserved(k, p, m));
        if let Some(text) = outcome.copy {
            ctx.copy_text(text);
        }
        if outcome.request_paste {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
    }

    /// The active tab's content: file list and terminals, or only terminals in a shell tab. Returns the list's
    /// response and whether the list was clicked (it takes the focus from the second list).
    pub(super) fn tab_area(
        &mut self,
        ui: &mut egui::Ui,
        shared: &mut Shared,
        p: &'static Palette,
        keyboard: bool,
    ) -> (Option<egui::Response>, bool) {
        let mut actions = Vec::new();
        let mut list = (None, false);
        let hide_tip = filemar_core::tf!(
            "Hide shells  {}",
            crate::commands::keymap::label(egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::Backtick))
        );
        let env = AreaEnv {
            platform: shared.platform,
            shells: shared.shells.get().map(Vec::as_slice),
            palette: p,
            hide_tip: &hide_tip,
        };
        let tab = &mut self.tabs.tabs[self.tabs.active];
        if tab.terms.visible() && tab.terms.shell_tab {
            area::show(ui, &mut tab.terms, &env, &mut actions);
        } else {
            let full = ui.max_rect();
            let split = tab.terms.visible().then(|| split_rects(full, &tab.terms));
            if let Some((_, term_part)) = split {
                let mut term_ui = ui.new_child(egui::UiBuilder::new().max_rect(term_part));
                area::show(&mut term_ui, &mut tab.terms, &env, &mut actions);
            }
            let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(split.map_or(full, |s| s.0)));
            list = self.list_area(&mut list_ui, shared, p, keyboard);
            // The divider last, so it wins the pointer over the list and terminal edges next to it.
            if split.is_some() {
                let tab = &mut self.tabs.tabs[self.tabs.active];
                if divider(ui, full, &mut tab.terms, tab.id, p) {
                    self.tabs.changed = true;
                }
            }
        }
        let ctx = ui.ctx().clone();
        for action in actions {
            self.area_action(&ctx, action, shared);
        }
        list
    }

    /// Folder for a new shell: the tab's folder (outside a ZIP file).
    fn shell_folder(&self) -> PathBuf {
        let mut dir = self.tabs.active_tab().path.clone();
        if filemar_core::virtual_folder::is_virtual(&dir) {
            return std::env::home_dir().unwrap_or(dir);
        }
        while crate::archive::in_zip(&dir) {
            if !dir.pop() {
                break;
            }
        }
        dir
    }

    /// Opens a shell (`shell`: id, `None`: the default one) in the active tab's terminals, or in a new shell tab.
    pub(super) fn open_shell(&mut self, ctx: &egui::Context, shell: Option<&str>, as_tab: bool, shared: &Shared) {
        let dir = self.shell_folder();
        let session = TermSession::new(shell.unwrap_or(&shared.settings.default_shell), dir.clone());
        let id = session.widget_id();
        if as_tab {
            let group = self.tabs.active_tab().group.clone();
            let at = self.tabs.active + 1;
            let mut tab = crate::tabs::Tab::shell(dir, session);
            tab.group = group;
            self.tabs.tabs.insert(at.min(self.tabs.tabs.len()), tab);
            self.tabs.normalize();
            if let Some(i) = self.tabs.tabs.iter().position(|t| t.terms.sessions.iter().any(|s| s.widget_id() == id)) {
                self.tabs.activate(i);
            }
        } else {
            let terms = &mut self.tabs.active_tab_mut().terms;
            if terms.sessions.is_empty() {
                terms.below = shared.settings.terminal_below;
            }
            terms.add(session);
        }
        self.tabs.changed = true;
        ctx.memory_mut(|m| m.request_focus(id));
    }

    /// Ctrl+`: opens the default shell, shows hidden shells, focuses them, or hides them when they have the focus.
    fn toggle_shell(&mut self, ctx: &egui::Context, shared: &Shared) {
        let focused = self.terminal_has_focus(ctx);
        let terms = &mut self.tabs.active_tab_mut().terms;
        if terms.sessions.is_empty() {
            self.open_shell(ctx, None, false, shared);
            return;
        }
        let id = terms.active_session().map(TermSession::widget_id);
        if focused && !terms.shell_tab {
            terms.hidden = true;
            if let Some(id) = id {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
        } else {
            terms.hidden = false;
            if let Some(id) = id {
                ctx.memory_mut(|m| m.request_focus(id));
            }
        }
        self.tabs.changed = true;
    }

    pub(super) fn run_shell_command(&mut self, ctx: &egui::Context, cmd: Cmd, shared: &mut Shared) {
        let index = self.tabs.active_tab().terms.active;
        match cmd {
            Cmd::ToggleShell => self.toggle_shell(ctx, shared),
            Cmd::NewShell => self.open_shell(ctx, None, false, shared),
            Cmd::NewShellTab => self.open_shell(ctx, None, true, shared),
            Cmd::ShellsBelow => self.area_action(ctx, AreaAction::ToggleBelow, shared),
            Cmd::ShellFollowsFolder => {
                shared.settings.terminal_follows_folder = !shared.settings.terminal_follows_folder;
                shared.save_settings();
            }
            Cmd::RestartShell => self.area_action(ctx, AreaAction::Restart(index), shared),
            Cmd::CloseShell => self.area_action(ctx, AreaAction::Close(index), shared),
            Cmd::MoveShellToTab => self.area_action(ctx, AreaAction::ToTab(index), shared),
            Cmd::MoveShellToFolderTab => self.area_action(ctx, AreaAction::ToFolderTab(index), shared),
            Cmd::ClearScrollback => self.area_action(ctx, AreaAction::ClearHistory(index), shared),
            _ => {}
        }
    }

    pub(super) fn shell_command_enabled(&self, cmd: Cmd) -> Option<bool> {
        let terms = &self.tabs.active_tab().terms;
        let has = terms.active_session().is_some();
        Some(match cmd {
            Cmd::RestartShell | Cmd::CloseShell | Cmd::ClearScrollback => has,
            Cmd::MoveShellToTab => has && (!terms.shell_tab || terms.sessions.len() > 1),
            Cmd::MoveShellToFolderTab => has && terms.shell_tab,
            Cmd::ShellsBelow => !terms.shell_tab,
            _ => return None,
        })
    }

    pub(super) fn shell_command_checked(&self, cmd: Cmd, shared: &Shared) -> Option<bool> {
        let terms = &self.tabs.active_tab().terms;
        match cmd {
            Cmd::ToggleShell => Some(terms.visible()),
            Cmd::ShellsBelow => {
                Some(if terms.sessions.is_empty() { shared.settings.terminal_below } else { terms.below })
            }
            Cmd::ShellFollowsFolder => Some(shared.settings.terminal_follows_folder),
            _ => None,
        }
    }

    fn area_action(&mut self, ctx: &egui::Context, action: AreaAction, shared: &mut Shared) {
        let terms = &mut self.tabs.active_tab_mut().terms;
        let focus = |ctx: &egui::Context, s: Option<&TermSession>| {
            if let Some(s) = s {
                ctx.memory_mut(|m| m.request_focus(s.widget_id()));
            }
        };
        match action {
            AreaAction::Activate(i) => {
                terms.active = i.min(terms.sessions.len().saturating_sub(1));
                focus(ctx, terms.active_session());
            }
            AreaAction::Close(i) => {
                terms.remove(i);
                focus(ctx, terms.active_session());
                self.close_empty_shell_tabs();
            }
            AreaAction::New(shell) => self.open_shell(ctx, shell.as_deref(), false, shared),
            AreaAction::Restart(i) => {
                if let Some(s) = terms.sessions.get_mut(i) {
                    s.restart();
                }
            }
            AreaAction::ToTab(i) => {
                let Some(session) = terms.remove(i) else { return };
                let path = session.folder();
                let group = self.tabs.active_tab().group.clone();
                let at = self.tabs.active + 1;
                let id = session.widget_id();
                let mut tab = crate::tabs::Tab::shell(path, session);
                tab.group = group;
                self.tabs.tabs.insert(at.min(self.tabs.tabs.len()), tab);
                self.tabs.normalize();
                self.tabs.activate(at.min(self.tabs.tabs.len() - 1));
                ctx.memory_mut(|m| m.request_focus(id));
                self.close_empty_shell_tabs();
            }
            AreaAction::ToFolderTab(i) => {
                let Some(session) = terms.remove(i) else { return };
                let target = self.folder_tab_for(&session.folder(), shared);
                let id = session.widget_id();
                let terms = &mut self.tabs.tabs[target].terms;
                terms.add(session);
                terms.hidden = false;
                self.tabs.activate(target);
                ctx.memory_mut(|m| m.request_focus(id));
                self.close_empty_shell_tabs();
            }
            AreaAction::Hide => {
                terms.hidden = true;
                if let Some(s) = terms.active_session() {
                    ctx.memory_mut(|m| m.surrender_focus(s.widget_id()));
                }
            }
            AreaAction::ToggleBelow => {
                terms.below = !(if terms.sessions.is_empty() { shared.settings.terminal_below } else { terms.below });
                shared.settings.terminal_below = terms.below;
                shared.save_settings();
            }
            AreaAction::Copy(text) => ctx.copy_text(text),
            AreaAction::RequestPaste => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            AreaAction::ClearHistory(i) => {
                if let Some(s) = terms.sessions.get_mut(i) {
                    s.view.scroll = 0;
                    s.view.selection = None;
                    s.term().clear_history();
                }
            }
        }
        self.tabs.changed = true;
    }

    /// The default shell as another user (Windows asks for the account; it opens in a console of its own).
    pub(super) fn shell_as_other_user(&mut self, shared: &Shared) {
        let Some(shells) = shared.shells.get() else { return };
        let Some(shell) = filemar_core::terminal::shell::find(shells, &shared.settings.default_shell) else { return };
        let (platform, exe) = (shared.platform, shell.program.clone());
        let _ = std::thread::Builder::new().name("run-as-user".into()).spawn(move || {
            if let Err(e) = platform.run_as_user(&exe) {
                eprintln!("cannot start {} as another user: {e}", exe.display());
            }
        });
    }

    /// The folder tab a shell from a shell tab moves to: the one showing `folder`, else the nearest folder tab to the
    /// left (then right) of the active tab, else a new folder tab for `folder` next to it.
    fn folder_tab_for(&mut self, folder: &std::path::Path, shared: &Shared) -> usize {
        let case = shared.platform.path_case();
        let key = case.path_key(folder);
        let tabs = &self.tabs.tabs;
        let is_folder_tab = |i: usize| !tabs[i].terms.shell_tab;
        if let Some(i) = (0..tabs.len()).find(|&i| is_folder_tab(i) && case.path_key(&tabs[i].path) == key) {
            return i;
        }
        let active = self.tabs.active;
        let left = (0..active).rev().find(|&i| is_folder_tab(i));
        if let Some(i) = left.or_else(|| (active + 1..tabs.len()).find(|&i| is_folder_tab(i))) {
            return i;
        }
        self.tabs.open(folder.to_path_buf(), Some(active + 1), None, false)
    }

    /// Shell tabs whose last shell is gone close (the window's last tab becomes a folder tab instead).
    pub(super) fn close_empty_shell_tabs(&mut self) {
        let empty: Vec<u64> =
            self.tabs.tabs.iter().filter(|t| t.terms.shell_tab && t.terms.sessions.is_empty()).map(|t| t.id).collect();
        for id in empty {
            let Some(i) = self.tabs.position_of(id) else { continue };
            if !self.tabs.close(i) {
                self.tabs.tabs[i].terms.shell_tab = false;
            }
        }
    }

    /// Bookkeeping after the frame: sessions whose shell exited go; shells follow their tab's folder.
    pub(super) fn terminals_after_frame(&mut self) {
        let mut changed = false;
        for tab in &mut self.tabs.tabs {
            changed |= tab.terms.remove_exited();
        }
        if changed {
            self.close_empty_shell_tabs();
            self.tabs.changed = true;
        }
    }

    /// The shell of a shell tab changes folder (navigation bar, sidebar).
    pub(super) fn shell_tab_go(&mut self, path: PathBuf) -> bool {
        let tab = self.tabs.active_tab_mut();
        if !tab.terms.shell_tab {
            return false;
        }
        if let Some(s) = tab.terms.active_session_mut() {
            s.follow(&path);
        }
        tab.path = path;
        self.tabs.changed = true;
        true
    }
}
