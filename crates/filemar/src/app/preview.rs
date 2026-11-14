//! The window's previews: the preview pane right of the tab's content (Alt+P, shown while `show_preview` is set)
//! and quick look over everything (Space). Both follow the active list's focused item – unless a plugin asked one
//! of them to show a file (API 0.5 `show_preview`): that one stays until the user moves the focus in the list (or
//! closes quick look).

use super::Root;
use crate::commands::Cmd;
use crate::preview::{PreviewPane, QuickLook, QuickLookEvent};
use crate::shared::Shared;
use gpui::{
    AnyElement, AppContext as _, BorrowAppContext as _, Context, Entity, EntityId, IntoElement, KeyDownEvent,
    Subscription, Window,
};
use std::path::PathBuf;

pub struct Previews {
    pane: Option<Entity<PreviewPane>>,
    quick_look: Entity<QuickLook>,
    _quick_look_events: Subscription,
    pinned: Option<Pinned>,
}

/// A file a plugin asked a preview to show.
struct Pinned {
    /// Path and whether it is a folder.
    target: (PathBuf, bool),
    /// Quick look, else the pane.
    quick_look: bool,
    /// The active list and its selection (version and focused item) when it was asked: a change ends it.
    list: Option<ListKey>,
}

type ListKey = (EntityId, u64, Option<u32>);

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
        Previews { pane: None, quick_look, _quick_look_events: sub, pinned: None }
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
        let key = self.list_key(cx);
        if let Some(p) = &self.previews.pinned
            && (p.list != key || (p.quick_look && !quick_look_open))
        {
            self.previews.pinned = None;
        }
        if self.previews.pane.is_none() && !quick_look_open {
            return;
        }
        let list = self.active_list();
        let target = list.as_ref().and_then(|l| l.read(cx).current_item());
        let pinned = |quick_look: bool, root: &Self| {
            root.previews.pinned.as_ref().filter(|p| p.quick_look == quick_look).map(|p| p.target.clone())
        };
        let look_target = pinned(true, self).or_else(|| target.clone());
        if quick_look_open && look_target.is_none() {
            // The selection went away (folder changed, Esc in the list): nothing left to show.
            self.close_quick_look(cx);
        }
        if let Some(pane) = self.previews.pane.clone() {
            let target = pinned(false, self).or(target);
            let covered = self.covers_pane(quick_look_open);
            let root = cx.weak_entity();
            let pages = self.preview_surface_pages(window, cx).map(|(titles, picked, view)| crate::preview::Pages {
                titles,
                picked,
                view,
                pick: std::rc::Rc::new(move |index, cx| {
                    let _ = root.update(cx, |root, cx| root.pick_preview_page(index, cx));
                }),
            });
            pane.update(cx, |pane, cx| {
                pane.set_target(target, cx);
                pane.set_covered(covered, cx);
                pane.set_pages(pages, cx);
            });
        }
        self.previews.quick_look.update(cx, |q, cx| q.set_target(look_target, cx));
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

    /// What ends a plugin's preview: the active list and its selection.
    fn list_key(&self, cx: &gpui::App) -> Option<ListKey> {
        let list = self.active_list()?;
        let (version, focused, _) = list.read(cx).selection_key();
        Some((list.entity_id(), version, focused))
    }

    /// A plugin shows `target` (path, folder) in quick look or in the preview pane (shown if it is hidden).
    pub fn plugin_preview(&mut self, target: (PathBuf, bool), quick_look: bool, cx: &mut Context<Self>) {
        let list = self.list_key(cx);
        self.previews.pinned = Some(Pinned { target, quick_look, list });
        if quick_look {
            self.previews.quick_look.update(cx, |q, cx| q.set_open(true, cx));
        } else if !Shared::get(cx).settings.show_preview {
            cx.update_global::<Shared, _>(|s, _| {
                s.settings.show_preview = true;
                s.save_settings();
            });
        }
        cx.notify();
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
        if e.keystroke.key == "escape" && !m.modified() && self.quick_look_open(cx) {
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
            Cmd::PreviewPane => cx.update_global::<Shared, _>(|s, _| {
                s.settings.show_preview = !s.settings.show_preview;
                s.save_settings();
            }),
            _ => return false,
        }
        cx.notify();
        true
    }
}
