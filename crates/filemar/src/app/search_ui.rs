//! The search UI as one part of the window: the navigation bar's search box, the command bar's filter field and the
//! quick filter chips (`crate::find::FindUi`, which the part wraps). Both fields edit the active tab's list. The part
//! owns the commands Filter, Search subfolders and Search contents, and the two fields' events; the fields and chips
//! are drawn by the part for the bars that show them.

use super::Root;
use super::navigator;
use super::part::{CommandTarget, WinCx, WinRead, WindowRequest};
use super::search_ui;
use crate::commands::Cmd;
use crate::find::FindUi;
use crate::list::Scope;
use crate::widgets::{ForwardedKey, InputEvent};
use filemar_core::step::Step;
use filemar_core::toolbar::ToolbarGroup;
use gpui::{App, Context, Window};
use std::ops::{Deref, DerefMut};

pub(super) struct SearchUi {
    ui: FindUi,
}

impl Deref for SearchUi {
    type Target = FindUi;
    fn deref(&self) -> &FindUi {
        &self.ui
    }
}

impl DerefMut for SearchUi {
    fn deref_mut(&mut self) -> &mut FindUi {
        &mut self.ui
    }
}

impl SearchUi {
    /// The part with its two text fields, whose events come back through [`Root::with_part`].
    pub(super) fn new(window: &mut Window, cx: &mut Context<Root>) -> Self {
        let ui = FindUi::new(
            window,
            cx,
            |root, e, window, cx| root.with_part(search_ui::at, window, cx, |s, wcx| s.search_event(e, wcx)),
            |root, e, window, cx| root.with_part(search_ui::at, window, cx, |s, wcx| s.filter_event(e, wcx)),
        );
        SearchUi { ui }
    }

    /// Ctrl+F / Ctrl+Shift+F / Ctrl+Shift+I and the scope menu: the box gets the keyboard with `scope`.
    pub(super) fn focus_search(&mut self, scope: Scope, wcx: &mut WinCx<'_, '_>) {
        let Some(pane) = wcx.read.active_pane() else { return };
        if !wcx.read.bar_mode().tool_bars() {
            return;
        }
        // The tab's bar acts on the tab's list.
        pane.update(wcx.cx, |p, cx| {
            p.focus_find(scope, cx);
            p.list().update(cx, |l, _| l.take_find_focus());
        });
        wcx.later(navigator::at, move |n, _| n.bar.end_edit());
        self.ui.select_search_box(wcx.window, wcx.cx);
        wcx.request(WindowRequest::Notify);
    }

    /// Ctrl+F and the filter button: the field gets the keyboard; without the command bar the search box does, in the
    /// scope "This folder". A running search stays until the first keystroke turns it into a filter.
    pub(super) fn focus_filter(&mut self, wcx: &mut WinCx<'_, '_>) {
        if !wcx.read.toolbar_group_shown(ToolbarGroup::Filter, wcx.cx) {
            self.focus_search(Scope::Folder, wcx);
            return;
        }
        if wcx.read.active_list().is_none() {
            return;
        }
        // The command bar acts on the tab's list.
        wcx.later(navigator::at, move |n, _| n.bar.end_edit());
        self.ui.select_filter_field(wcx.window, wcx.cx);
        wcx.request(WindowRequest::Notify);
    }

    /// The search box: typing filters or searches, Enter searches at once, Esc clears (or leaves the box when there is
    /// nothing to clear), Down gives the list the keyboard, Tab and Shift+Tab go on to the next and previous pane.
    fn search_event(&mut self, e: &InputEvent, wcx: &mut WinCx<'_, '_>) {
        let (Some(list), Some(pane)) = (wcx.read.active_list(), wcx.read.active_pane()) else { return };
        match e {
            InputEvent::Changed => {
                let text = self.ui.search_text(wcx.cx);
                pane.update(wcx.cx, |p, cx| p.set_find_text(&text, cx));
            }
            InputEvent::Submit => pane.update(wcx.cx, |p, cx| p.submit_find(cx)),
            InputEvent::Cancel => {
                let l = list.read(wcx.cx);
                if l.find().is_active() || l.search_scope().is_some() {
                    pane.update(wcx.cx, |p, cx| p.clear_find(cx));
                } else {
                    wcx.request(WindowRequest::FocusList);
                }
            }
            InputEvent::Key(ForwardedKey::Down) => list.update(wcx.cx, |l, cx| l.focus_items(wcx.window, cx)),
            // Tab leaves the field for the next pane, as it leaves the address bar.
            InputEvent::Key(ForwardedKey::Tab) => wcx.request(WindowRequest::CycleFocus(Step::Next)),
            InputEvent::BackTab => wcx.request(WindowRequest::CycleFocus(Step::Previous)),
            InputEvent::Key(_) | InputEvent::Paste | InputEvent::Blur => {}
        }
        wcx.request(WindowRequest::Notify);
    }

    /// The filter field: typing filters the folder, Esc clears (or leaves the field when empty), Enter and Down give the
    /// list the keyboard, Tab and Shift+Tab go on to the next and previous pane.
    fn filter_event(&mut self, e: &InputEvent, wcx: &mut WinCx<'_, '_>) {
        let (Some(list), Some(pane)) = (wcx.read.active_list(), wcx.read.active_pane()) else { return };
        match e {
            InputEvent::Changed => {
                let text = self.ui.filter_text(wcx.cx);
                pane.update(wcx.cx, |p, cx| {
                    if p.list().read(cx).find().scope() != Scope::Folder {
                        p.set_find_scope(Scope::Folder, cx);
                    }
                    p.set_find_text(&text, cx);
                });
            }
            InputEvent::Cancel if !self.ui.filter_text(wcx.cx).is_empty() => {
                pane.update(wcx.cx, |p, cx| p.set_find_text("", cx));
            }
            InputEvent::Cancel => wcx.request(WindowRequest::FocusList),
            InputEvent::Submit | InputEvent::Key(ForwardedKey::Down) => {
                list.update(wcx.cx, |l, cx| l.focus_items(wcx.window, cx))
            }
            // Tab leaves the field for the next pane, as it leaves the address bar.
            InputEvent::Key(ForwardedKey::Tab) => wcx.request(WindowRequest::CycleFocus(Step::Next)),
            InputEvent::BackTab => wcx.request(WindowRequest::CycleFocus(Step::Previous)),
            InputEvent::Key(_) | InputEvent::Paste | InputEvent::Blur => {}
        }
        wcx.request(WindowRequest::Notify);
    }
}

impl CommandTarget for SearchUi {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        match cmd {
            Cmd::Filter => self.focus_filter(wcx),
            _ => {
                if let Some(scope) = Scope::of(cmd) {
                    self.focus_search(scope, wcx);
                }
            }
        }
    }

    fn enabled(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }

    fn checked(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }
}

pub(super) use super::actions::search_at as at;
