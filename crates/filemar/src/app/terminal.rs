//! Shells in the window: drawing the tab's area with the file list and its terminals (beside or below, resizable)
//! or a shell tab; the shells themselves are the workspace's.

use super::Root;
use super::part::{OwnTabs, WinCx, WindowRequest};
use super::terminal_actions::Shells;
use super::workspace;
use crate::tabs::Tabs;
use crate::terminal::area;
use crate::terminal::tab::TerminalLayout;
use crate::widgets::drag;
use filemar_core::settings::TerminalPlacement;
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, Styled as _, Window, canvas, div, prelude::FluentBuilder as _, px, relative,
};
use std::rc::Rc;

/// Ctrl+` / Ctrl+Shift+` also as the shifted character and by the key left of 1 on layouts without a backtick
/// key (German: ^ and °), while the commands keep their default shortcuts.
pub(super) fn backtick_command(e: &KeyDownEvent, cx: &gpui::App) -> Option<crate::commands::Cmd> {
    use crate::commands::{Cmd, keymap};
    use filemar_core::keys::Key;
    use filemar_ui_base::keys::Pressed;
    let m = e.keystroke.modifiers;
    if !m.control || m.alt || m.platform {
        return None;
    }
    let key = Key::of(&e.keystroke).filter(|key| key.is_left_of_one())?;
    let cmd = if m.shift || key.is_shifted_left_of_one() { Cmd::NewShellTab } else { Cmd::ToggleShell };
    keymap::keeps_default(cmd, cx).then_some(cmd)
}

/// Tab `index`'s content (the active tab or its other half): file list and terminals, or only terminals in a
/// shell tab. Its terminals' actions act on the active tab: a press in a half focuses it first.
pub(super) fn tab_area(
    tabs: &Tabs,
    index: usize,
    list: AnyElement,
    p: &'static Palette,
    wcx: &mut WinCx<'_, '_, OwnTabs>,
) -> AnyElement {
    let focused = index == tabs.strip().active() && Shells::focused_terminal(tabs, wcx.window, wcx.cx).is_some();
    let cx = &mut *wcx.cx;
    let root = cx.entity();
    let on: area::OnAction = Rc::new(move |action, window, cx| {
        root.update(cx, |root, cx| {
            root.with_part(workspace::at, window, cx, |w, wcx| w.shells().area_action(action, wcx))
        });
    });
    let hide_tip = filemar_i18n::tf!(
        "terminal.hide_shells",
        crate::commands::keymap::shortcut(crate::commands::Cmd::ToggleShell, cx)
            .map(|shortcut| shortcut.label(filemar_ui_base::keys::keyboard()))
            .unwrap_or_default()
    );
    let terms = tabs.strip().tabs()[index].terms();
    if !terms.visible() {
        return list;
    }
    let area = area::show(terms, cx, p, focused, hide_tip.into(), on);
    let dock = match terms.layout() {
        TerminalLayout::ShellTab { .. } => return area,
        TerminalLayout::Docked(dock) => dock,
    };
    let (placement, ratio, dragging) = (dock.placement, dock.share.get(), terms.dragging());
    let bounds = terms.bounds_cell();
    let min = px(m::TERMINAL_MIN_SIZE);
    let term_part = div().flex_none().overflow_hidden();
    let term_part = match placement {
        TerminalPlacement::Below => term_part.w_full().h(relative(ratio)).min_h(min),
        TerminalPlacement::Beside => term_part.h_full().w(relative(ratio)).min_w(min),
    }
    .child(area);
    let list_part = div().flex_1().overflow_hidden();
    let list_part = match placement {
        TerminalPlacement::Below => list_part.min_h(min),
        TerminalPlacement::Beside => list_part.min_w(min),
    }
    .child(list);
    let grip = px(m::SPLITTER_GRIP);
    let line = if dragging { 2.0 } else { 1.0 };
    let offset = px(-(f32::from(grip) - line) / 2.0);
    // A wider invisible grip over the line.
    let grip_area = div().id("terminal_split_grip").absolute();
    let grip_area = match placement {
        TerminalPlacement::Below => grip_area.left_0().right_0().top(offset).h(grip).cursor_row_resize(),
        TerminalPlacement::Beside => grip_area.top_0().bottom_0().left(offset).w(grip).cursor_col_resize(),
    };
    let divider = div().id("terminal_split").relative().flex_none();
    let divider = match placement {
        TerminalPlacement::Below => divider.w_full().h(px(1.0)),
        TerminalPlacement::Beside => divider.h_full().w(px(1.0)),
    }
    .bg(if dragging { p.accent } else { p.divider })
    .child(grip_area.on_mouse_down(
        MouseButton::Left,
        cx.listener(|root, _: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            root.with_part(workspace::at, window, cx, |w, wcx| {
                w.tabs.strip_mut().active_tab_mut().terms_mut().start_drag();
                wcx.request(WindowRequest::Notify);
            })
        }),
    ));
    let whole = div().size_full().flex();
    match placement {
        TerminalPlacement::Below => whole.flex_col(),
        TerminalPlacement::Beside => whole,
    }
    .child(list_part)
    .child(divider)
    .child(term_part)
    .child(canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {}).absolute().size_full())
    .when(dragging, |d| d.child(drag::tracker(cx, shells_drag_move, shells_drag_end)))
    .into_any_element()
}

/// The pointer drags the line between the list and the shells.
fn shells_drag_move(root: &mut Root, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Root>) {
    root.with_part(workspace::at, window, cx, |w, wcx| {
        if w.tabs.strip_mut().active_tab_mut().terms_mut().drag_to(at) {
            wcx.request(WindowRequest::Notify);
        }
    });
}

/// The line between the list and the shells is let go.
fn shells_drag_end(root: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    root.with_part(workspace::at, window, cx, |w, wcx| {
        w.tabs.strip_mut().active_tab_mut().terms_mut().end_drag();
        w.tabs.mark_changed();
        wcx.request(WindowRequest::Notify);
    });
}
