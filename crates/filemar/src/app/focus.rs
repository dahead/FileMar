//! Keyboard focus between the panes (F6 / Shift+F6 like Explorer, Tab / Shift+Tab as well): address bar →
//! filter → navigation pane → file list (the left half of a split view) → the right half → shell, skipping what is not
//! shown.

use super::Root;
use crate::shared::Shared;
use gpui::{Context, Window};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pane {
    Address,
    Filter,
    Sidebar,
    List,
    Second,
    Shell,
}

const ORDER: [Pane; 6] = [Pane::Address, Pane::Filter, Pane::Sidebar, Pane::List, Pane::Second, Pane::Shell];

impl Root {
    fn current_pane(&self, window: &Window, cx: &gpui::App) -> Pane {
        if self.chrome.nav.editing() {
            Pane::Address
        } else if self.find.search_focused(window, cx) || self.find.filter_focused(window, cx) {
            Pane::Filter
        } else if self.chrome.sidebar_focus().is_focused(window) {
            Pane::Sidebar
        } else if self.focused_terminal(window, cx).is_some() {
            Pane::Shell
        } else if self.tabs.splits().is_right(self.tabs.strip().tabs(), self.tabs.strip().active()) {
            Pane::Second
        } else {
            Pane::List
        }
    }

    fn pane_available(&self, pane: Pane, cx: &gpui::App) -> bool {
        let tab = self.tabs.strip().active_tab();
        let tab_only = self.chrome.tab_only();
        match pane {
            Pane::Address => !tab_only,
            Pane::Filter => !tab_only && tab.content().list().is_some(),
            Pane::Sidebar => !tab_only && Shared::get(cx).settings().show_sidebar,
            Pane::List => tab.content().list().is_some() || self.tabs.other_half().is_some(),
            Pane::Second => self.tabs.other_half().is_some(),
            Pane::Shell => tab.terms().visible() && tab.terms().active_session().is_some(),
        }
    }

    /// An inline rename is open in one of the lists (Tab stays there).
    pub(super) fn renaming(&self, cx: &gpui::App) -> bool {
        self.shown_lists().any(|l| l.read(cx).is_renaming())
    }

    /// Moves the keyboard focus to the next (`forward`) or previous shown pane.
    pub(super) fn cycle_focus(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.current_pane(window, cx);
        let at = ORDER.iter().position(|p| *p == current).unwrap_or(3);
        let n = ORDER.len();
        let next = (1..n)
            .map(|step| ORDER[if forward { (at + step) % n } else { (at + n - step) % n }])
            .find(|p| self.pane_available(*p, cx));
        let Some(next) = next else { return };
        // Leave the current pane: no text field, shell or sidebar keeps the keyboard.
        self.chrome.nav.end_edit();
        self.chrome.sidebar.set_focus(None);
        let halves = self.tabs.splits().pair_of(self.tabs.strip().tabs(), self.tabs.strip().active());
        match next {
            Pane::Address => self.begin_address_edit(window, cx),
            Pane::Filter => {
                if let Some(list) = self.tabs.strip().active_tab().content().list() {
                    let scope = list.read(cx).find().scope();
                    self.focus_search(scope, window, cx);
                }
            }
            Pane::Sidebar => self.chrome.focus_sidebar(window, cx),
            Pane::List => match halves {
                Some((left, _)) => self.focus_half(left, window, cx),
                None => self.focus_list(window, cx),
            },
            Pane::Second => {
                if let Some((_, right)) = halves {
                    self.focus_half(right, window, cx);
                }
                self.focus_list(window, cx);
            }
            Pane::Shell => {
                let session = self.tabs.strip().active_tab().terms().active_session().cloned();
                self.focus_session(session.as_ref(), window, cx);
            }
        }
        cx.notify();
    }
}
