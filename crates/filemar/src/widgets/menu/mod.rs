//! Popup menus (context menus, menu bar menus, drop-downs): entries with label, shortcut, check mark and submenu
//! ([`entry`]), keyboard navigation and dismissal by a click outside. The owner keeps the [`PopupMenu`] entity,
//! shows it with [`overlay`] and drops it on [`MenuEvent::Dismissed`].
//!
//! Keys (Windows menus): Up / Down / Home / End move the highlight (kept in view), Enter / Space choose, Right opens
//! a submenu, Left and Esc close only the submenu they are in. A menu of the menu bar ([`PopupMenu::set_neighbors`])
//! reports Left / Right as [`MenuEvent::Neighbor`] so the bar opens the next menu, and Esc as [`MenuEvent::Escape`]
//! so the bar keeps the menu's title highlighted. Submenus open and close after the pointer rests
//! ([`m::MENU_HOVER_DELAY`]), so a diagonal move to a submenu's entry does not close it on the way. A menu taller
//! than the window scrolls ([`view`]).

mod entry;
mod view;

pub use entry::MenuEntry;
pub use view::overlay;

use crate::theme::metrics as m;
use entry::shallow_copy;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Pixels, ScrollHandle,
    Task, Window, px,
};
use std::rc::Rc;
use std::time::Duration;

pub enum MenuEvent {
    /// Closed: an entry was chosen, Esc in the menu itself (not a menu of the menu bar), a click outside.
    Dismissed,
    /// Esc in a menu of the menu bar: it closes, the bar keeps the keyboard with its title highlighted.
    Escape,
    /// Left or Esc in a submenu: only the submenu closes (its parent handles it, owners never see it).
    Back,
    /// Left (`false`) or Right (`true`) in a menu of the menu bar: open the neighboring menu.
    Neighbor(bool),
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
    /// Long menus (subfolder picker, list of tabs) scroll beyond this height (and every menu beyond the window's).
    max_height: Option<Pixels>,
    scroll: ScrollHandle,
    /// A submenu: Left and Esc close it alone.
    is_sub: bool,
    /// A menu of the menu bar: Left / Right go to the neighboring menus.
    neighbors: bool,
    /// The pointer is over this menu (its parent keeps it open while the pointer travels to it).
    pointer_inside: bool,
    /// A submenu waiting to open or close until the pointer rests.
    hover_task: Option<Task<()>>,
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
            scroll: ScrollHandle::new(),
            is_sub: false,
            neighbors: false,
            pointer_inside: false,
            hover_task: None,
        }
    }

    /// Scrolls beyond `height`; at least `width` wide.
    pub fn set_size(&mut self, width: Pixels, height: Option<Pixels>) {
        self.min_width = width;
        self.max_height = height;
    }

    /// A menu of the menu bar: Left / Right report [`MenuEvent::Neighbor`], Esc [`MenuEvent::Escape`].
    pub fn set_neighbors(&mut self) {
        self.neighbors = true;
    }

    /// Highlights entry `index` (the current item of a picker).
    pub fn highlight(&mut self, index: usize) {
        self.hovered = Some(index);
        self.scroll.scroll_to_item(index);
    }

    /// Highlights the first entry that can be chosen (a menu opened by keyboard).
    pub fn highlight_first(&mut self, cx: &mut Context<Self>) {
        self.hovered = None;
        self.step(true, cx);
    }

    /// Creates the menu and gives it the keyboard focus.
    pub fn open(entries: Vec<MenuEntry>, window: &mut Window, cx: &mut App) -> Entity<PopupMenu> {
        let menu = cx.new(|cx| PopupMenu::new(entries, cx));
        let focus = menu.read(cx).focus.clone();
        window.focus(&focus, cx);
        menu
    }

    /// The highlighted entry, the open submenu's entry and its menu (self-test).
    /// The entries, for the self-test.
    pub fn bench_entries(&self) -> &[MenuEntry] {
        &self.entries
    }

    pub fn bench_state(&self) -> (Option<usize>, Option<(usize, Entity<PopupMenu>)>) {
        (self.hovered, self.sub.clone())
    }

    /// Whether the highlighted entry opens a submenu (self-test).
    pub fn bench_on_submenu(&self) -> bool {
        self.hovered.is_some_and(|i| matches!(self.entries.get(i), Some(MenuEntry::Submenu { .. })))
    }

    /// How far the menu is scrolled and how tall it is shown (self-test).
    pub fn bench_scroll(&self) -> (f32, f32) {
        (-f32::from(self.scroll.offset().y), f32::from(self.scroll.bounds().size.height))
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
        self.hover_task = None;
        if self.sub.as_ref().is_some_and(|(i, _)| *i == index) {
            return;
        }
        let entries = Rc::clone(&self.entries);
        let Some(MenuEntry::Submenu { entries: children, .. }) = entries.get(index) else { return };
        // Submenu entries are rebuilt as shallow copies sharing the actions (menus are small).
        let copy = children.iter().map(shallow_copy).collect();
        let sub = cx.new(|cx| {
            let mut menu = PopupMenu::new(copy, cx);
            menu.is_sub = true;
            menu
        });
        cx.subscribe_in(&sub, window, |this, _, e: &MenuEvent, window, cx| match e {
            MenuEvent::Dismissed | MenuEvent::Escape => {
                this.sub = None;
                cx.emit(MenuEvent::Dismissed);
            }
            MenuEvent::Back => {
                this.sub = None;
                window.focus(&this.focus, cx);
                cx.notify();
            }
            // Right on an entry of a submenu: the bar's next menu (only a bar's menu passes it on).
            MenuEvent::Neighbor(next) => {
                if this.neighbors {
                    cx.emit(MenuEvent::Neighbor(*next));
                }
            }
        })
        .detach();
        self.sub = Some((index, sub));
        cx.notify();
    }

    /// The pointer rests on entry `index`: a submenu entry opens its submenu, any other entry closes the open one
    /// – after [`m::MENU_HOVER_DELAY`], and not while the pointer is inside the open submenu.
    fn hover(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.hovered = Some(index);
        cx.notify();
        let opens = matches!(self.entries.get(index), Some(MenuEntry::Submenu { .. }));
        let open_here = self.sub.as_ref().is_some_and(|(i, _)| *i == index);
        if open_here || (!opens && self.sub.is_none()) {
            self.hover_task = None;
            return;
        }
        self.hover_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs_f32(m::MENU_HOVER_DELAY)).await;
            let _ = this.update_in(cx, |this, window, cx| this.hover_rested(index, opens, window, cx));
        }));
    }

    fn hover_rested(&mut self, index: usize, opens: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.hover_task = None;
        if self.hovered != Some(index) {
            return;
        }
        // The pointer went on into the open submenu: it stays, its entry highlighted.
        if let Some((open, sub)) = &self.sub
            && sub.read(cx).pointer_inside
        {
            self.hovered = Some(*open);
            cx.notify();
            return;
        }
        if opens {
            self.sub = None;
            self.open_sub(index, window, cx);
        } else if self.sub.take().is_some() {
            cx.notify();
        }
    }

    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let n = self.entries.len();
        if n == 0 {
            return;
        }
        // The keyboard moves on: a submenu the pointer opened closes.
        self.hover_task = None;
        self.sub = None;
        let mut i = self.hovered.unwrap_or(if down { n - 1 } else { 0 });
        for _ in 0..n {
            i = if down { (i + 1) % n } else { (i + n - 1) % n };
            if self.entries[i].selectable() {
                self.highlight(i);
                break;
            }
        }
        cx.notify();
    }

    fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let submenu = self.hovered.filter(|&i| matches!(self.entries[i], MenuEntry::Submenu { .. }));
        match e.keystroke.key.as_str() {
            "down" => self.step(true, cx),
            "up" => self.step(false, cx),
            "home" => self.highlight_first(cx),
            "end" => {
                self.hovered = None;
                self.step(false, cx);
            }
            "enter" | "space" => {
                if let Some(i) = self.hovered {
                    self.choose(i, window, cx);
                    self.enter_sub(window, cx);
                }
            }
            "right" if submenu.is_some() => {
                if let Some(i) = submenu {
                    self.open_sub(i, window, cx);
                    self.enter_sub(window, cx);
                }
            }
            "right" if self.is_sub || self.neighbors => cx.emit(MenuEvent::Neighbor(true)),
            "left" | "escape" if self.is_sub => cx.emit(MenuEvent::Back),
            "left" if self.neighbors => cx.emit(MenuEvent::Neighbor(false)),
            "escape" if self.neighbors => cx.emit(MenuEvent::Escape),
            "escape" => cx.emit(MenuEvent::Dismissed),
            // Tab stays in the menu: it must not move the focus behind it.
            "tab" => {}
            _ => return,
        }
        cx.stop_propagation();
    }

    /// The open submenu takes the keyboard, its first entry highlighted.
    fn enter_sub(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, sub)) = &self.sub {
            let focus = sub.read(cx).focus.clone();
            if !focus.is_focused(window) {
                sub.update(cx, |sub, cx| sub.highlight_first(cx));
                window.focus(&focus, cx);
            }
        }
    }
}
