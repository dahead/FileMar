//! The list's presentation, one per tab: [`ListPane`] renders the list (the painted canvas with the inline rename
//! field and the tooltips on top), takes the keyboard and registers the mouse listeners of the shown view's frame.
//! It holds the tab's [`FileList`] (the model) and the views' states ([`ViewStates`]), and routes input to the list
//! with them; the rename field moves here later.
//!
//! Calls go one way, pane → list: the list holds no handle of its pane and calls no view itself. Every call that may
//! reach a view leases the pane first and the list inside it (`self.list.update(cx, |l, cx| l.x(views, ..))`), so
//! the two `&mut` are fields of two entities and no path leases the pane twice. The pane is the door for everything
//! that may reach the views, takes the workers' results and follows the settings and is the list element's drag source
//! and drop target.

mod door;
pub(crate) use door::ShownList;
mod drop;
mod make;

use super::FileList;
use super::show::{Overlays, Tip};
use super::view_states::ViewStates;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::{self, Tooltip};
use filemar_ui_base::geom::{Rect, V2};
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{self, metrics as m};
use filemar_view::view_link::ViewEnvelope;
use gpui::{
    AnyElement, Context, DispatchPhase, Entity, Hitbox, HitboxBehavior, InteractiveElement as _, IntoElement,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, PointerMotionEvent, Render, ScrollEvent,
    StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window, canvas, div, px,
};
use std::sync::mpsc::Receiver;

pub(crate) struct ListPane {
    /// The list this pane shows.
    list: Entity<FileList>,
    /// The states of the list's views, made on first use.
    views: ViewStates,
    /// What the views' workers delivered (`filemar_view::view_link`), each addressed to its view.
    view_msgs: Receiver<ViewEnvelope>,
    /// Wakes the pane to take what the list's and the views' workers delivered; ends with the pane.
    _pump: Task<()>,
}

impl ListPane {
    /// The list this pane shows, for the calls that touch only the model (selection, compare marks, find text).
    pub(crate) fn list(&self) -> &Entity<FileList> {
        &self.list
    }

    /// The canvas element painting the list; after the shown view painted, its mouse listeners are registered.
    fn canvas(pane: Entity<ListPane>) -> impl IntoElement {
        let laid_out = pane.clone();
        canvas(
            move |bounds, window, cx| {
                // Before the view's elements: theirs lie over it.
                let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                laid_out.update(cx, |p, cx| p.with_list(cx, |l, views, cx| l.prepaint_view(views, bounds, window, cx)));
                hitbox
            },
            move |bounds, hitbox, window, cx| {
                pane.update(cx, |p, cx| {
                    let views = &mut p.views;
                    p.list.update(cx, |l, cx| l.paint(views, bounds, hitbox.clone(), window, cx));
                });
                listen(pane.downgrade(), hitbox, window);
            },
        )
        .size_full()
    }

    /// Calls the list with the views (input, worker results, settings).
    fn with_list<R>(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut FileList, &mut ViewStates, &mut Context<FileList>) -> R,
    ) -> R {
        let views = &mut self.views;
        self.list.update(cx, |l, cx| f(l, views, cx))
    }
}

impl Render for ListPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette_behind(SettingsStore::read(cx).appearance.theme, window, cx);
        let Overlays { origin, focus, tip, rename } =
            self.with_list(cx, |l, views, cx| l.overlays(views, p, window, cx));
        let root = div()
            .id("file_list")
            .key_context(crate::widgets::KeyContext::FileList.as_str())
            .track_focus(&focus)
            .on_key_down(cx.listener(|pane, e, window, cx| pane.with_list(cx, |l, v, cx| l.key_down(v, e, window, cx))))
            .on_key_up(cx.listener(|pane, e, window, cx| pane.with_list(cx, |l, v, cx| l.key_up(v, e, window, cx))))
            .on_modifiers_changed(
                cx.listener(|pane, e, window, cx| pane.with_list(cx, |l, v, cx| l.modifiers_changed(v, e, window, cx))),
            )
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(p.pane_ground())
            .text_color(p.text)
            .text_size(px(m::FONT_BODY))
            .child(Self::canvas(cx.entity()));
        let mut root = self.drag_and_drop(root, cx);
        match tip {
            Some(Tip::View(tip)) => {
                root = root.child(overlay(tip.rect, origin).id(tip.id).tooltip(Tooltip::text(tip.text)));
            }
            Some(Tip::Name { rect, item, text }) => {
                root = root.child(overlay(rect, origin).id(("name_tip", item)).tooltip(Tooltip::text(text)));
            }
            None => {}
        }
        if let Some((rect, input, problem)) = rename {
            let field: AnyElement =
                widgets::text_field(&input, p, window, cx).px(px(RENAME_PAD)).size_full().into_any_element();
            // A press on the field or its frame is the rename's: the list under it neither ends the rename nor
            // takes the keyboard.
            let line = p.look.sizes().item_line;
            let field =
                overlay(rect, origin).py(px(line)).on_any_mouse_down(|_, _, cx| cx.stop_propagation()).child(field);
            root = root.child(field);
            if let Some(problem) = problem {
                let tip = div()
                    .absolute()
                    .left(px(rect.left() - origin.x))
                    .top(px(rect.bottom() - origin.y + 2.0))
                    .px(px(6.0))
                    .py(px(3.0))
                    .rounded(px(p.control_radius()))
                    .border_1()
                    .dress(&p.surface(Part::Popup, State::Rest))
                    .text_size(px(m::FONT_SMALL))
                    .text_color(filemar_view::paint::ERROR)
                    .child(problem);
                root = root.child(tip);
            }
        }
        root
    }
}

/// Space between the rename field's border and its text: the name stays where the list writes it.
const RENAME_PAD: f32 = 3.0;

/// An absolutely placed box over `rect` (window coordinates) inside the list at `origin`.
fn overlay(rect: Rect, origin: V2) -> gpui::Div {
    div()
        .absolute()
        .left(px(rect.left() - origin.x))
        .top(px(rect.top() - origin.y))
        .w(px(rect.width()))
        .h(px(rect.height()))
}

/// The window-level mouse listeners of the shown view's frame, routed to the list's view mouse.
fn listen(this: WeakEntity<ListPane>, hitbox: Hitbox, window: &mut Window) {
    let (pane, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hb.is_hovered(window) {
            return;
        }
        let capture = pane.update(cx, |p, cx| p.with_list(cx, |l, v, cx| l.view_press(v, e, window, cx)));
        if capture.unwrap_or(false) {
            window.capture_pointer(hb.id);
        }
    });
    let (pane, hb) = (this.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble {
            let over = hb.is_hovered(window);
            let _ = pane.update(cx, |p, cx| p.with_list(cx, |l, v, cx| l.view_move(v, e, over, cx)));
        }
    });
    let pane = this.clone();
    window.on_mouse_event(move |e: &PointerMotionEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            let _ = pane.update(cx, |p, cx| p.with_list(cx, |l, v, cx| l.view_motion(v, e, cx)));
        }
    });
    let pane = this.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _window, cx| {
        if phase == DispatchPhase::Bubble {
            let _ = pane.update(cx, |p, cx| p.with_list(cx, |l, v, cx| l.view_release(v, e, cx)));
        }
    });
    window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
            return;
        }
        let _ = this.update(cx, |p, cx| p.with_list(cx, |l, v, cx| l.view_wheel(v, e, cx)));
        cx.stop_propagation();
    });
}
