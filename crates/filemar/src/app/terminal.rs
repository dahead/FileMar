//! Shells in the window: the tab's area with the file list and its terminals (beside or below, resizable) or a
//! shell tab, keyboard routing to a focused terminal, and the Shell commands (`terminal_actions.rs`).

use super::Root;
use crate::shared::Shared;
use crate::terminal::area;
use crate::terminal::tab::TabTerminals;
use crate::terminal::{TermEvent, TermSession, input};
use crate::theme::{Palette, metrics as m};
use crate::widgets::drag;
use filemar_core::session::TabState;
use gpui::{
    AnyElement, Bounds, Context, Entity, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Point, Styled as _, Window, canvas, div, prelude::FluentBuilder as _,
    px, relative,
};
use std::rc::Rc;

impl Root {
    /// The active tab's shell, if it has the keyboard.
    pub(super) fn focused_terminal(&self, window: &Window, cx: &gpui::App) -> Option<Entity<TermSession>> {
        let terms = &self.tabs.active_tab().terms;
        let session = terms.active_session().filter(|_| terms.visible())?;
        session.read(cx).focus.is_focused(window).then(|| session.clone())
    }

    /// A key that a focused shell keeps (the window's shortcut must not run): everything but the reserved shortcuts.
    /// Printable keys reach the window before their text reaches the shell, so the window has to step aside.
    pub(super) fn terminal_keeps_key(&self, e: &KeyDownEvent, window: &Window, cx: &gpui::App) -> bool {
        !input::reserved(&e.keystroke) && self.focused_terminal(window, cx).is_some()
    }

    /// Ctrl+` / Ctrl+Shift+` also as the shifted character and by the key left of 1 on layouts without a backtick
    /// key (German: ^ and °), while the commands keep their default shortcuts.
    pub(super) fn backtick_command(e: &KeyDownEvent) -> Option<crate::commands::Cmd> {
        use crate::commands::{Cmd, Command, keymap};
        let m = e.keystroke.modifiers;
        if !m.control
            || m.alt
            || m.platform
            || !matches!(e.keystroke.key.as_str(), "`" | "~" | "^" | "°" | "dead_circumflex")
        {
            return None;
        }
        let cmd = if m.shift { Cmd::NewShellTab } else { Cmd::ToggleShell };
        (keymap::shortcut(cmd) == Command::get(cmd).default_shortcut).then_some(cmd)
    }

    /// Redraws the window when a shell's title changes or it exits; exited shells leave their tabs.
    pub(super) fn watch_session(&mut self, session: &Entity<TermSession>, window: &mut Window, cx: &mut Context<Self>) {
        // Detached: a shell moved to another window is watched there too; the handler is idempotent.
        cx.subscribe_in(session, window, |root, _, _: &TermEvent, window, cx| root.terminals_changed(window, cx))
            .detach();
    }

    fn terminals_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut changed = false;
        for tab in &mut self.tabs.tabs {
            changed |= tab.terms.remove_exited(cx);
        }
        if changed {
            self.close_empty_shell_tabs();
            self.tabs.changed = true;
            // An exited shell had the keyboard: the active tab's shell (shell tab) or its list takes it.
            if self.focused_terminal(window, cx).is_none() {
                let terms = &self.tabs.active_tab().terms;
                match terms.active_session().filter(|_| terms.shell_tab).cloned() {
                    Some(s) => {
                        let focus = s.read(cx).focus.clone();
                        window.focus(&focus, cx);
                    }
                    None => self.activate_tab(self.tabs.active, window, cx),
                }
            }
        }
        cx.notify();
    }

    /// Terminals of the tabs restored from the session (same order as the window's tabs).
    pub(super) fn restore_terminals(&mut self, states: &[TabState], window: &mut Window, cx: &mut Context<Self>) {
        // Viewers of files that waited in the tray with the window.
        let ids: Vec<u64> = self.tabs.tabs.iter().map(|t| t.id).collect();
        self.adopt_file_views(&ids, states, window, cx);
        for (i, state) in states.iter().enumerate().take(self.tabs.tabs.len()) {
            if state.terminals.is_empty() {
                continue;
            }
            let terms = TabTerminals::restore(state, cx);
            for s in &terms.sessions {
                self.watch_session(s, window, cx);
            }
            self.tabs.tabs[i].terms = terms;
        }
    }

    /// The active tab's content: file list and terminals, or only terminals in a shell tab.
    pub(super) fn tab_area(
        &mut self,
        list: AnyElement,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = self.focused_terminal(window, cx).is_some();
        let root = cx.entity();
        let on: area::OnAction = Rc::new(move |action, window, cx| {
            root.update(cx, |root, cx| root.area_action(action, window, cx));
        });
        let hide_tip = filemar_core::tf!(
            "Hide shells  {}",
            crate::commands::keymap::shortcut(crate::commands::Cmd::ToggleShell)
                .map(crate::commands::keymap::label)
                .unwrap_or_default()
        );
        let terms = &self.tabs.active_tab().terms;
        if !terms.visible() {
            return list;
        }
        let area = area::show(terms, cx, p, focused, hide_tip.into(), on);
        if terms.shell_tab {
            return area;
        }
        let (below, ratio, dragging) = (terms.below, terms.ratio, terms.drag.is_some());
        let bounds = terms.bounds.clone();
        let min = px(m::TERMINAL_MIN_SIZE);
        let term_part = div()
            .flex_none()
            .overflow_hidden()
            .when(below, |d| d.w_full().h(relative(ratio)).min_h(min))
            .when(!below, |d| d.h_full().w(relative(ratio)).min_w(min))
            .child(area);
        let list_part =
            div().flex_1().overflow_hidden().when(below, |d| d.min_h(min)).when(!below, |d| d.min_w(min)).child(list);
        let grip = px(m::SPLITTER_GRIP);
        let line = if dragging { 2.0 } else { 1.0 };
        let divider = div()
            .id("terminal_split")
            .relative()
            .flex_none()
            .when(below, |d| d.w_full().h(px(1.0)))
            .when(!below, |d| d.h_full().w(px(1.0)))
            .bg(if dragging { p.accent } else { p.divider })
            .child(
                // A wider invisible grip over the line.
                div()
                    .id("terminal_split_grip")
                    .absolute()
                    .when(below, |d| {
                        d.left_0().right_0().top(px(-(f32::from(grip) - line) / 2.0)).h(grip).cursor_row_resize()
                    })
                    .when(!below, |d| {
                        d.top_0().bottom_0().left(px(-(f32::from(grip) - line) / 2.0)).w(grip).cursor_col_resize()
                    })
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::split_down)),
            );
        div()
            .size_full()
            .flex()
            .when(below, |d| d.flex_col())
            .child(list_part)
            .child(divider)
            .child(term_part)
            .child(canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {}).absolute().size_full())
            .when(dragging, |d| d.child(drag::tracker(cx, Self::split_move, Self::split_end)))
            .into_any_element()
    }

    fn split_down(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let terms = &mut self.tabs.active_tab_mut().terms;
        let along = if terms.below { e.position.y } else { e.position.x };
        terms.drag = Some((terms.ratio, f32::from(along)));
        cx.stop_propagation();
        cx.notify();
    }

    fn split_move(&mut self, at: Point<Pixels>, _: &mut Window, cx: &mut Context<Self>) {
        let terms = &mut self.tabs.active_tab_mut().terms;
        if terms.drag.is_none() {
            return;
        }
        let b: Bounds<Pixels> = terms.bounds.get();
        let (avail, size) = if terms.below {
            (f32::from(b.size.height), f32::from(b.bottom() - at.y))
        } else {
            (f32::from(b.size.width), f32::from(b.right() - at.x))
        };
        let min = m::TERMINAL_MIN_SIZE.min(avail / 2.0);
        let ratio = (size.clamp(min, (avail - min).max(min)) / avail.max(1.0)).clamp(0.05, 0.95);
        if (ratio - terms.ratio).abs() > f32::EPSILON {
            terms.ratio = ratio;
            cx.notify();
        }
    }

    fn split_end(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.tabs.active_tab_mut().terms.drag = None;
        self.tabs.changed = true;
        cx.notify();
    }

    /// Folder for a new shell: the tab's folder (outside a ZIP file; home for virtual folders).
    pub(super) fn shell_folder(&self) -> std::path::PathBuf {
        shell_dir(self.tabs.active_tab().path.clone())
    }

    /// Shells of the active tab follow its folder when the setting is on (called after the list navigated).
    pub(super) fn terminals_follow(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        // A virtual folder (a plugin's file system, the trash, This PC) is no folder a shell could go to.
        if !Shared::get(cx).settings.terminal_follows_folder || filemar_core::virtual_folder::is_virtual(path) {
            return;
        }
        let sessions = self.tabs.active_tab().terms.sessions.clone();
        for s in sessions {
            s.update(cx, |s, _| s.follow(path));
        }
    }

    /// The shell of a shell tab changes folder (navigation bar, sidebar); false for folder tabs.
    pub fn shell_tab_go(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) -> bool {
        let tab = self.tabs.active_tab_mut();
        if !tab.terms.shell_tab {
            return false;
        }
        if let Some(s) = tab.terms.active_session().cloned() {
            s.update(cx, |s, _| s.follow(&path));
        }
        tab.path = path;
        self.tabs.changed = true;
        true
    }
}

/// Folder for a shell showing `dir`: outside a ZIP file; home for virtual folders.
pub(super) fn shell_dir(mut dir: std::path::PathBuf) -> std::path::PathBuf {
    if filemar_core::virtual_folder::is_virtual(&dir) {
        return std::env::home_dir().unwrap_or(dir);
    }
    while crate::archive::in_archive(&dir) {
        if !dir.pop() {
            break;
        }
    }
    dir
}
