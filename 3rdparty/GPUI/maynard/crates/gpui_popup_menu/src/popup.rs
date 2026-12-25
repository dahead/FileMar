//! The popup menu entity ([`PopupMenu`]): the entries, the highlighted one, the open submenu and the pointer's
//! state; keys and the rows' pointer handlers (`view`) change it, and it tells its owner through [`MenuEvent`]s.

use super::cursor::{Move, Rows, page_rows};
use super::entry::{MenuEntry, SubmenuKey, prune};
use super::host::host;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    Keystroke, Pixels, ScrollHandle, Task, Window,
};
use gpui_popup::{Layer, Placement, Popup, popup};
use std::rc::Rc;

/// What a menu tells its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuEvent {
    /// Closed: an entry was chosen, Esc in the menu itself (not a menu of a menu bar), a press outside.
    Dismissed,
    /// Esc in a menu of a menu bar: it closes, the bar keeps the keyboard with its title highlighted.
    Escape,
    /// Left or Esc in a submenu: only the submenu closes (its parent handles it, owners never see it).
    Back,
    /// Left or Right in a menu of a menu bar: open the neighboring menu that way.
    Neighbor(Direction),
}

/// One way along a row of neighbors, such as the menus of a menu bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Previous,
    Next,
}

/// A key a menu acts on besides the cursor's keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuKey {
    Enter,
    Space,
    Left,
    Right,
    Escape,
    Tab,
}

impl MenuKey {
    fn of(keystroke: &Keystroke) -> Option<MenuKey> {
        Some(match keystroke.key.as_str() {
            "enter" => MenuKey::Enter,
            "space" => MenuKey::Space,
            "left" => MenuKey::Left,
            "right" => MenuKey::Right,
            "escape" => MenuKey::Escape,
            "tab" => MenuKey::Tab,
            _ => return None,
        })
    }
}

/// Where a menu stands among the menus open with it; it decides what Left, Right and Esc do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuRole {
    /// A menu on its own (a context menu, a button's menu).
    Popup,
    /// A menu of a menu bar: Left / Right go to the neighboring menus, Esc gives the keyboard back to the bar.
    BarMenu,
    /// A submenu: Left and Esc close it alone.
    Submenu,
}

impl MenuRole {
    /// What Right says on an entry that opens no submenu.
    fn right(self) -> Option<MenuEvent> {
        match self {
            MenuRole::Popup => None,
            MenuRole::BarMenu | MenuRole::Submenu => Some(MenuEvent::Neighbor(Direction::Next)),
        }
    }

    /// What Left says.
    fn left(self) -> Option<MenuEvent> {
        match self {
            MenuRole::Popup => None,
            MenuRole::BarMenu => Some(MenuEvent::Neighbor(Direction::Previous)),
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

    /// A submenu's Right goes on to the owner: only a bar has a next menu.
    fn passes_neighbor(self) -> bool {
        match self {
            MenuRole::BarMenu => true,
            MenuRole::Popup | MenuRole::Submenu => false,
        }
    }
}

/// A popup menu's size where it is not the one its entries need.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuSize {
    /// The least width.
    pub width: Pixels,
    /// The menu scrolls beyond this height (`None`: as high as its entries, up to the window's free height).
    pub max_height: Option<Pixels>,
}

impl MenuSize {
    /// At least `width` wide, as high as the entries.
    pub fn wide(width: Pixels) -> MenuSize {
        MenuSize {
            width,
            max_height: None,
        }
    }
}

/// The open submenu: the entry it belongs to and its menu.
pub(crate) struct OpenSubmenu {
    pub(crate) entry: usize,
    pub(crate) menu: Entity<PopupMenu>,
}

/// A popup menu: a context menu, a button's menu, a drop-down's list or a menu of a menu bar. The owner keeps the
/// entity, draws it with [`PopupMenu::placed`] and drops it on [`MenuEvent::Dismissed`].
pub struct PopupMenu {
    pub(crate) entries: Rc<Vec<MenuEntry>>,
    pub(crate) focus: FocusHandle,
    /// The menu's own layer: over what opened it.
    pub(crate) layer: Layer,
    /// Highlighted entry (pointer or keyboard).
    pub(crate) hovered: Option<usize>,
    /// The highlighted choice while the highlighted entry is a row of choices.
    pub(crate) choice: usize,
    pub(crate) sub: Option<OpenSubmenu>,
    /// `None`: the host's least width.
    pub(crate) min_width: Option<Pixels>,
    /// Long menus scroll beyond this height (and every menu beyond the window's free height).
    pub(crate) max_height: Option<Pixels>,
    pub(crate) scroll: ScrollHandle,
    role: MenuRole,
    /// The pointer is over this menu (its parent keeps it open while the pointer travels to it).
    pointer_inside: bool,
    /// A submenu waiting to open or close until the pointer rests.
    hover_task: Option<Task<()>>,
    /// Opened by holding a button down: releasing that press over an item chooses it (until the next press).
    release_chooses: bool,
}

impl EventEmitter<MenuEvent> for PopupMenu {}

impl Focusable for PopupMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PopupMenu {
    fn new(entries: Vec<MenuEntry>, layer: Layer, role: MenuRole, cx: &mut Context<Self>) -> Self {
        PopupMenu {
            entries: Rc::new(entries),
            focus: cx.focus_handle(),
            layer,
            hovered: None,
            choice: 0,
            sub: None,
            min_width: None,
            max_height: None,
            scroll: ScrollHandle::new(),
            role,
            pointer_inside: false,
            hover_task: None,
            release_chooses: false,
        }
    }

    /// Creates a menu with `entries`, opened from something on layer `opener`, and gives it the keyboard focus.
    pub fn open(
        entries: Vec<MenuEntry>,
        opener: Layer,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<PopupMenu> {
        let menu = cx.new(|cx| PopupMenu::new(entries, opener.popup(), MenuRole::Popup, cx));
        let focus = menu.read(cx).focus.clone();
        window.focus(&focus, cx);
        menu
    }

    /// `menu` as a popup placed by `placement`, on its own layer; a child of the element that opened it.
    pub fn placed(menu: &Entity<PopupMenu>, placement: Placement, cx: &App) -> Popup {
        popup(placement, menu.read(cx).layer, menu.clone())
    }

    /// At least `size.width` wide; scrolls beyond `size.max_height`.
    pub fn set_size(&mut self, size: MenuSize) {
        self.min_width = Some(size.width);
        self.max_height = size.max_height;
    }

    /// A menu of a menu bar: Left / Right report [`MenuEvent::Neighbor`], Esc [`MenuEvent::Escape`].
    pub fn set_bar_menu(&mut self) {
        self.role = MenuRole::BarMenu;
    }

    /// Opened while a button is held down: releasing over an item chooses it, like a browser's history menu.
    pub fn choose_on_release(&mut self) {
        self.release_chooses = true;
    }

    /// Highlights entry `index` (the current item of a picker).
    pub fn highlight(&mut self, index: usize) {
        self.hovered = Some(index);
        // A row of choices starts at its first choice that can be chosen.
        if let Some(MenuEntry::Choices { choices, .. }) = self.entries.get(index) {
            self.choice = choices.iter().position(|c| c.enabled).unwrap_or(0);
        }
        self.scroll.scroll_to_item(index);
    }

    /// Highlights the first entry that can be chosen (a menu opened by keyboard).
    pub fn highlight_first(&mut self, cx: &mut Context<Self>) {
        self.step(Move::First, 1, cx);
    }

    /// The submenu named `key` gets `entries` (pruned like the menu's own), also in its open menu; a menu without
    /// that submenu stays as it is.
    pub fn replace_submenu(
        &mut self,
        key: SubmenuKey,
        entries: Vec<MenuEntry>,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self
            .entries
            .iter()
            .position(|e| matches!(e, MenuEntry::Submenu(submenu) if submenu.key == Some(key)))
        else {
            return;
        };
        let entries = prune(entries);
        if let Some(MenuEntry::Submenu(submenu)) = Rc::make_mut(&mut self.entries).get_mut(index) {
            submenu.entries = entries.clone();
        }
        if let Some(open) = self.sub.as_ref().filter(|open| open.entry == index) {
            open.menu.update(cx, |sub, cx| sub.set_entries(entries, cx));
        }
        cx.notify();
    }

    /// Shows `entries` instead of the menu's; the highlight stays on its row while there is one.
    fn set_entries(&mut self, entries: Vec<MenuEntry>, cx: &mut Context<Self>) {
        self.hovered = self
            .hovered
            .filter(|&i| entries.get(i).is_some_and(MenuEntry::selectable));
        self.choice = 0;
        self.sub = None;
        self.hover_task = None;
        self.entries = Rc::new(entries);
        cx.notify();
    }

    /// The pointer entered (`true`) or left the menu.
    pub(crate) fn pointer_over(&mut self, over: bool) {
        self.pointer_inside = over;
    }

    /// A press inside the menu: releasing it chooses nothing by itself.
    pub(crate) fn press(&mut self) {
        self.release_chooses = false;
    }

    /// The press that opened the menu was released over entry `index`: it chooses, once.
    pub(crate) fn release(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.release_chooses) {
            self.choose(index, window, cx);
        }
    }

    /// A press outside the menu closes it, unless a submenu is open (the submenu decides).
    pub(crate) fn press_outside(&mut self, cx: &mut Context<Self>) {
        if self.sub.is_none() {
            cx.emit(MenuEvent::Dismissed)
        }
    }

    pub(crate) fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.entries.get(index) {
            Some(MenuEntry::Item(item)) => {
                if let Some(action) = item.action().cloned() {
                    cx.emit(MenuEvent::Dismissed);
                    action(window, cx);
                }
            }
            Some(MenuEntry::Submenu(_)) => self.open_sub(index, window, cx),
            Some(MenuEntry::Choices { choices, .. }) => {
                if let Some(choice) = choices.get(self.choice).filter(|c| c.enabled) {
                    let action = choice.action.clone();
                    cx.emit(MenuEvent::Dismissed);
                    action(window, cx);
                }
            }
            Some(MenuEntry::Header { .. } | MenuEntry::Separator) | None => {}
        }
    }

    /// A middle click on entry `index`: an item's middle action runs and the menu closes.
    pub(crate) fn middle_click(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(MenuEntry::Item(item)) = self.entries.get(index)
            && let Some(middle) = item.middle.clone()
        {
            cx.emit(MenuEvent::Dismissed);
            middle(window, cx);
        }
    }

    /// The pointer is over choice `choice` of the row of choices `index`.
    pub(crate) fn hover_choice(
        &mut self,
        index: usize,
        choice: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.hover(index, window, cx);
        self.choice = choice;
    }

    /// A click on choice `choice` of the row of choices `index`.
    pub(crate) fn choose_choice(
        &mut self,
        index: usize,
        choice: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.hovered = Some(index);
        self.choice = choice;
        self.choose(index, window, cx);
    }

    /// Left or Right in a row of choices: the highlight goes to the next choice that way that can be chosen;
    /// `false` when the highlighted entry is no such row or has no further choice that way.
    fn step_choice(&mut self, direction: Direction, cx: &mut Context<Self>) -> bool {
        let Some(MenuEntry::Choices { choices, .. }) =
            self.hovered.and_then(|i| self.entries.get(i))
        else {
            return false;
        };
        let next = match direction {
            Direction::Next => (self.choice + 1..choices.len()).find(|&j| choices[j].enabled),
            Direction::Previous => (0..self.choice.min(choices.len()))
                .rev()
                .find(|&j| choices[j].enabled),
        };
        let Some(next) = next else { return false };
        self.choice = next;
        cx.notify();
        true
    }

    pub(crate) fn open_sub(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.hover_task = None;
        if self.sub.as_ref().is_some_and(|open| open.entry == index) {
            return;
        }
        let Some(MenuEntry::Submenu(submenu)) = self.entries.get(index) else {
            return;
        };
        // The submenu gets copies of the entries, which share the actions (menus are small).
        let copy = submenu.entries.clone();
        let layer = self.layer.popup();
        let sub = cx.new(|cx| PopupMenu::new(copy, layer, MenuRole::Submenu, cx));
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
            MenuEvent::Neighbor(direction) => {
                if this.role.passes_neighbor() {
                    cx.emit(MenuEvent::Neighbor(*direction));
                }
            }
        })
        .detach();
        self.sub = Some(OpenSubmenu {
            entry: index,
            menu: sub,
        });
        cx.notify();
    }

    /// The pointer rests on entry `index`: a submenu entry opens its submenu, any other entry closes the open one,
    /// after the host's hover delay, and not while the pointer is inside the open submenu.
    pub(crate) fn hover(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.hovered = Some(index);
        cx.notify();
        let opens = matches!(self.entries.get(index), Some(MenuEntry::Submenu(_)));
        let open_here = self.sub.as_ref().is_some_and(|open| open.entry == index);
        if open_here || (!opens && self.sub.is_none()) {
            self.hover_task = None;
            return;
        }
        let delay = host(cx).metrics(window, cx).hover_delay;
        self.hover_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.hover_rested(index, opens, window, cx)
            });
        }));
    }

    fn hover_rested(
        &mut self,
        index: usize,
        opens: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.hover_task = None;
        if self.hovered != Some(index) {
            return;
        }
        // The pointer went on into the open submenu: it stays, its entry highlighted.
        if let Some(open) = &self.sub
            && open.menu.read(cx).pointer_inside
        {
            self.hovered = Some(open.entry);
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

    /// Moves the highlight over the entries that can be chosen; Up and Down wrap around, Page Up and Page
    /// Down go `page` rows.
    fn step(&mut self, mv: Move, page: usize, cx: &mut Context<Self>) {
        // The keyboard moves on: a submenu the pointer opened closes.
        self.hover_task = None;
        self.sub = None;
        let rows = Rows::wrapping(self.entries.len(), page);
        if let Some(i) = rows.target(self.hovered, mv, |i| self.entries[i].selectable()) {
            self.highlight(i);
        }
        cx.notify();
    }

    pub(crate) fn key_down(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(mv) = Move::of_keystroke(&e.keystroke) {
            let page = page_rows(
                self.scroll.bounds().size.height,
                host(cx).metrics(window, cx).row_height,
            );
            self.step(mv, page, cx);
            cx.stop_propagation();
            return;
        }
        let submenu = self
            .hovered
            .filter(|&i| matches!(self.entries[i], MenuEntry::Submenu(_)));
        match MenuKey::of(&e.keystroke) {
            Some(MenuKey::Enter | MenuKey::Space) => {
                if let Some(i) = self.hovered {
                    self.choose(i, window, cx);
                    self.enter_sub(window, cx);
                }
            }
            Some(MenuKey::Right) if submenu.is_some() => {
                if let Some(i) = submenu {
                    self.open_sub(i, window, cx);
                    self.enter_sub(window, cx);
                }
            }
            Some(MenuKey::Right) if self.step_choice(Direction::Next, cx) => {}
            Some(MenuKey::Left) if self.step_choice(Direction::Previous, cx) => {}
            Some(MenuKey::Right) => match self.role.right() {
                Some(event) => cx.emit(event),
                None => return,
            },
            Some(MenuKey::Left) => match self.role.left() {
                Some(event) => cx.emit(event),
                None => return,
            },
            Some(MenuKey::Escape) => cx.emit(self.role.escape()),
            // Tab stays in the menu: it must not move the focus behind it.
            Some(MenuKey::Tab) => {}
            None => return,
        }
        cx.stop_propagation();
    }

    /// The open submenu takes the keyboard, its first entry highlighted.
    fn enter_sub(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = &self.sub {
            let focus = open.menu.read(cx).focus.clone();
            if !focus.is_focused(window) {
                open.menu.update(cx, |sub, cx| sub.highlight_first(cx));
                window.focus(&focus, cx);
            }
        }
    }
}
