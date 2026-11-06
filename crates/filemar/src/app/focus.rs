//! Keyboard focus between the panes (F6 / Shift+F6, like Explorer): address bar → filter → navigation pane →
//! file list → shell, skipping what is not shown. And the full-screen steps of Shift+F11: window → full screen with
//! the tab bar → full screen with the current tab only.

use super::{App, Shared};
use egui::ViewportCommand;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pane {
    Address,
    Filter,
    Sidebar,
    List,
    Shell,
}

const ORDER: [Pane; 5] = [Pane::Address, Pane::Filter, Pane::Sidebar, Pane::List, Pane::Shell];

impl App {
    fn current_pane(&mut self, ctx: &egui::Context) -> Pane {
        if self.nav.editing() {
            Pane::Address
        } else if self.find.box_focused {
            Pane::Filter
        } else if self.sidebar.has_focus() {
            Pane::Sidebar
        } else if self.terminal_has_focus(ctx) {
            Pane::Shell
        } else {
            Pane::List
        }
    }

    fn pane_available(&self, pane: Pane, shared: &Shared) -> bool {
        let tab = self.tabs.active_tab();
        match pane {
            Pane::Address => !self.tab_only,
            Pane::Filter => !self.tab_only && tab.list.is_some(),
            Pane::Sidebar => !self.tab_only && shared.settings.show_sidebar,
            Pane::List => tab.list.is_some(),
            Pane::Shell => tab.terms.visible() && tab.terms.active_session().is_some(),
        }
    }

    /// Moves the keyboard focus to the next (`forward`) or previous shown pane.
    pub(super) fn cycle_focus(&mut self, ctx: &egui::Context, forward: bool, shared: &Shared) {
        let current = self.current_pane(ctx);
        let at = ORDER.iter().position(|p| *p == current).unwrap_or(3);
        let n = ORDER.len();
        let next = (1..n)
            .map(|step| ORDER[if forward { (at + step) % n } else { (at + n - step) % n }])
            .find(|p| self.pane_available(*p, shared));
        let Some(next) = next else { return };
        // Leave the current pane: no text field, shell or sidebar keeps the keyboard.
        self.nav.end_edit();
        self.sidebar.blur();
        self.second_focused = false;
        if let Some(id) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        match next {
            Pane::Address => {
                let path = self.tabs.active_tab().path.clone();
                self.nav.begin_edit(&path);
            }
            Pane::Filter => {
                if let Some(list) = self.tabs.active_list_mut() {
                    let scope = list.find().scope;
                    list.focus_find(scope, &shared.settings);
                }
            }
            Pane::Sidebar => self.sidebar.take_focus(),
            Pane::List => {}
            Pane::Shell => {
                let terms = &self.tabs.active_tab().terms;
                if let Some(id) = terms.active_session().map(|s| s.widget_id()) {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
            }
        }
    }

    /// F11: full screen on or off (always with the tab bar).
    pub(super) fn toggle_full_screen(&mut self, ctx: &egui::Context) {
        let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        self.tab_only = false;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
    }

    /// Shift+F11: window → full screen with the tab bar → full screen with the current tab only → window.
    pub(super) fn cycle_full_screen(&mut self, ctx: &egui::Context) {
        let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if !full {
            self.tab_only = false;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
        } else if !self.tab_only {
            self.tab_only = true;
            self.nav.end_edit();
            self.sidebar.blur();
        } else {
            self.tab_only = false;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
    }

    /// Leaving full screen another way (window manager) also ends "current tab only".
    pub(super) fn sync_full_screen(&mut self, ctx: &egui::Context) {
        if self.tab_only && !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
            self.tab_only = false;
        }
    }
}
