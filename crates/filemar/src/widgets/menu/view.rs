//! Drawing of a [`PopupMenu`]: rows with check mark, icon, dot, label and shortcut, rows of choices (words on small
//! buttons, icons over their labels, color dots), separators, the open submenu beside its entry. A menu never grows taller than the window: beyond that (or its own limit) it scrolls.

use super::entry::{Check, ChoiceFace, Emphasis, ItemRole, MenuChoice, MenuEntry, MenuHint, MenuIcon};
use super::popup::{MenuEvent, MenuLook, PopupMenu};
use crate::glyphs::{Glyph, glyph};
use filemar_ui_base::color::RgbaExt as _;
use filemar_ui_base::pen;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Point, Render, Rgba, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, anchored, deferred, div, prelude::FluentBuilder as _, px,
};
use std::rc::Rc;

/// Room kept free between a menu and the window's edges.
const WINDOW_MARGIN: f32 = 8.0;
/// Side of an item's icon.
const ICON_SIZE: f32 = 16.0;

impl Render for PopupMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = filemar_ui_base::theme::chosen(cx);
        let p = filemar_ui_base::theme::palette(theme, window, cx);
        // Check mark, icon and dot columns are reserved for every row once one row uses them, so all labels start flush.
        let look = self.look();
        let columns = Columns {
            checks: look.entries.iter().any(|e| match e {
                MenuEntry::Item { check, .. } => *check != Check::None,
                MenuEntry::Submenu { checked, .. } => *checked,
                MenuEntry::Header { .. } | MenuEntry::Choices { .. } | MenuEntry::Separator => false,
            }),
            icons: look.entries.iter().any(|e| matches!(e, MenuEntry::Item { icon: Some(_), .. })),
            dots: look.entries.iter().any(|e| matches!(e, MenuEntry::Item { dot: Some(_), .. })),
        };
        let limit = window.viewport_size().height - px(2.0 * WINDOW_MARGIN);
        let mut list = div()
            .id("menu")
            .track_focus(look.focus)
            .key_context(crate::widgets::KeyContext::Menu.as_str())
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.press_outside(cx)))
            .occlude()
            .flex()
            .flex_col()
            .min_w(look.min_width)
            .p(px(4.0))
            .rounded(px(m::RADIUS_OVERLAY as f32))
            .bg(p.popup)
            .border_1()
            .border_color(mix(p.divider, p.text, 0.2))
            .shadow_lg()
            .text_color(p.text)
            .text_size(px(m::FONT_BODY))
            .on_hover(cx.listener(|this, over: &bool, _, _| this.pointer_over(*over)))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.press()))
            .max_h(look.max_height.map_or(limit, |h| h.min(limit)))
            .overflow_y_scroll()
            .track_scroll(look.scroll);
        let entries = Rc::clone(look.entries);
        for (i, entry) in entries.iter().enumerate() {
            list = list.child(row_of(&look, i, entry, columns, p, cx));
        }
        list
    }
}

/// The columns every row of a menu keeps free once one row uses them.
#[derive(Clone, Copy)]
struct Columns {
    checks: bool,
    icons: bool,
    dots: bool,
}

/// How one row is drawn.
struct RowLook {
    label: SharedString,
    /// The right column: a shortcut, a note, a submenu's arrow.
    right: Option<SharedString>,
    check: Check,
    enabled: bool,
    icon: Option<MenuIcon>,
    dot: Option<Rgba>,
    emphasis: Emphasis,
    indent: bool,
}

/// Entry `i` of the menu as a row, with the handlers that hover, choose and open submenus.
fn row_of(
    look: &MenuLook<'_>,
    i: usize,
    entry: &MenuEntry,
    columns: Columns,
    p: &Palette,
    cx: &mut Context<PopupMenu>,
) -> AnyElement {
    let hovered = look.hovered == Some(i);
    let row = |RowLook { label, right, check, enabled, icon, dot, emphasis, indent }: RowLook| {
        let current = emphasis == Emphasis::Current;
        div()
            .id(i)
            .relative()
            .flex()
            .items_center()
            .h(px(m::MENU_ITEM_HEIGHT))
            .px(px(8.0))
            .when(indent, |d| d.pl(px(8.0 + m::MENU_INDENT)))
            .gap(px(8.0))
            .rounded(px(m::RADIUS_CONTROL as f32))
            .when(current, |d| {
                d.bg(mix(p.popup, p.text, 0.05)).child(
                    div().absolute().left_0().top(px(6.0)).bottom(px(6.0)).w(px(3.0)).rounded(px(1.5)).bg(p.accent),
                )
            })
            .when(hovered && enabled, |d| d.bg(mix(p.popup, p.text, 0.08)))
            .when(!enabled, |d| d.text_color(p.text_tertiary))
            .when(columns.checks, |d| {
                let mark = match check {
                    Check::On => "✓",
                    Check::Partial => "–",
                    Check::Off | Check::None => "",
                };
                d.child(div().flex_none().w(px(14.0)).child(mark))
            })
            .when(columns.icons, |d| {
                let color = if enabled { p.text } else { p.text_tertiary };
                d.child(
                    div()
                        .flex_none()
                        .size(px(ICON_SIZE))
                        .when_some(icon, |d, icon| d.child(pen::icon(ICON_SIZE, color, move |pen| icon.paint(pen)))),
                )
            })
            .when(columns.dots, |d| {
                d.child(div().flex_none().size(px(10.0)).rounded_full().when_some(dot, |d, c| d.bg(c)))
            })
            .child(
                div()
                    .flex_1()
                    .whitespace_nowrap()
                    .map(|d| match emphasis {
                        Emphasis::Normal => d,
                        Emphasis::Default => d.font_weight(FontWeight::BOLD),
                        Emphasis::Current => d.font_weight(FontWeight::SEMIBOLD),
                    })
                    .child(label),
            )
            .children(right.map(|r| div().pl(px(24.0)).text_color(p.text_secondary).child(r)))
    };
    match entry {
        MenuEntry::Separator => div().h(px(1.0)).my(px(4.0)).mx(px(4.0)).bg(p.divider).into_any_element(),
        MenuEntry::Header { label, color } => header(label.clone(), *color, i > 0, p),
        MenuEntry::Choices { label, choices } => choices_row(look, i, label.clone(), choices, columns, p, cx),
        MenuEntry::Item { label, hint, check, role, icon, dot, middle, emphasis, tooltip, indent } => {
            let (middle, tooltip) = (middle.clone(), tooltip.clone());
            row(RowLook {
                label: label.clone(),
                right: hint.as_ref().map(MenuHint::text),
                check: *check,
                enabled: matches!(role, ItemRole::Action { enabled: true, .. }),
                icon: *icon,
                dot: *dot,
                emphasis: *emphasis,
                indent: *indent,
            })
            .on_hover(cx.listener(move |this, over: &bool, window, cx| {
                if *over {
                    this.hover(i, window, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.choose(i, window, cx)))
            // The press that opened the menu held down: its release here chooses (it is no click here).
            .on_mouse_up(MouseButton::Left, cx.listener(move |this, _, window, cx| this.release(i, window, cx)))
            .when_some(tooltip, |d, tip| d.tooltip(crate::widgets::Tooltip::text(tip)))
            .when_some(middle, |d, middle| {
                d.on_mouse_up(
                    MouseButton::Middle,
                    cx.listener(move |_, _, window, cx| {
                        cx.emit(MenuEvent::Dismissed);
                        middle(window, cx);
                    }),
                )
            })
            .into_any_element()
        }
        MenuEntry::Submenu { label, checked, .. } => {
            let sub = look.sub.filter(|(s, _)| *s == i).map(|(_, menu)| menu.clone());
            row(RowLook {
                label: label.clone(),
                right: Some("›".into()),
                check: if *checked { Check::On } else { Check::Off },
                enabled: true,
                icon: None,
                dot: None,
                emphasis: Emphasis::Normal,
                indent: false,
            })
            .relative()
            .on_hover(cx.listener(move |this, over: &bool, window, cx| {
                if *over {
                    this.hover(i, window, cx);
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| this.open_sub(i, window, cx)))
            .children(sub.map(|menu| {
                // Anchored left of this menu and pushed past its right edge; without room on the right the
                // anchor switches sides and the submenu opens to the left instead of covering this menu.
                let width = look.scroll.bounds().size.width;
                let sub = anchored().offset(gpui::point(width + px(2.0), px(0.0))).child(menu);
                div().absolute().top(px(-4.0)).left(px(-6.0)).child(deferred(sub).with_priority(2))
            }))
            .into_any_element()
        }
    }
}

/// Height of a row of icons over their labels.
const ICON_ROW_HEIGHT: f32 = 48.0;
/// Height of a word's button and diameter of a color dot's ring in a row of choices.
const WORD_HEIGHT: f32 = 22.0;
const SWATCH_SIZE: f32 = 18.0;

/// A swatch's `dot` in its ring, which shows the color in effect (`current`) or the one about to be chosen
/// (`highlighted`).
fn swatch_ring(dot: Div, highlighted: bool, current: bool, p: &Palette) -> Div {
    let ring = if highlighted {
        Some(p.accent)
    } else if current {
        Some(p.text)
    } else {
        None
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(SWATCH_SIZE))
        .rounded_full()
        .border_1()
        .border_color(ring.unwrap_or(p.popup))
        .child(dot)
}

/// Entry `i` as a row of choices after `label`: each choice highlights under the pointer or the keyboard and is
/// chosen by a click.
fn choices_row(
    look: &MenuLook<'_>,
    i: usize,
    label: Option<SharedString>,
    choices: &[MenuChoice],
    columns: Columns,
    p: &Palette,
    cx: &mut Context<PopupMenu>,
) -> AnyElement {
    let icons = choices.iter().any(|c| matches!(c.face, ChoiceFace::Icon(_)));
    let mut row = div()
        .flex()
        .items_center()
        .h(px(if icons { ICON_ROW_HEIGHT } else { m::MENU_ITEM_HEIGHT }))
        .gap(px(if icons { 2.0 } else { 4.0 }))
        .when(!icons, |d| d.pl(px(8.0)).pr(px(4.0)));
    if let Some(label) = label {
        // The label starts flush with the other rows' labels.
        row = row
            .when(columns.checks, |d| d.child(div().flex_none().w(px(18.0))))
            .when(columns.icons, |d| d.child(div().flex_none().w(px(ICON_SIZE + 4.0))))
            .when(columns.dots, |d| d.child(div().flex_none().w(px(14.0))))
            .child(div().flex_1().pr(px(12.0)).whitespace_nowrap().child(label));
    }
    for (j, choice) in choices.iter().enumerate() {
        let highlighted = look.hovered == Some(i) && look.choice == j && choice.enabled;
        let face = match choice.face {
            ChoiceFace::Word => div()
                .flex()
                .items_center()
                .h(px(WORD_HEIGHT))
                .px(px(8.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .bg(mix(p.popup, p.text, if highlighted { 0.2 } else { 0.08 }))
                .whitespace_nowrap()
                .child(choice.label.clone()),
            ChoiceFace::Icon(glyph) => {
                let color = if choice.enabled { p.text } else { p.text_tertiary };
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(3.0))
                    .h_full()
                    .px(px(6.0))
                    .rounded(px(m::RADIUS_CONTROL as f32))
                    .when(highlighted, |d| d.bg(mix(p.popup, p.text, 0.08)))
                    .text_color(color)
                    .text_size(px(m::FONT_SMALL))
                    .whitespace_nowrap()
                    .child(crate::toolbar::glyphs::icon(glyph, color, false))
                    .child(choice.label.clone())
            }
            ChoiceFace::Swatch(color) => {
                let dot = div().size(px(SWATCH_SIZE - 6.0)).rounded_full().map(|d| match color {
                    Some(c) => d.bg(c),
                    None => d.border_1().border_color(p.text_secondary),
                });
                swatch_ring(dot, highlighted, choice.current, p)
            }
            ChoiceFace::AnyColor => {
                let size = SWATCH_SIZE - 6.0;
                let dot = div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(size))
                    .rounded_full()
                    .border_1()
                    .border_color(p.text_secondary)
                    .child(glyph(Glyph::Plus, size * 0.7, p.text_secondary));
                swatch_ring(dot, highlighted, choice.current, p)
            }
        };
        let tooltip = matches!(choice.face, ChoiceFace::Swatch(_) | ChoiceFace::AnyColor).then(|| choice.label.clone());
        row = row.child(
            face.id(("menu-choice", i * 64 + j))
                .on_hover(cx.listener(move |this, over: &bool, window, cx| {
                    if *over {
                        this.hover_choice(i, j, window, cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, window, cx| this.choose_choice(i, j, window, cx)))
                // The press that opened the menu held down: its release here chooses (it is no click here).
                .on_mouse_up(MouseButton::Left, cx.listener(move |this, _, window, cx| this.release(i, window, cx)))
                .when_some(tooltip, |d, tip| d.tooltip(crate::widgets::Tooltip::text(tip))),
        );
    }
    row.into_any_element()
}

/// A header row: the label on a chip in `color` (tab groups), else in small secondary text; `gap`: space above it.
fn header(label: SharedString, color: Option<Rgba>, gap: bool, p: &Palette) -> AnyElement {
    let title = match color {
        Some(c) => {
            let text = c.text_on();
            div()
                .flex()
                .items_center()
                .h(px(m::GROUP_CHIP_HEIGHT))
                .px(px(m::GROUP_CHIP_PAD))
                .rounded_full()
                .bg(c)
                .text_color(text)
                .text_size(px(m::FONT_SMALL))
                .whitespace_nowrap()
                .child(label)
        }
        None => div().text_color(p.text_secondary).text_size(px(m::FONT_SMALL)).whitespace_nowrap().child(label),
    };
    div()
        .flex()
        .items_center()
        .h(px(m::MENU_ITEM_HEIGHT))
        .px(px(4.0))
        .when(gap, |d| d.mt(px(4.0)))
        .child(title)
        .into_any_element()
}

/// Shows `menu` at window position `at` above everything else (snapped into the window).
pub(crate) fn overlay(menu: &Entity<PopupMenu>, at: Point<Pixels>) -> impl IntoElement {
    deferred(anchored().position(at).snap_to_window_with_margin(px(WINDOW_MARGIN)).child(menu.clone())).with_priority(1)
}
