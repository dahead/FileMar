//! The window's previews: the preview pane right of the tab's content (Alt+P, shown while `show_preview` is set)
//! and quick look over everything (Space). Both follow the active list's focused item.

use super::Root;
use crate::commands::Cmd;
use crate::commands::key::Key;
use crate::preview::{PreviewPane, QuickLook, QuickLookEvent};
use crate::shared::Shared;
use gpui::{
    AnyElement, AppContext as _, BorrowAppContext as _, Context, Entity, IntoElement, KeyDownEvent, Subscription,
    Window,
};

pub struct Previews {
    pane: Option<Entity<PreviewPane>>,
    quick_look: Entity<QuickLook>,
    _quick_look_events: Subscription,
}

impl Previews {
    pub fn new(window: &mut Window, cx: &mut Context<Root>) -> Self {
        let quick_look = cx.new(|cx| QuickLook::new(window, cx));
        let sub = cx.subscribe_in(&quick_look, window, |root, _, event: &QuickLookEvent, window, cx| match event {
            QuickLookEvent::Close => root.close_quick_look(cx),
            QuickLookEvent::Open => {
                root.close_quick_look(cx);
                root.run_command(Cmd::Open, window, cx);
            }
        });
        Previews { pane: None, quick_look, _quick_look_events: sub }
    }
}

impl Root {
    /// Called while rendering: creates or drops the pane with the setting and hands both previews the active list's
    /// focused item (they load only when it changed).
    pub(super) fn sync_previews(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let show_pane = Shared::get(cx).settings.show_preview;
        match (&self.previews.pane, show_pane) {
            (None, true) => self.previews.pane = Some(cx.new(PreviewPane::new)),
            (Some(pane), false) => {
                pane.update(cx, |pane, _| pane.clear(window));
                self.previews.pane = None;
            }
            _ => {}
        }
        let quick_look_open = self.previews.quick_look.read(cx).is_open();
        if self.previews.pane.is_none() && !quick_look_open {
            return;
        }
        let list = self.active_list();
        let target = list.as_ref().and_then(|l| l.read(cx).current_item());
        if quick_look_open && target.is_none() {
            // The selection went away (folder changed, Esc in the list): nothing left to show.
            self.close_quick_look(cx);
        }
        if let Some(pane) = self.previews.pane.clone() {
            let target = target.clone();
            let covered = self.covers_pane(quick_look_open);
            pane.update(cx, |pane, cx| {
                pane.set_target(target, cx);
                pane.set_covered(covered, cx);
            });
        }
        self.previews.quick_look.update(cx, |q, cx| q.set_target(target, cx));
    }

    /// Something of filemar's may lie over the preview pane, where the system's native preview would stay on top:
    /// quick look, a dialog or question, a popup menu, a menu of the menu bar, the command palette.
    fn covers_pane(&self, quick_look_open: bool) -> bool {
        quick_look_open
            || self.is_modal()
            || self.menu.is_some()
            || self.menu_bar.menu.is_some()
            || self.palette.is_some()
    }

    /// The pane for the slot right of the tab's content, while it is shown.
    pub(super) fn preview_pane_element(&self) -> Option<AnyElement> {
        self.previews.pane.clone().map(IntoElement::into_any_element)
    }

    /// Quick look, over the whole window (draws nothing while closed).
    pub(super) fn quick_look_element(&self) -> AnyElement {
        self.previews.quick_look.clone().into_any_element()
    }

    pub(super) fn quick_look_open(&self, cx: &gpui::App) -> bool {
        self.previews.quick_look.read(cx).is_open()
    }

    fn close_quick_look(&mut self, cx: &mut Context<Self>) {
        self.previews.quick_look.update(cx, |q, cx| q.set_open(false, cx));
    }

    /// Space: opens quick look for the selection (without one Space does nothing; closing always works).
    fn toggle_quick_look(&mut self, cx: &mut Context<Self>) {
        let selected = self.active_list().is_some_and(|l| l.read(cx).has_selection());
        let open = !self.quick_look_open(cx) && selected;
        self.previews.quick_look.update(cx, |q, cx| q.set_open(open, cx));
    }

    /// Esc closes quick look before the list sees it (capture phase; the list keeps the keyboard).
    pub(super) fn quick_look_key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let m = e.keystroke.modifiers;
        if Key::of(&e.keystroke) == Some(Key::Escape) && !m.modified() && self.quick_look_open(cx) {
            self.close_quick_look(cx);
            cx.stop_propagation();
        }
    }

    /// Whether a preview command can run now (`None` for other commands): quick look needs a selection to open.
    pub fn preview_command_enabled(&self, cmd: Cmd, cx: &gpui::App) -> Option<bool> {
        match cmd {
            Cmd::QuickLook => {
                let selected = self.active_list().is_some_and(|l| l.read(cx).has_selection());
                Some(selected || self.quick_look_open(cx))
            }
            _ => None,
        }
    }

    /// Check marks of the preview commands (`None` for other commands).
    pub fn preview_command_checked(&self, cmd: Cmd, cx: &gpui::App) -> Option<bool> {
        match cmd {
            Cmd::QuickLook => Some(self.quick_look_open(cx)),
            Cmd::PreviewPane => Some(Shared::get(cx).settings.show_preview),
            _ => None,
        }
    }

    /// The preview commands; false for other commands.
    pub(super) fn run_preview_command(&mut self, cmd: Cmd, cx: &mut Context<Self>) -> bool {
        match cmd {
            Cmd::QuickLook => self.toggle_quick_look(cx),
            Cmd::PreviewPane => cx.update_global::<Shared, _>(|s, cx| {
                s.settings.show_preview = !s.settings.show_preview;
                s.save_settings(cx);
            }),
            _ => return false,
        }
        cx.notify();
        true
    }
}
