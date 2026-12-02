//! Drop-down (combo box): a button showing the current choice with a chevron; a click opens a [`PopupMenu`] with
//! the options (check mark on the current one) right below the button. The owner keeps one [`DropdownSlot`] for
//! all its drop-downs (only one menu is open at a time) and passes its [`DropdownSlot::view`] to [`dropdown`].

use super::menu::{MenuEntry, MenuEvent, PopupMenu};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, App, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, anchored, deferred, div,
    prelude::FluentBuilder as _, px,
};
use std::rc::Rc;

/// The open drop-down menu of a view: which drop-down (by key) and its menu.
#[derive(Default)]
pub(crate) struct DropdownSlot {
    open: Option<(SharedString, Entity<PopupMenu>, Subscription)>,
}

impl DropdownSlot {
    /// Opens the menu of drop-down `key` with `entries`; `slot` finds this slot in the owner `V`.
    pub(crate) fn open<V: 'static>(
        this: &mut V,
        key: SharedString,
        entries: Vec<MenuEntry>,
        slot: fn(&mut V) -> &mut DropdownSlot,
        window: &mut Window,
        cx: &mut Context<V>,
    ) {
        let before = window.focused(cx);
        let menu = PopupMenu::open(entries, window, cx);
        let sub = cx.subscribe_in(&menu, window, move |this, menu, _: &MenuEvent, window, cx| {
            slot(this).open = None;
            // The keyboard focus goes back where it was, unless the chosen entry moved it elsewhere.
            let own = menu.read(cx).focus_handle(cx);
            if let Some(before) = &before
                && window.focused(cx).is_none_or(|f| f == own)
            {
                window.focus(before, cx);
            }
            cx.notify();
        });
        slot(this).open = Some((key, menu, sub));
        cx.notify();
    }

    /// Which menu is open, for building drop-downs while the slot's owner is borrowed elsewhere.
    pub(crate) fn view(&self) -> OpenMenu {
        OpenMenu(self.open.as_ref().map(|(k, menu, _)| (k.clone(), menu.clone())))
    }
}

/// The open drop-down of a [`DropdownSlot`] (key and menu), cheap to clone.
#[derive(Clone, Default)]
pub(crate) struct OpenMenu(Option<(SharedString, Entity<PopupMenu>)>);

impl OpenMenu {
    fn menu_for(&self, key: &str) -> Option<Entity<PopupMenu>> {
        self.0.as_ref().filter(|(k, _)| k.as_ref() == key).map(|(_, menu)| menu.clone())
    }
}

/// Menu entries for `options` with a check mark on `current`; `on_pick` gets the chosen value.
pub(crate) fn choice_entries<T: Copy + PartialEq + 'static>(
    options: &[(T, SharedString)],
    current: T,
    on_pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Vec<MenuEntry> {
    let on_pick = Rc::new(on_pick);
    options
        .iter()
        .map(|(v, label)| {
            let (v, on_pick) = (*v, on_pick.clone());
            MenuEntry::item(label.clone(), move |window, cx| on_pick(v, window, cx)).checked(v == current)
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
pub(crate) fn dropdown<V: 'static>(
    slot: &OpenMenu,
    key: impl Into<SharedString>,
    label: impl Into<SharedString>,
    width: f32,
    p: &Palette,
    accessor: fn(&mut V) -> &mut DropdownSlot,
    entries: impl Fn(&mut App) -> Vec<MenuEntry> + 'static,
    cx: &mut Context<V>,
) -> AnyElement {
    let key = key.into();
    let menu = slot.menu_for(&key);
    let open = menu.is_some();
    let click_key = key.clone();
    let id = gpui::ElementId::from(SharedString::from(format!("dropdown-{key}")));
    let button = div()
        .id(id.clone())
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .w(px(width))
        .h(px(m::CONTROL_HEIGHT))
        .px(px(10.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .bg(mix(p.layer, p.text, 0.04))
        .border_1()
        .border_color(if open { p.accent } else { mix(p.divider, p.text, 0.12) })
        .hover(|s| s.bg(mix(p.layer, p.text, 0.08)))
        .child(div().flex_1().overflow_hidden().whitespace_nowrap().text_ellipsis().child(label.into()))
        .child(div().text_color(p.text_secondary).child("⌄"));
    let button =
        super::focus::control(id, button, super::Kind::Button, p).on_click(cx.listener(move |this, _, window, cx| {
            let entries = entries(cx);
            DropdownSlot::open(this, click_key.clone(), entries, accessor, window, cx);
        }));
    with_menu(button, menu, m::CONTROL_HEIGHT + 2.0, width)
}

/// A button (`button`, already styled, with its id) that opens a menu below itself, like a drop-down: the "…"
/// buttons of list rows and "Move to window".
pub(crate) fn menu_button<V: 'static>(
    slot: &OpenMenu,
    key: impl Into<SharedString>,
    button: super::Control,
    height: f32,
    accessor: fn(&mut V) -> &mut DropdownSlot,
    entries: impl Fn(&mut App) -> Vec<MenuEntry> + 'static,
    cx: &mut Context<V>,
) -> AnyElement {
    let key = key.into();
    let menu = slot.menu_for(&key);
    let button = button.on_click(cx.listener(move |this, _, window, cx| {
        let entries = entries(cx);
        DropdownSlot::open(this, key.clone(), entries, accessor, window, cx);
    }));
    with_menu(button, menu, height + 2.0, 0.0)
}

/// `button` with the open `menu` anchored `top` below its top left corner.
fn with_menu(button: impl IntoElement, menu: Option<Entity<PopupMenu>>, top: f32, min_width: f32) -> AnyElement {
    div()
        .relative()
        .flex_none()
        .child(button)
        .when_some(menu, |d, menu| {
            d.child(
                div().absolute().top(px(top)).left_0().min_w(px(min_width)).child(
                    deferred(anchored().snap_to_window_with_margin(px(4.0)).child(menu))
                        .with_priority(super::modal::DIALOG_PRIORITY + 1),
                ),
            )
        })
        .into_any_element()
}
