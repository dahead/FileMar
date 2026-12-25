//! Drop-down (combo box): a button showing the current choice with a chevron; a click opens a [`PopupMenu`] with
//! the options (check mark on the current one) right below the button, or above it where there is no room below, on
//! the popup layer of the dialog it is in. The owner keeps one [`DropdownSlot`] for
//! all its drop-downs (only one menu is open at a time), keyed by its own enum of drop-downs, and passes its
//! [`DropdownSlot::view`] to [`dropdown`]. A drop-down's element id comes from its key.

use filemar_i18n::{Choice, t};
use filemar_ui_base::theme::look::{Dress as _, DressControl as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, App, Context, ElementId, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_focus::PreviousFocus;
use gpui_popup::{Align, Beside, Placement, Side};
use gpui_popup_menu::{MenuEntry, MenuEvent, MenuItem, PopupMenu};
use std::rc::Rc;
use std::sync::Arc;

/// What tells an owner's drop-downs apart: its own enum of them. The element id of a drop-down's button comes from
/// its key, so two keys must give two ids.
pub(crate) trait MenuKey: Clone + PartialEq + Into<ElementId> + 'static {}

impl<K: Clone + PartialEq + Into<ElementId> + 'static> MenuKey for K {}

/// The open drop-down menu of a view: which drop-down (by key) and its menu.
pub(crate) struct DropdownSlot<K> {
    open: Option<(K, Entity<PopupMenu>, Subscription)>,
}

impl<K> Default for DropdownSlot<K> {
    fn default() -> Self {
        DropdownSlot { open: None }
    }
}

impl<K: MenuKey> DropdownSlot<K> {
    /// Opens the menu of drop-down `key` with `entries`; `slot` finds this slot in the owner `V`.
    pub(crate) fn open<V: 'static>(
        this: &mut V,
        key: K,
        entries: Vec<MenuEntry>,
        slot: fn(&mut V) -> &mut DropdownSlot<K>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) {
        let previous = PreviousFocus::remember(window, cx);
        let menu = PopupMenu::open(entries, super::modal::layer(), window, cx);
        let sub = cx.subscribe_in(&menu, window, move |this, menu, _: &MenuEvent, window, cx| {
            slot(this).open = None;
            // The keyboard focus goes back where it was, unless the chosen entry moved it elsewhere.
            let _ = previous.restore(&menu.read(cx).focus_handle(cx), window, cx);
            cx.notify();
        });
        slot(this).open = Some((key, menu, sub));
        cx.notify();
    }

    /// Which menu is open, for building drop-downs while the slot's owner is borrowed elsewhere.
    pub(crate) fn view(&self) -> OpenMenu<K> {
        OpenMenu(self.open.as_ref().map(|(k, menu, _)| (k.clone(), menu.clone())))
    }
}

/// The open drop-down of a [`DropdownSlot`] (key and menu), cheap to clone.
#[derive(Clone)]
pub(crate) struct OpenMenu<K>(Option<(K, Entity<PopupMenu>)>);

impl<K: MenuKey> OpenMenu<K> {
    fn menu_for(&self, key: &K) -> Option<Entity<PopupMenu>> {
        self.0.as_ref().filter(|(k, _)| k == key).map(|(_, menu)| menu.clone())
    }
}

/// Menu entries for every value of `T`, worded by its label, with a check mark on `current`; `on_pick` gets the
/// chosen value.
pub(crate) fn choice_entries<T: Choice>(
    current: T,
    on_pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Vec<MenuEntry> {
    value_entries(T::ALL.iter().copied(), |v| t(v.label()).into(), &current, on_pick)
}

/// Menu entries for `values` (a set known only while the program runs, or named the same in every language), each
/// worded by `label`, with a check mark on `current`; `on_pick` gets the chosen value.
pub(crate) fn value_entries<T: Clone + PartialEq + 'static>(
    values: impl IntoIterator<Item = T>,
    label: impl Fn(&T) -> SharedString,
    current: &T,
    on_pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Vec<MenuEntry> {
    let on_pick = Rc::new(on_pick);
    values
        .into_iter()
        .map(|v| {
            let (checked, on_pick) = (v == *current, on_pick.clone());
            MenuItem::new(label(&v), move |window, cx| on_pick(v.clone(), window, cx)).checked(checked).into()
        })
        .collect()
}

/// A drop-down `width` wide showing `label`. A click builds the entries with `entries` and opens them below.
// The owner's slot, its accessor and the entry builder are separate on purpose: the slot is read while rendering,
// the accessor and builder run later in the click handler.
#[allow(
    clippy::too_many_arguments,
    reason = "a paint helper gets each value it draws with; a struct for one call site would add nothing"
)]
pub(crate) fn dropdown<V: 'static, K: MenuKey>(
    slot: &OpenMenu<K>,
    key: K,
    label: impl Into<SharedString>,
    width: f32,
    p: &Palette,
    accessor: fn(&mut V) -> &mut DropdownSlot<K>,
    entries: impl Fn(&mut App) -> Vec<MenuEntry> + 'static,
    cx: &mut Context<V>,
) -> AnyElement {
    /// Width of the end with the arrow.
    const ARROW_END: f32 = 22.0;
    let end = p.surface(Part::DropDownEnd, State::Rest);
    let menu = slot.menu_for(&key);
    let open = menu.is_some();
    let click_key = key.clone();
    let id = ElementId::NamedChild(Arc::new(key.into()), "dropdown".into());
    let button = div()
        .id(id.clone())
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .w(px(width))
        .h(px(p.look.sizes().push_button))
        .pl(px(10.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .border_1()
        .dress_as(Part::DropDown, if open { State::Focused } else { State::Rest }, p)
        .child(div().flex_1().overflow_hidden().whitespace_nowrap().text_ellipsis().child(label.into()))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .h_full()
                .w(px(ARROW_END))
                .dress(&end)
                .child(crate::toolbar::glyphs::icon(p.look.drop_mark().into(), end.ink_or(p.text), false)),
        );
    let button =
        super::focus::control(id, button, super::Kind::Button, p).on_click(cx.listener(move |this, _, window, cx| {
            let entries = entries(cx);
            DropdownSlot::open(this, click_key.clone(), entries, accessor, window, cx);
        }));
    with_menu(button, menu, cx)
}

/// A button (`button`, already styled, with its id) that opens a menu below itself, like a drop-down: the "…"
/// buttons of list rows and "Move to window".
pub(crate) fn menu_button<V: 'static, K: MenuKey>(
    slot: &OpenMenu<K>,
    key: K,
    button: super::Control,
    accessor: fn(&mut V) -> &mut DropdownSlot<K>,
    entries: impl Fn(&mut App) -> Vec<MenuEntry> + 'static,
    cx: &mut Context<V>,
) -> AnyElement {
    let menu = slot.menu_for(&key);
    let button = button.on_click(cx.listener(move |this, _, window, cx| {
        let entries = entries(cx);
        DropdownSlot::open(this, key.clone(), entries, accessor, window, cx);
    }));
    with_menu(button, menu, cx)
}

/// Room between a drop-down's button and its open menu.
const MENU_GAP: Pixels = px(2.0);

/// Where a button's menu opens: below the button, `gap` away, lined up with its left edge (above it where there is
/// no room below).
pub(crate) const fn below(gap: Pixels) -> Placement {
    Placement::Beside(Beside { side: Side::Below, align: Align::Start, gap })
}

/// `button` with its open `menu` below it.
fn with_menu(button: impl IntoElement, menu: Option<Entity<PopupMenu>>, cx: &App) -> AnyElement {
    div()
        .relative()
        .flex_none()
        .child(button)
        .when_some(menu, |d, menu| d.child(PopupMenu::placed(&menu, below(MENU_GAP), cx)))
        .into_any_element()
}
