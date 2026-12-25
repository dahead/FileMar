//! Drawing of a [`PopupMenu`]: rows with check mark, icon, dot, label and hint, rows of choices (words on small
//! buttons, icons over their labels, color dots), headers, separators, and the open submenu beside its entry. A menu
//! never grows taller than the window's free area: beyond that, or its own limit, it scrolls.

use super::KEY_CONTEXT;
use super::entry::{
    Check, Chip, ChoiceFace, Emphasis, MenuChoice, MenuEntry, MenuHint, MenuIcon, MenuItem,
};
use super::host::{MenuColors, MenuHost, MenuMarks, MenuMetrics, host};
use super::popup::{OpenSubmenu, PopupMenu};
use gpui::{
    AnyElement, App, Bounds, BoxShadow, Context, Div, FontWeight, Half as _, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, PathBuilder, Pixels,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, fill,
    point, prelude::FluentBuilder as _, px, size,
};
use gpui_popup::{Align, Beside, Placement, PopupArea, Side};
use std::rc::Rc;

/// Room between the menu's border and its rows.
const PADDING: Pixels = px(4.);
/// The width of the menu's border.
const BORDER: Pixels = px(1.);
/// Room at either end of a row, and between its columns.
const ROW_INSET: Pixels = px(8.);
/// The width of the check column.
const CHECK_WIDTH: Pixels = px(14.);
/// The side of an item's colored dot.
const DOT_SIZE: Pixels = px(10.);
/// Room between the label and the hint.
const HINT_GAP: Pixels = px(24.);
/// Room between a menu and its submenu.
const SUBMENU_GAP: Pixels = px(1.);
/// The accent bar of the current item: its width and how far it stays off the row's top and bottom.
const CURRENT_BAR_WIDTH: Pixels = px(3.);
const CURRENT_BAR_INSET: Pixels = px(6.);
/// The height of a row of icons over their labels.
const ICON_ROW_HEIGHT: Pixels = px(48.);
/// The height of a word's button, and the diameter of a color dot's ring, in a row of choices.
const WORD_HEIGHT: Pixels = px(22.);
const SWATCH_SIZE: Pixels = px(18.);
/// Room between a color dot and its ring.
const SWATCH_RING_GAP: Pixels = px(3.);
/// The height of a header's chip and the room beside its label.
const CHIP_HEIGHT: Pixels = px(22.);
const CHIP_PADDING: Pixels = px(9.);
/// The submenu arrow in the hint column: its box, and the width of its line.
const SUBMENU_ARROW: gpui::Size<Pixels> = gpui::Size {
    width: px(5.),
    height: px(9.),
};
const SUBMENU_ARROW_LINE: Pixels = px(1.2);
/// Width of a submenu's solid arrow.
const SOLID_ARROW_COLUMNS: Pixels = px(5.);

/// What stands at the end of a row.
enum RowEnd {
    /// A shortcut or a note.
    Hint(SharedString),
    /// The row opens a submenu.
    Arrow,
}

/// What every row of one menu is drawn with.
struct Look<'a> {
    colors: MenuColors,
    metrics: MenuMetrics,
    host: &'a dyn MenuHost,
    word: WordShadows,
    columns: Columns,
}

/// The shadows of a word's button.
struct WordShadows {
    rest: Vec<BoxShadow>,
    highlighted: Vec<BoxShadow>,
}

impl Look<'_> {
    /// How much farther than usual a row reaches to each side: its text stays off the menu's border as before.
    fn beside(&self) -> Pixels {
        PADDING - self.metrics.row_margin
    }
}

/// The columns every row of a menu keeps free once one row uses them, so all labels start flush.
#[derive(Clone, Copy)]
struct Columns {
    checks: bool,
    icons: bool,
    dots: bool,
}

impl Columns {
    fn of(entries: &[MenuEntry]) -> Columns {
        let item = |wanted: fn(&MenuItem) -> bool| {
            entries
                .iter()
                .any(|e| matches!(e, MenuEntry::Item(item) if wanted(item)))
        };
        Columns {
            checks: item(|item| item.check.is_some())
                || entries
                    .iter()
                    .any(|e| matches!(e, MenuEntry::Submenu(submenu) if submenu.checked)),
            icons: item(|item| item.icon.is_some()),
            dots: item(|item| item.dot.is_some()),
        }
    }
}

impl Render for PopupMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let host = host(cx);
        let look = Look {
            colors: host.colors(window, cx),
            metrics: host.metrics(window, cx),
            host: host.as_ref(),
            word: WordShadows {
                rest: host.button_shadows(false, window, cx),
                highlighted: host.button_shadows(true, window, cx),
            },
            columns: Columns::of(&self.entries),
        };
        let limit = PopupArea::of(window).height();
        let entries = Rc::clone(&self.entries);
        let rows: Vec<AnyElement> = entries
            .iter()
            .enumerate()
            .map(|(i, entry)| self.row(i, entry, &look, cx))
            .collect();
        div()
            .id("menu")
            .track_focus(&self.focus)
            .key_context(KEY_CONTEXT)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.press_outside(cx)))
            .occlude()
            .flex()
            .flex_col()
            .min_w(self.min_width.unwrap_or(look.metrics.min_width))
            .py(PADDING)
            .px(look.metrics.row_margin)
            .rounded(look.metrics.radius)
            .bg(look.colors.surface)
            .border(BORDER)
            .border_color(look.colors.border)
            .map(|menu| match host.shadows(window, cx) {
                Some(shadows) => menu.shadow(shadows),
                None => menu.shadow_lg(),
            })
            .text_color(look.colors.text)
            .text_size(look.metrics.text_size)
            .on_hover(cx.listener(|this, over: &bool, _, _| this.pointer_over(*over)))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.press()))
            .max_h(self.max_height.map_or(limit, |h| h.min(limit)))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(rows)
    }
}

impl PopupMenu {
    /// Entry `i` as a row, with the handlers that hover, choose and open submenus.
    fn row(
        &self,
        i: usize,
        entry: &MenuEntry,
        look: &Look<'_>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match entry {
            MenuEntry::Separator => div()
                .h(BORDER)
                .my(PADDING)
                .mx(look.metrics.divider_margin - look.metrics.row_margin)
                .bg(look.colors.divider)
                .when_some(look.colors.divider_light, |line, light| {
                    line.shadow(vec![BoxShadow::new(px(0.), BORDER, light)])
                })
                .into_any_element(),
            MenuEntry::Header { label, chip } => header(label.clone(), *chip, i > 0, look),
            MenuEntry::Choices { label, choices } => {
                self.choices_row(i, label.clone(), choices, look, cx)
            }
            MenuEntry::Item(item) => self.item_row(i, item, look, cx),
            MenuEntry::Submenu(submenu) => {
                let row = RowLook {
                    label: submenu.label.clone(),
                    end: Some(RowEnd::Arrow),
                    check: Some(if submenu.checked {
                        Check::On
                    } else {
                        Check::Off
                    }),
                    enabled: true,
                    icon: None,
                    dot: None,
                    emphasis: Emphasis::Normal,
                    indent: false,
                };
                let open = self.sub.as_ref().filter(|open| open.entry == i);
                let metrics = look.metrics;
                row.element(i, self.hovered == Some(i), look)
                    .on_hover(cx.listener(move |this, over: &bool, window, cx| {
                        if *over {
                            this.hover(i, window, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| this.open_sub(i, window, cx)),
                    )
                    .children(open.map(|open| submenu_beside_row(open, metrics, cx)))
                    .into_any_element()
            }
        }
    }

    fn item_row(
        &self,
        i: usize,
        item: &MenuItem,
        look: &Look<'_>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row = RowLook {
            label: item.label.clone(),
            end: item.hint.as_ref().map(|hint| {
                RowEnd::Hint(match hint {
                    MenuHint::Shortcut(keystroke) => look.host.shortcut(keystroke, cx),
                    MenuHint::Note(text) => text.clone(),
                })
            }),
            check: item.check,
            enabled: item.choosable(),
            icon: item.icon.clone(),
            dot: item.dot,
            emphasis: item.emphasis,
            indent: item.indent,
        };
        let host = host(cx);
        row.element(i, self.hovered == Some(i), look)
            .on_hover(cx.listener(move |this, over: &bool, window, cx| {
                if *over {
                    this.hover(i, window, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.choose(i, window, cx)))
            // The press that opened the menu held down: its release here chooses (it is no click here).
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| this.release(i, window, cx)),
            )
            .when_some(item.tooltip.clone(), |d, tip| {
                d.tooltip(move |window, cx| host.tooltip(tip.clone(), window, cx))
            })
            .when(item.middle.is_some(), |d| {
                d.on_mouse_up(
                    MouseButton::Middle,
                    cx.listener(move |this, _, window, cx| this.middle_click(i, window, cx)),
                )
            })
            .into_any_element()
    }

    /// Entry `i` as a row of choices after `label`: each choice highlights under the pointer or the keyboard and is
    /// chosen by a click.
    fn choices_row(
        &self,
        i: usize,
        label: Option<SharedString>,
        choices: &[MenuChoice],
        look: &Look<'_>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (colors, metrics, columns) = (look.colors, look.metrics, look.columns);
        let icons = choices
            .iter()
            .any(|c| matches!(c.face, ChoiceFace::Icon(_)));
        let mut row = div()
            .id(i)
            .flex()
            .items_center()
            .h(if icons {
                ICON_ROW_HEIGHT
            } else {
                metrics.row_height
            })
            .gap(if icons { px(2.) } else { PADDING })
            .px(look.beside())
            .when(!icons, |d| {
                d.pl(ROW_INSET + look.beside()).pr(PADDING + look.beside())
            })
            // Icons over words of different lengths: equal cells keep the icons evenly spaced.
            .when(icons && label.is_none(), |d| {
                d.grid().grid_cols_min_content(choices.len() as u16)
            });
        if let Some(label) = label {
            // The label starts flush with the other rows' labels.
            row = row
                .when(columns.checks, |d| {
                    d.child(div().flex_none().w(CHECK_WIDTH + PADDING))
                })
                .when(columns.icons, |d| {
                    d.child(div().flex_none().w(metrics.icon_size + PADDING))
                })
                .when(columns.dots, |d| {
                    d.child(div().flex_none().w(DOT_SIZE + PADDING))
                })
                .child(
                    div()
                        .flex_1()
                        .pr(ROW_INSET + PADDING)
                        .whitespace_nowrap()
                        .child(label),
                );
        }
        for (j, choice) in choices.iter().enumerate() {
            let highlighted = self.hovered == Some(i) && self.choice == j && choice.enabled;
            let face = match &choice.face {
                ChoiceFace::Word => div()
                    .flex()
                    .items_center()
                    .h(WORD_HEIGHT)
                    .px(ROW_INSET)
                    .rounded(metrics.row_radius)
                    .bg(if highlighted {
                        colors.button_highlight
                    } else {
                        colors.button
                    })
                    .shadow(if highlighted {
                        look.word.highlighted.clone()
                    } else {
                        look.word.rest.clone()
                    })
                    .when_some(
                        colors
                            .highlight_text
                            .filter(|_| highlighted && metrics.marks == MenuMarks::Solid),
                        |d, text| d.text_color(text),
                    )
                    .whitespace_nowrap()
                    .child(choice.label.clone()),
                ChoiceFace::Icon(icon) => {
                    let color = if let Some(text) = colors.highlight_text.filter(|_| highlighted) {
                        text
                    } else if choice.enabled {
                        colors.text
                    } else {
                        colors.disabled_text
                    };
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(3.))
                        .h_full()
                        .px(px(4.))
                        .rounded(metrics.row_radius)
                        .when(highlighted, |d| highlight(d, colors))
                        .text_color(color)
                        .text_size(metrics.small_text_size)
                        .whitespace_nowrap()
                        .child(icon.element(color))
                        .child(choice.label.clone())
                }
                ChoiceFace::Swatch(color) => {
                    let dot = div()
                        .size(SWATCH_SIZE - SWATCH_RING_GAP * 2.)
                        .rounded_full()
                        .map(|d| match color {
                            Some(c) => d.bg(*c),
                            None => d.border(BORDER).border_color(colors.secondary_text),
                        });
                    swatch_ring(dot, highlighted, choice.current, colors)
                }
                ChoiceFace::AnyColor => {
                    let size = SWATCH_SIZE - SWATCH_RING_GAP * 2.;
                    let dot = div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(size)
                        .rounded_full()
                        .border(BORDER)
                        .border_color(colors.secondary_text)
                        .child(plus(size * 0.6, colors.secondary_text));
                    swatch_ring(dot, highlighted, choice.current, colors)
                }
            };
            let tooltip = choice.face.label_as_tooltip().then(|| choice.label.clone());
            let host = host(cx);
            row =
                row.child(
                    face.id(j)
                        .on_hover(cx.listener(move |this, over: &bool, window, cx| {
                            if *over {
                                this.hover_choice(i, j, window, cx);
                            }
                        }))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.choose_choice(i, j, window, cx)
                        }))
                        // The press that opened the menu held down: its release here chooses (it is no click here).
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| this.release(i, window, cx)),
                        )
                        .when_some(tooltip, |d, tip| {
                            d.tooltip(move |window, cx| host.tooltip(tip.clone(), window, cx))
                        }),
                );
        }
        row.into_any_element()
    }
}

/// The open submenu beside its entry's row: the row widened to the menu's edges, so the submenu lines up with the
/// menu's side and its first row with this one.
fn submenu_beside_row(open: &OpenSubmenu, metrics: MenuMetrics, cx: &App) -> Div {
    let above = -(PADDING + BORDER);
    let beside_row = -(metrics.row_margin + BORDER);
    let beside = Placement::Beside(Beside {
        side: Side::Right,
        align: Align::Start,
        gap: SUBMENU_GAP,
    });
    div()
        .absolute()
        .top(above)
        .bottom(above)
        .left(beside_row)
        .right(beside_row)
        .child(PopupMenu::placed(&open.menu, beside, cx))
}

/// How one item or submenu row is drawn.
struct RowLook {
    label: SharedString,
    /// The right column: a shortcut, a note, a submenu's arrow.
    end: Option<RowEnd>,
    check: Option<Check>,
    enabled: bool,
    icon: Option<MenuIcon>,
    dot: Option<Hsla>,
    emphasis: Emphasis,
    indent: bool,
}

impl RowLook {
    /// The row of entry `i`, `highlighted` under the pointer or the keyboard.
    fn element(self, i: usize, highlighted: bool, look: &Look<'_>) -> gpui::Stateful<Div> {
        let RowLook {
            label,
            end,
            check,
            enabled,
            icon,
            dot,
            emphasis,
            indent,
        } = self;
        let (colors, metrics, columns) = (look.colors, look.metrics, look.columns);
        let current = emphasis == Emphasis::Current;
        let on_highlight = colors.highlight_text.filter(|_| highlighted && enabled);
        let color = on_highlight.unwrap_or(if enabled {
            colors.text
        } else {
            colors.disabled_text
        });
        div()
            .id(i)
            .relative()
            .flex()
            .items_center()
            .h(metrics.row_height)
            .px(ROW_INSET + look.beside())
            .when(indent, |d| d.pl(ROW_INSET + look.beside() + metrics.indent))
            .gap(ROW_INSET)
            .rounded(metrics.row_radius)
            .when(current, |d| {
                d.bg(colors.current).child(
                    div()
                        .absolute()
                        .left_0()
                        .top(CURRENT_BAR_INSET)
                        .bottom(CURRENT_BAR_INSET)
                        .w(CURRENT_BAR_WIDTH)
                        .rounded_full()
                        .bg(colors.accent),
                )
            })
            .when(highlighted && enabled, |d| highlight(d, colors))
            .text_color(color)
            .when(columns.checks, |d| {
                d.child(
                    div()
                        .flex_none()
                        .w(CHECK_WIDTH)
                        .when(metrics.marks == MenuMarks::Solid, |d| {
                            d.font_weight(FontWeight::BLACK)
                        })
                        .child(check.map_or("", Check::mark)),
                )
            })
            .when(columns.icons, |d| {
                d.child(
                    div()
                        .flex_none()
                        .size(metrics.icon_size)
                        .when_some(icon, |d, icon| d.child(icon.element(color))),
                )
            })
            .when(columns.dots, |d| {
                d.child(
                    div()
                        .flex_none()
                        .size(DOT_SIZE)
                        .rounded_full()
                        .when_some(dot, |d, c| d.bg(c)),
                )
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
            .children(end.map(|end| {
                let color = on_highlight.unwrap_or(colors.secondary_text);
                div().pl(HINT_GAP).text_color(color).map(|d| match end {
                    RowEnd::Hint(hint) => d.child(hint),
                    RowEnd::Arrow => d.child(match metrics.marks {
                        MenuMarks::Light => arrow(color).into_any_element(),
                        MenuMarks::Solid => {
                            solid_arrow(on_highlight.unwrap_or(colors.text)).into_any_element()
                        }
                    }),
                })
            }))
    }
}

/// `row` highlighted: its ground, and the line around it, which takes no room.
fn highlight<E: gpui::Styled>(row: E, colors: MenuColors) -> E {
    let row = row.bg(colors.highlight);
    match colors.highlight_border {
        Some(line) => row.shadow(vec![
            BoxShadow::new(px(0.), px(0.), line)
                .spread_radius(BORDER)
                .inset(),
        ]),
        None => row,
    }
}

/// A swatch's `dot` in its ring, which shows the color about to be chosen (`highlighted`) or the one in effect
/// (`current`).
fn swatch_ring(dot: Div, highlighted: bool, current: bool, colors: MenuColors) -> Div {
    let ring = if highlighted {
        colors.accent
    } else if current {
        colors.text
    } else {
        colors.surface
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(SWATCH_SIZE)
        .rounded_full()
        .border(BORDER)
        .border_color(ring)
        .child(dot)
}

/// The arrow of a submenu in `color`.
fn arrow(color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let mut path = PathBuilder::stroke(SUBMENU_ARROW_LINE);
            path.move_to(bounds.origin);
            path.line_to(point(bounds.right(), bounds.center().y));
            path.line_to(bounds.bottom_left());
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w(SUBMENU_ARROW.width)
    .h(SUBMENU_ARROW.height)
}

/// The solid arrow of a submenu in `color`: columns of whole pixels, each shorter than the one before.
fn solid_arrow(color: Hsla) -> impl IntoElement {
    let height = SOLID_ARROW_COLUMNS * 2. - BORDER;
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let mut column = Bounds::new(bounds.origin, size(BORDER, height));
            while column.size.height > px(0.) {
                window.paint_quad(fill(column, color));
                column.origin = column.origin + point(BORDER, BORDER);
                column.size.height -= BORDER * 2.;
            }
        },
    )
    .w(SOLID_ARROW_COLUMNS)
    .h(height)
}

/// A plus `size` wide in `color`, from two crossing lines.
fn plus(size: Pixels, color: Hsla) -> Div {
    let line = || div().absolute().bg(color);
    let middle = (size - BORDER).half();
    div()
        .relative()
        .size(size)
        .child(line().left_0().top(middle).w(size).h(BORDER))
        .child(line().top_0().left(middle).h(size).w(BORDER))
}

/// A header row: the label on its chip (tab groups), else in small secondary text; `gap`: room above it.
fn header(label: SharedString, chip: Option<Chip>, gap: bool, look: &Look<'_>) -> AnyElement {
    let (colors, metrics) = (look.colors, look.metrics);
    let title = match chip {
        Some(chip) => div()
            .flex()
            .items_center()
            .h(CHIP_HEIGHT)
            .px(CHIP_PADDING)
            .rounded_full()
            .bg(chip.fill)
            .text_color(chip.text),
        None => div().text_color(colors.secondary_text),
    };
    div()
        .flex()
        .items_center()
        .h(metrics.row_height)
        .px(PADDING + look.beside())
        .when(gap, |d| d.mt(PADDING))
        .child(
            title
                .text_size(metrics.small_text_size)
                .whitespace_nowrap()
                .child(label),
        )
        .into_any_element()
}
