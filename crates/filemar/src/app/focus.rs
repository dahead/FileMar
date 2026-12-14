//! Keyboard focus between the panes (F6 / Shift+F6 like Explorer, Tab / Shift+Tab as well): address bar →
//! filter → command bar → navigation pane → file list (the left half of a split view) → the right half → preview
//! pane → shell, skipping what is not shown. Esc in the command bar or the preview pane gives the keyboard back to
//! the list.

use super::Root;
use super::menus;
use super::nav_pane;
use super::navigator;
use super::navigator::Navigator;
use super::search_ui;
use super::terminal_actions::Shells;
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::tabs::Half;
use filemar_core::step::Step;
use gpui::{Context, Window};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pane {
    Address,
    Filter,
    CommandBar,
    Sidebar,
    List,
    Second,
    Preview,
    Shell,
}

const ORDER: [Pane; 8] = [
    Pane::Address,
    Pane::Filter,
    Pane::CommandBar,
    Pane::Sidebar,
    Pane::List,
    Pane::Second,
    Pane::Preview,
    Pane::Shell,
];

impl Root {
    /// Moves the keyboard focus to the next or previous shown pane.
    pub(super) fn cycle_focus(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let current = current_pane(self, window, cx);
        let at = ORDER.iter().position(|p| *p == current).expect("every pane is in the order");
        let n = ORDER.len();
        let next = std::iter::successors(Some(at), |&i| Some(step.wrapping(i, n)))
            .skip(1)
            .take(n - 1)
            .map(|i| ORDER[i])
            .find(|p| self.pane_available(*p, cx));
        let Some(next) = next else { return };
        // Leave the current pane: no text field, shell or sidebar keeps the keyboard.
        self.navigator.bar.end_edit();
        self.with_part(nav_pane::at, window, cx, |p, _| p.sidebar.set_focus(None));
        let halves = self
            .workspace
            .tabs
            .splits()
            .pair_of(self.workspace.tabs.strip().tabs(), self.workspace.tabs.strip().active());
        match next {
            Pane::Address => self.with_part(navigator::at, window, cx, Navigator::begin_edit),
            Pane::Filter => {
                if let Some(list) = self.workspace.tabs.strip().active_tab().content().list() {
                    let scope = list.read(cx).find().scope();
                    self.with_part(search_ui::at, window, cx, |s, wcx| s.focus_search(scope, wcx));
                }
            }
            Pane::CommandBar => self.with_part(menus::at, window, cx, |m, wcx| m.tools_mut().enter(wcx.window, wcx.cx)),
            Pane::Sidebar => self
                .with_part(nav_pane::at, window, cx, |p, wcx| p.focus_sidebar(wcx.read.tab_only(), wcx.window, wcx.cx)),
            Pane::List => match halves {
                Some((left, _)) => self.with_part(workspace::at, window, cx, |w, wcx| w.focus_half(left, wcx)),
                None => self.focus_list(window, cx),
            },
            Pane::Second => {
                if let Some((_, right)) = halves {
                    self.with_part(workspace::at, window, cx, |w, wcx| w.focus_half(right, wcx));
                }
                self.focus_list(window, cx);
            }
            Pane::Preview => self.panes.preview().focus_pane(window, cx),
            Pane::Shell => {
                if let Some(s) = self.workspace.tabs.strip().active_tab().terms().active_session() {
                    let focus = s.read(cx).focus_handle().clone();
                    window.focus(&focus, cx);
                }
            }
        }
        cx.notify();
    }
}

/// The pane that has the keyboard.
fn current_pane(root: &Root, window: &Window, cx: &gpui::App) -> Pane {
    let (search, tabs) = (root.actions.search(), &root.workspace.tabs);
    if root.navigator.bar.editing() {
        Pane::Address
    } else if search.search_focused(window, cx) || search.filter_focused(window, cx) {
        Pane::Filter
    } else if root.bars.menus().tools().focus_handle().is_focused(window) {
        Pane::CommandBar
    } else if root.panes.pane().sidebar_focus().is_focused(window) {
        Pane::Sidebar
    } else if root.panes.preview().pane_focused(window, cx) {
        Pane::Preview
    } else if Shells::focused_terminal(tabs, window, cx).is_some() {
        Pane::Shell
    } else if tabs.splits().half_of(tabs.strip().tabs(), tabs.strip().active()) == Some(Half::Right) {
        Pane::Second
    } else {
        Pane::List
    }
}

impl Root {
    /// Whether `pane` is shown and can take the keyboard.
    fn pane_available(&self, pane: Pane, cx: &gpui::App) -> bool {
        let tabs = &self.workspace.tabs;
        // Full screen with the current tab only.
        let tab_only = self.bars.frame().tab_only();
        let tab = tabs.strip().active_tab();
        match pane {
            Pane::Address => !tab_only,
            Pane::Filter => !tab_only && tab.content().list().is_some(),
            Pane::CommandBar => {
                self.win_read().command_bar_shown(cx) && !super::toolbar_groups::stops(&[], cx).is_empty()
            }
            Pane::Sidebar => !tab_only && SettingsStore::read(cx).layout.show_sidebar,
            Pane::List => tab.content().list().is_some() || tabs.other_half().is_some(),
            Pane::Second => tabs.other_half().is_some(),
            Pane::Preview => !tab_only && SettingsStore::read(cx).layout.show_preview,
            Pane::Shell => tab.terms().visible() && tab.terms().active_session().is_some(),
        }
    }
}
