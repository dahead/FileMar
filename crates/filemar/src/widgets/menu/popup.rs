//! The popup menu entity: the entries, the highlighted one, the open submenu and the pointer's state; keys and the
//! rows' pointer handlers ([`super::view`]) change it, and it tells its owner through [`MenuEvent`]s.

use super::entry::{ItemRole, MenuEntry, SubmenuKey, prune};
use crate::widgets::cursor::{Move, Rows, page_rows};
use filemar_core::keys::Key;
use filemar_core::step::Step;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::metrics as m;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Pixels, ScrollHandle,
    Task, Window, px,
};
use std::rc::Rc;

pub(crate) enum MenuEvent {
    /// Closed: an entry was chosen, Esc in the menu itself (not a menu of the menu bar), a click outside.
    Dismissed,
    /// Esc in a menu of the menu bar: it closes, the bar keeps the keyboard with its title highlighted.
    Escape,
    /// Left or Esc in a submenu: only the submenu closes (its parent handles it, owners never see it).
    Back,
    /// Left (previous) or Right (next) in a menu of the menu bar: open the neighboring menu.
    Neighbor(Step),
}

/// Where a menu stands among the menus open with it; it decides what Left, Right and Esc do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuRole {
    /// A menu on its own (a context menu, a button's menu).
    Popup,
    /// A menu of the menu bar: Left / Right go to the neighboring menus, Esc gives the keyboard back to the bar.
    BarMenu,
    /// A submenu: Left and Esc close it alone.
    Submenu,
}

impl MenuRole {
    /// What Right says on an entry that opens no submenu.
    fn right(self) -> Option<MenuEvent> {
        match self {
            MenuRole::Popup => None,
            MenuRole::BarMenu | MenuRole::Submenu => Some(MenuEvent::Neighbor(Step::Next)),
        }
    }

    /// What Left says.
    fn left(self) -> Option<MenuEvent> {
        match self {
            MenuRole::Popup => None,
            MenuRole::BarMenu => Some(MenuEvent::Neighbor(Step::Previous)),
            MenuRole::Submenu => Some(MenuEvent::Back),
        }
    }

    /// What Esc says.
    fn escape(self) -> MenuEvent {
        match self {
            MenuRole::Popup => MenuEvent::Dismissed,
            MenuRole::BarMenu => MenuEvent::Escape,
            MenuRole::Submenu => MenuEvent::Back,
        }
    }

    /// A submenu's Right goes on to the owner: only the bar has a next menu.
    fn passes_neighbor(self) -> bool {
        self == MenuRole::BarMenu
    }
}

/// A popup menu's size where it is not the one its entries need.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MenuSize {
    /// The least width.
    pub(crate) width: Pixels,
    /// The menu scrolls beyond this height (`None`: as high as its entries).
    pub(crate) max_height: Option<Pixels>,
}

impl MenuSize {
    /// At least `width` wide, as high as the entries.
    pub(crate) fn wide(width: Pixels) -> MenuSize {
        MenuSize { width, max_height: None }
    }
}

pub(crate) struct PopupMenu {
    entries: Rc<Vec<MenuEntry>>,
    focus: FocusHandle,
    /// Highlighted entry (pointer or keyboard).
    hovered: Option<usize>,
    /// The highlighted choice while the highlighted entry is a row of choices.
    choice: usize,
    /// Open submenu: entry index and its menu.
    sub: Option<(usize, Entity<PopupMenu>)>,
    /// Width of the label column (menus are at least `MENU_MIN_WIDTH` wide).
    min_width: Pixels,
    /// Long menus (subfolder picker, list of tabs) scroll beyond this height (and every menu beyond the window's).
    max_height: Option<Pixels>,
    scroll: ScrollHandle,
    role: MenuRole,
    /// The pointer is over this menu (its parent keeps it open while the pointer travels to it).
    pointer_inside: bool,
    /// A submenu waiting to open or close until the pointer rests.
    hover_task: Option<Task<()>>,
    /// Opened by holding a button down: releasing that press over an item chooses it (until the next press).
    release_chooses: bool,
}

/// What the menu's view reads.
pub(super) struct MenuLook<'a> {
    pub(super) entries: &'a Rc<Vec<MenuEntry>>,
    pub(super) focus: &'a FocusHandle,
    /// Highlighted entry (pointer or keyboard).
    pub(super) hovered: Option<usize>,
    /// The highlighted choice while the highlighted entry is a row of choices.
    pub(super) choice: usize,
    /// Open submenu: entry index and its menu.
    pub(super) sub: Option<(usize, &'a Entity<PopupMenu>)>,
    pub(super) min_width: Pixels,
    pub(super) max_height: Option<Pixels>,
    pub(super) scroll: &'a ScrollHandle,
}

impl EventEmitter<MenuEvent> for PopupMenu {}

impl Focusable for PopupMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PopupMenu {
    pub(crate) fn new(entries: Vec<MenuEntry>, cx: &mut Context<Self>) -> Self {
        PopupMenu {
            entries: Rc::new(entries),
            focus: cx.focus_handle(),
            hovered: None,
            choice: 0,
            sub: None,
            min_width: px(m::MENU_MIN_WIDTH),
            max_height: None,
            scroll: ScrollHandle::new(),
            role: MenuRole::Popup,
            pointer_inside: false,
            hover_task: None,
            release_chooses: false,
        }
    }

    /// At least `size.width` wide; scrolls beyond `size.max_height`.
    pub(crate) fn set_size(&mut self, size: MenuSize) {
        self.min_width = size.width;
        self.max_height = size.max_height;
    }

    /// A menu of the menu bar: Left / Right report [`MenuEvent::Neighbor`], Esc [`MenuEvent::Escape`].
    pub(crate) fn set_bar_menu(&mut self) {
        self.role = MenuRole::BarMenu;
    }

    /// Opened while a button is held down: releasing over an item chooses it, like a browser's history menu.
    pub(crate) fn choose_on_release(&mut self) {
        self.release_chooses = true;
    }

    /// Highlights entry `index` (the current item of a picker).
    pub(crate) fn highlight(&mut self, index: usize) {
        self.hovered = Some(index);
        // A row of choices starts at its first choice that can be chosen.
        if let Some(MenuEntry::Choices { choices, .. }) = self.entries.get(index) {
            self.choice = choices.iter().position(|c| c.enabled).unwrap_or(0);
        }
        self.scroll.scroll_to_item(index);
    }

    /// Highlights the first entry that can be chosen (a menu opened by keyboard).
    pub(crate) fn highlight_first(&mut self, cx: &mut Context<Self>) {
        self.step(Move::First, cx);
    }

    /// Creates the menu and gives it the keyboard focus.
    pub(crate) fn open(entries: Vec<MenuEntry>, window: &mut Window, cx: &mut App) -> Entity<PopupMenu> {
        let menu = cx.new(|cx| PopupMenu::new(entries, cx));
        let focus = menu.read(cx).focus.clone();
        window.focus(&focus, cx);
        menu
    }

    /// The submenu named `key` gets `entries` (pruned like the menu's own), also in its open menu; a menu without
    /// that submenu stays as it is.
    pub(crate) fn replace_submenu(&mut self, key: SubmenuKey, entries: Vec<MenuEntry>, cx: &mut Context<Self>) {
        let Some(index) =
            self.entries.iter().position(|e| matches!(e, MenuEntry::Submenu { key: Some(k), .. } if *k == key))
        else {
            return;
        };
        let entries = prune(entries);
        if let Some(MenuEntry::Submenu { entries: children, .. }) = Rc::make_mut(&mut self.entries).get_mut(index) {
            *children = entries.clone();
        }
        if let Some((_, sub)) = self.sub.as_ref().filter(|(i, _)| *i == index) {
            sub.update(cx, |sub, cx| sub.set_entries(entries, cx));
        }
        cx.notify();
    }

    /// Shows `entries` instead of the menu's; the highlight stays on its row while there is one.
    fn set_entries(&mut self, entries: Vec<MenuEntry>, cx: &mut Context<Self>) {
        self.hovered = self.hovered.filter(|&i| i < entries.len() && entries[i].selectable());
        self.choice = 0;
        self.sub = None;
        self.hover_task = None;
        self.entries = Rc::new(entries);
        cx.notify();
    }

    pub(super) fn look(&self) -> MenuLook<'_> {
        MenuLook {
            entries: &self.entries,
            focus: &self.focus,
            hovered: self.hovered,
            choice: self.choice,
            sub: self.sub.as_ref().map(|(i, menu)| (*i, menu)),
            min_width: self.min_width,
            max_height: self.max_height,
            scroll: &self.scroll,
        }
    }

    /// The pointer entered (`true`) or left the menu.
    pub(super) fn pointer_over(&mut self, over: bool) {
        self.pointer_inside = over;
    }

    /// A press inside the menu: releasing it chooses nothing by itself.
    pub(super) fn press(&mut self) {
        self.release_chooses = false;
    }

    /// The press that opened the menu was released over entry `index`: it chooses, once.
    pub(super) fn release(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.release_chooses) {
            self.choose(index, window, cx);
        }
    }

    /// A press outside the menu closes it, unless a submenu is open (the submenu decides).
    pub(super) fn press_outside(&mut self, cx: &mut Context<Self>) {
        if self.sub.is_none() {
            cx.emit(MenuEvent::Dismissed)
        }
    }

    pub(super) fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.entries.get(index) {
            Some(MenuEntry::Item { role: ItemRole::Action { enabled: true, action }, .. }) => {
                let action = action.clone();
                cx.emit(MenuEvent::Dismissed);
                action(window, cx);
            }
            Some(MenuEntry::Submenu { .. }) => self.open_sub(index, window, cx),
            Some(MenuEntry::Choices { choices, .. }) => {
                if let Some(choice) = choices.get(self.choice).filter(|c| c.enabled) {
                    let action = choice.action.clone();
                    cx.emit(MenuEvent::Dismissed);
                    action(window, cx);
                }
            }
            _ => {}
        }
    }

    /// The pointer is over choice `choice` of the row of choices `index`.
    pub(super) fn hover_choice(&mut self, index: usize, choice: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.hover(index, window, cx);
        self.choice = choice;
    }

    /// A click on choice `choice` of the row of choices `index`.
    pub(super) fn choose_choice(&mut self, index: usize, choice: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.hovered = Some(index);
        self.choice = choice;
        self.choose(index, window, cx);
    }

    /// Left or Right in a row of choices: the highlight goes to the next choice that way that can be chosen;
    /// `false` when the highlighted entry is no such row or has no further choice that way.
    fn step_choice(&mut self, step: Step, cx: &mut Context<Self>) -> bool {
        let Some(MenuEntry::Choices { choices, .. }) = self.hovered.and_then(|i| self.entries.get(i)) else {
            return false;
        };
        let next = match step {
            Step::Next => (self.choice + 1..choices.len()).find(|&j| choices[j].enabled),
            Step::Previous => (0..self.choice.min(choices.len())).rev().find(|&j| choices[j].enabled),
        };
        let Some(next) = next else { return false };
        self.choice = next;
        cx.notify();
        true
    }

    pub(super) fn open_sub(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.hover_task = None;
        if self.sub.as_ref().is_some_and(|(i, _)| *i == index) {
            return;
        }
        let entries = Rc::clone(&self.entries);
        let Some(MenuEntry::Submenu { entries: children, .. }) = entries.get(index) else { return };
        // The submenu gets copies of the entries, which share the actions (menus are small).
        let copy = children.clone();
        let sub = cx.new(|cx| {
            let mut menu = PopupMenu::new(copy, cx);
            menu.role = MenuRole::Submenu;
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
            MenuEvent::Neighbor(step) => {
                if this.role.passes_neighbor() {
                    cx.emit(MenuEvent::Neighbor(*step));
                }
            }
        })
        .detach();
        self.sub = Some((index, sub));
        cx.notify();
    }

    /// The pointer rests on entry `index`: a submenu entry opens its submenu, any other entry closes the open one
    /// – after [`m::MENU_HOVER_DELAY`], and not while the pointer is inside the open submenu.
    pub(super) fn hover(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.hovered = Some(index);
        cx.notify();
        let opens = matches!(self.entries.get(index), Some(MenuEntry::Submenu { .. }));
        let open_here = self.sub.as_ref().is_some_and(|(i, _)| *i == index);
        if open_here || (!opens && self.sub.is_none()) {
            self.hover_task = None;
            return;
        }
        self.hover_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(m::MENU_HOVER_DELAY).await;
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

    /// Moves the highlight over the entries that can be chosen; Up and Down wrap around (Windows menus).
    fn step(&mut self, mv: Move, cx: &mut Context<Self>) {
        // The keyboard moves on: a submenu the pointer opened closes.
        self.hover_task = None;
        self.sub = None;
        let page = page_rows(self.scroll.bounds().size.height, m::MENU_ITEM_HEIGHT);
        let rows = Rows { count: self.entries.len(), page, wrap: true };
        if let Some(i) = rows.target(self.hovered, mv, |i| self.entries[i].selectable()) {
            self.highlight(i);
        }
        cx.notify();
    }

    pub(super) fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let submenu = self.hovered.filter(|&i| matches!(self.entries[i], MenuEntry::Submenu { .. }));
        if let Some(mv) = Move::of_keystroke(&e.keystroke) {
            self.step(mv, cx);
            cx.stop_propagation();
            return;
        }
        match Key::of(&e.keystroke) {
            Some(Key::Enter | Key::Space) => {
                if let Some(i) = self.hovered {
                    self.choose(i, window, cx);
                    self.enter_sub(window, cx);
                }
            }
            Some(Key::ArrowRight) if submenu.is_some() => {
                if let Some(i) = submenu {
                    self.open_sub(i, window, cx);
                    self.enter_sub(window, cx);
                }
            }
            Some(Key::ArrowRight) if self.step_choice(Step::Next, cx) => {}
            Some(Key::ArrowLeft) if self.step_choice(Step::Previous, cx) => {}
            Some(Key::ArrowRight) => match self.role.right() {
                Some(event) => cx.emit(event),
                None => return,
            },
            Some(Key::ArrowLeft) => match self.role.left() {
                Some(event) => cx.emit(event),
                None => return,
            },
            Some(Key::Escape) => cx.emit(self.role.escape()),
            // Tab stays in the menu: it must not move the focus behind it.
            Some(Key::Tab) => {}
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
