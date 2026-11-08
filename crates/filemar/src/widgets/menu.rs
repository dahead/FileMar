//! Popup menus (context menus, menu bar menus, drop-downs): entries with label, shortcut, check mark and submenu,
//! keyboard navigation (arrows, Enter, Esc, Right/Left for submenus) and dismissal by a click outside. The owner
//! keeps the [`PopupMenu`] entity, shows it with [`overlay`] and drops it on [`MenuEvent::Dismissed`].

use crate::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Pixels, Point, Render, Rgba,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div,
    prelude::FluentBuilder as _, px,
};
use std::rc::Rc;

/// What an entry does when chosen.
pub type MenuAction = Rc<dyn Fn(&mut Window, &mut App)>;

pub enum MenuEntry {
    Item {
        label: SharedString,
        shortcut: Option<SharedString>,
        /// `Some` shows a check mark column (toggles, radio choices).
        checked: Option<bool>,
        enabled: bool,
        action: MenuAction,
        /// A colored dot before the label (group and folder colors).
        dot: Option<Rgba>,
        /// Middle click (the "List all tabs" menu closes a tab with it).
        middle: Option<MenuAction>,
        /// The default action (what a double click does), in bold like Explorer's.
        bold: bool,
        /// Shown on hover (the tab list shows each tab's folder).
        tooltip: Option<SharedString>,
    },
    Submenu {
        label: SharedString,
        entries: Vec<MenuEntry>,
    },
    Separator,
}

impl MenuEntry {
    pub fn item(label: impl Into<SharedString>, action: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        let action: MenuAction = Rc::new(action);
        MenuEntry::Item {
            label: label.into(),
            shortcut: None,
            checked: None,
            enabled: true,
            action,
            dot: None,
            middle: None,
            bold: false,
            tooltip: None,
        }
    }

    /// A tooltip shown on hover.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        if let MenuEntry::Item { tooltip, .. } = &mut self {
            *tooltip = Some(text.into());
        }
        self
    }

    /// Shows the entry in bold (the default action).
    pub fn bold(mut self) -> Self {
        if let MenuEntry::Item { bold, .. } = &mut self {
            *bold = true;
        }
        self
    }

    /// Shows a dot in `color` before the label.
    pub fn dot(mut self, color: Rgba) -> Self {
        if let MenuEntry::Item { dot, .. } = &mut self {
            *dot = Some(color);
        }
        self
    }

    /// What a middle click on the entry does (the menu closes).
    pub fn on_middle(mut self, action: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        if let MenuEntry::Item { middle, .. } = &mut self {
            *middle = Some(Rc::new(action));
        }
        self
    }

    pub fn shortcut(mut self, text: Option<String>) -> Self {
        if let MenuEntry::Item { shortcut, .. } = &mut self {
            *shortcut = text.map(SharedString::from);
        }
        self
    }

    pub fn checked(mut self, on: bool) -> Self {
        if let MenuEntry::Item { checked, .. } = &mut self {
            *checked = Some(on);
        }
        self
    }

    pub fn enabled(mut self, on: bool) -> Self {
        if let MenuEntry::Item { enabled, .. } = &mut self {
            *enabled = on;
        }
        self
    }

    fn selectable(&self) -> bool {
        match self {
            MenuEntry::Item { enabled, .. } => *enabled,
            MenuEntry::Submenu { .. } => true,
            MenuEntry::Separator => false,
        }
    }
}

pub enum MenuEvent {
    Dismissed,
}

pub struct PopupMenu {
    entries: Rc<Vec<MenuEntry>>,
    focus: FocusHandle,
    /// Highlighted entry (pointer or keyboard).
    hovered: Option<usize>,
    /// Open submenu: entry index and its menu.
    sub: Option<(usize, Entity<PopupMenu>)>,
    /// Width of the label column (menus are at least `MENU_MIN_WIDTH` wide).
    min_width: Pixels,
    /// Long menus (subfolder picker, list of tabs) scroll beyond this height.
    max_height: Option<Pixels>,
}

impl EventEmitter<MenuEvent> for PopupMenu {}

impl Focusable for PopupMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PopupMenu {
    pub fn new(entries: Vec<MenuEntry>, cx: &mut Context<Self>) -> Self {
        PopupMenu {
            entries: Rc::new(entries),
            focus: cx.focus_handle(),
            hovered: None,
            sub: None,
            min_width: px(m::MENU_MIN_WIDTH),
            max_height: None,
        }
    }

    /// Scrolls beyond `height`; at least `width` wide.
    pub fn set_size(&mut self, width: Pixels, height: Option<Pixels>) {
        self.min_width = width;
        self.max_height = height;
    }

    /// Highlights entry `index` (the current item of a picker).
    pub fn highlight(&mut self, index: usize) {
        self.hovered = Some(index);
    }

    /// Creates the menu and gives it the keyboard focus.
    pub fn open(entries: Vec<MenuEntry>, window: &mut Window, cx: &mut App) -> Entity<PopupMenu> {
        let menu = cx.new(|cx| PopupMenu::new(entries, cx));
        let focus = menu.read(cx).focus.clone();
        window.focus(&focus, cx);
        menu
    }

    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.entries.get(index) {
            Some(MenuEntry::Item { enabled: true, action, .. }) => {
                let action = action.clone();
                cx.emit(MenuEvent::Dismissed);
                action(window, cx);
            }
            Some(MenuEntry::Submenu { .. }) => self.open_sub(index, window, cx),
            _ => {}
        }
    }

    fn open_sub(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.sub.as_ref().is_some_and(|(i, _)| *i == index) {
            return;
        }
        let entries = Rc::clone(&self.entries);
        let Some(MenuEntry::Submenu { entries: children, .. }) = entries.get(index) else { return };
        // Submenu entries are rebuilt as shallow copies sharing the actions (menus are small).
        let copy = children.iter().map(shallow_copy).collect();
        let sub = cx.new(|cx| PopupMenu::new(copy, cx));
        cx.subscribe(&sub, |this, _, _: &MenuEvent, cx| {
            this.sub = None;
            cx.emit(MenuEvent::Dismissed);
        })
        .detach();
        let _ = window;
        self.sub = Some((index, sub));
        cx.notify();
    }

    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let n = self.entries.len();
        if n == 0 {
            return;
        }
        let mut i = self.hovered.unwrap_or(if down { n - 1 } else { 0 });
        for _ in 0..n {
            i = if down { (i + 1) % n } else { (i + n - 1) % n };
            if self.entries[i].selectable() {
                self.hovered = Some(i);
                break;
            }
        }
        cx.notify();
    }

    fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match e.keystroke.key.as_str() {
            "down" => self.step(true, cx),
            "up" => self.step(false, cx),
            "enter" | "space" => {
                if let Some(i) = self.hovered {
                    self.choose(i, window, cx);
                }
            }
            "right" => {
                if let Some(i) = self.hovered.filter(|&i| matches!(self.entries[i], MenuEntry::Submenu { .. })) {
                    self.open_sub(i, window, cx);
                    if let Some((_, sub)) = &self.sub {
                        let focus = sub.read(cx).focus.clone();
                        window.focus(&focus, cx);
                    }
                }
            }
            "escape" | "left" => cx.emit(MenuEvent::Dismissed),
            _ => return,
        }
        cx.stop_propagation();
    }
}

/// A copy of an entry that shares its action.
fn shallow_copy(e: &MenuEntry) -> MenuEntry {
    match e {
        MenuEntry::Item { label, shortcut, checked, enabled, action, dot, middle, bold, tooltip } => MenuEntry::Item {
            label: label.clone(),
            shortcut: shortcut.clone(),
            checked: *checked,
            enabled: *enabled,
            action: action.clone(),
            dot: *dot,
            middle: middle.clone(),
            bold: *bold,
            tooltip: tooltip.clone(),
        },
        MenuEntry::Submenu { label, entries } => {
            MenuEntry::Submenu { label: label.clone(), entries: entries.iter().map(shallow_copy).collect() }
        }
        MenuEntry::Separator => MenuEntry::Separator,
    }
}

impl Render for PopupMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.try_global::<crate::shared::Shared>().map(|s| s.settings.theme).unwrap_or_default();
        let p = crate::theme::palette(theme, window);
        // Check mark and dot columns are reserved for every row once one row uses them, so all labels start flush.
        let checks = self.entries.iter().any(|e| matches!(e, MenuEntry::Item { checked: Some(_), .. }));
        let dots = self.entries.iter().any(|e| matches!(e, MenuEntry::Item { dot: Some(_), .. }));
        let mut list = div()
            .id("menu")
            .track_focus(&self.focus)
            .key_context("Menu")
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.sub.is_none() {
                    cx.emit(MenuEvent::Dismissed)
                }
            }))
            .occlude()
            .flex()
            .flex_col()
            .min_w(self.min_width)
            .p(px(4.0))
            .rounded(px(m::RADIUS_OVERLAY as f32))
            .bg(p.popup)
            .border_1()
            .border_color(mix(p.divider, p.text, 0.2))
            .shadow_lg()
            .text_color(p.text)
            .text_size(px(m::FONT_BODY))
            .when_some(self.max_height, |d, h| d.max_h(h).overflow_y_scroll());
        let entries = Rc::clone(&self.entries);
        for (i, entry) in entries.iter().enumerate() {
            list = list.child(self.entry(i, entry, (checks, dots), p, cx));
        }
        list
    }
}

impl PopupMenu {
    fn entry(
        &self,
        i: usize,
        entry: &MenuEntry,
        (checks, dots): (bool, bool),
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hovered = self.hovered == Some(i);
        let row = |label: SharedString,
                   right: Option<SharedString>,
                   check: Option<bool>,
                   enabled: bool,
                   dot: Option<Rgba>,
                   bold: bool| {
            div()
                .id(i)
                .flex()
                .items_center()
                .h(px(m::MENU_ITEM_HEIGHT))
                .px(px(8.0))
                .gap(px(8.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .when(hovered && enabled, |d| d.bg(mix(p.popup, p.text, 0.08)))
                .when(!enabled, |d| d.text_color(p.text_tertiary))
                .when(checks, |d| {
                    d.child(div().flex_none().w(px(14.0)).child(if check == Some(true) { "✓" } else { "" }))
                })
                .when(dots, |d| d.child(div().flex_none().size(px(10.0)).rounded_full().when_some(dot, |d, c| d.bg(c))))
                .child(div().flex_1().whitespace_nowrap().when(bold, |d| d.font_weight(FontWeight::BOLD)).child(label))
                .children(right.map(|r| div().pl(px(24.0)).text_color(p.text_secondary).child(r)))
        };
        match entry {
            MenuEntry::Separator => div().h(px(1.0)).my(px(4.0)).mx(px(4.0)).bg(p.divider).into_any_element(),
            MenuEntry::Item { label, shortcut, checked, enabled, dot, middle, bold, tooltip, .. } => {
                let (middle, tooltip) = (middle.clone(), tooltip.clone());
                row(label.clone(), shortcut.clone(), *checked, *enabled, *dot, *bold)
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        if *over {
                            this.hovered = Some(i);
                            this.sub = None;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| this.choose(i, window, cx)))
                    .when_some(tooltip, |d, tip| d.tooltip(super::Tooltip::text(tip)))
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
            MenuEntry::Submenu { label, .. } => {
                let sub = self.sub.as_ref().filter(|(s, _)| *s == i).map(|(_, menu)| menu.clone());
                row(label.clone(), Some("›".into()), None, true, None, false)
                    .relative()
                    .on_hover(cx.listener(move |this, over: &bool, window, cx| {
                        if *over {
                            this.hovered = Some(i);
                            this.open_sub(i, window, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| this.open_sub(i, window, cx)),
                    )
                    .children(sub.map(|menu| {
                        div()
                            .absolute()
                            .top(px(-4.0))
                            .right(px(-6.0))
                            .child(deferred(anchored().snap_to_window().child(menu)).with_priority(2))
                    }))
                    .into_any_element()
            }
        }
    }
}

/// Shows `menu` at window position `at` above everything else (snapped into the window).
pub fn overlay(menu: &Entity<PopupMenu>, at: Point<Pixels>) -> impl IntoElement {
    deferred(anchored().position(at).snap_to_window_with_margin(px(4.0)).child(menu.clone())).with_priority(1)
}
