//! The menus part of `FILEMAR_BENCH_ONLY=keyboard`: F10 gives the menu bar the keyboard, Left / Right move along
//! the titles and between open menus, Down opens one; Right opens a submenu and Left closes only that; Esc closes
//! the menu and keeps its title highlighted, a second Esc leaves the bar; Alt with a click does not toggle the bar;
//! a menu taller than the window scrolls with its highlight.

use super::super::check::{Env, Flow, StepFn, act, frames, step};
use super::keyboard::State;
use crate::app::BarState;
use crate::widgets::menu::MenuEntry;
use gpui::{Modifiers, ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput, point, px};

/// Entries of the tall menu (taller than any window).
const TALL: usize = 200;
/// Presses of Down per bar menu while looking for a submenu.
const DOWNS_PER_MENU: usize = 30;

fn bar(e: &mut Env) -> BarState {
    e.read(|r, _| Some(r.bench_menu_bar())).unwrap_or((false, None, None))
}

fn open_menu(e: &mut Env) -> Option<&'static str> {
    bar(e).2.map(|(title, _)| title)
}

fn modifiers(alt: bool) -> PlatformInput {
    let modifiers = Modifiers { alt, ..Modifiers::default() };
    PlatformInput::ModifiersChanged(ModifiersChangedEvent { modifiers, capslock: Default::default() })
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        act(|s: &mut State, e| {
            s.titles.clear();
            e.root(|r, window, cx| r.focus_list(window, cx));
        }),
        frames(1),
        act(|_, e| e.press("f10")),
        frames(1),
        act(|s: &mut State, e| {
            let (shown, keyboard, _) = bar(e);
            e.check("F10 gives the menu bar the keyboard", shown && keyboard.is_some(), format!("{keyboard:?}"));
            s.titles.extend(keyboard);
            e.press("right");
        }),
        frames(1),
        act(|s: &mut State, e| {
            let keyboard = bar(e).1;
            let moved = keyboard.is_some() && keyboard != s.titles.first().copied();
            e.check("Right moves to the next title", moved, format!("{keyboard:?}"));
            s.titles.extend(keyboard);
            e.press("down");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let open = open_menu(e);
            let highlighted = bar(e).2.and_then(|(_, menu)| menu.read(e.cx).bench_state().0);
            let ok = open == s.titles.get(1).copied() && highlighted.is_some();
            e.check("Down opens that menu with its first entry highlighted", ok, format!("{open:?} {highlighted:?}"));
            e.press("right");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let open = open_menu(e);
            e.check(
                "Right in an open menu opens the next menu",
                open.is_some() && open != s.titles.get(1).copied(),
                format!("{open:?}"),
            );
            e.press("left");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let open = open_menu(e);
            e.check("Left goes back to the menu before", open == s.titles.get(1).copied(), format!("{open:?}"));
            s.tries = 0;
        }),
        // Look for an entry with a submenu, menu by menu.
        step(|s: &mut State, e: &mut Env| {
            let menu = bar(e).2.map(|(_, menu)| menu);
            if menu.as_ref().is_some_and(|m| m.read(e.cx).bench_on_submenu()) {
                // At once: a pointer resting over the menu must not move the highlight in between.
                e.press("right");
                return Flow::Next;
            }
            s.tries += 1;
            if s.tries > 10 * DOWNS_PER_MENU {
                e.check("A menu of the bar has a submenu", false, "");
                return Flow::Next;
            }
            e.press(if s.tries.is_multiple_of(DOWNS_PER_MENU) { "right" } else { "down" });
            Flow::Wait
        }),
        frames(2),
        act(|_, e| {
            // The submenu has the keyboard: a second menu on the focus path. (Its first entry that can be chosen is
            // highlighted; all of them may be disabled, e.g. "Paste special" with nothing to paste.)
            let open = bar(e).2.and_then(|(_, menu)| menu.read(e.cx).bench_state().1).is_some();
            let contexts = e.focus_contexts();
            let keyboard = contexts.matches("Menu").count() >= 2;
            e.check("Right opens the submenu and gives it the keyboard", open && keyboard, contexts);
            e.press("left");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let menu = bar(e).2.map(|(_, menu)| menu);
            let sub = menu.as_ref().and_then(|m| m.read(e.cx).bench_state().1);
            let detail = format!("menu open: {}, submenu open: {}", menu.is_some(), sub.is_some());
            e.check("Left closes only the submenu", menu.is_some() && sub.is_none(), detail);
            s.titles.extend(open_menu(e));
            e.press("escape");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let (_, keyboard, open) = bar(e);
            let kept = open.is_none() && keyboard.is_some() && keyboard == s.titles.last().copied();
            e.check("Esc closes the bar's menu and keeps its title highlighted", kept, format!("{keyboard:?}"));
            e.press("escape");
        }),
        frames(2),
        act(|s: &mut State, e| {
            let (shown, keyboard, open) = bar(e);
            e.check("A second Esc leaves the menu bar", open.is_none() && keyboard.is_none(), "");
            // Alt held during a click: not "Alt alone".
            s.bar_shown = shown;
            let (w, h) = e.viewport();
            let position = point(px(w / 2.0), px(h / 2.0));
            e.input(modifiers(true));
            let alt = Modifiers { alt: true, ..Modifiers::default() };
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position,
                modifiers: alt,
                click_count: 1,
                first_mouse: false,
            };
            e.input(PlatformInput::MouseDown(down));
            let up = MouseUpEvent { button: MouseButton::Left, position, modifiers: alt, click_count: 1 };
            e.input(PlatformInput::MouseUp(up));
            e.input(modifiers(false));
        }),
        frames(2),
        act(|s: &mut State, e| {
            let (shown, keyboard, _) = bar(e);
            e.check("Alt with a click does not toggle the menu bar", shown == s.bar_shown && keyboard.is_none(), "");
            let entries = (1..=TALL).map(|i| MenuEntry::item(format!("Entry {i}"), |_, _| {})).collect();
            e.root(|r, window, cx| r.open_menu(entries, point(px(40.0), px(40.0)), window, cx));
        }),
        frames(2),
        act(|_, e| e.press("up")),
        frames(3),
        act(|_, e| {
            let (_, height) = e.viewport();
            let menu = e.read(|r, _| r.bench_popup());
            let state = menu.map(|m| (m.read(e.cx).bench_state().0, m.read(e.cx).bench_scroll()));
            let fits = state.is_some_and(|(_, (_, shown))| shown > 0.0 && shown <= height);
            let follows = state.is_some_and(|(hovered, (offset, _))| hovered == Some(TALL - 1) && offset > 0.0);
            e.check("A menu taller than the window fits into it", fits, format!("{state:?}, window {height} px"));
            e.check("Up from the top scrolls to the highlighted last entry", follows, "");
            e.press("escape");
        }),
        frames(2),
    ]
}
