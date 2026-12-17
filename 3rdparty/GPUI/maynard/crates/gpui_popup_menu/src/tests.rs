//! A menu drawn in a test window and worked by keyboard and pointer.

use super::{Direction, MenuEntry, MenuEvent, MenuItem, PopupMenu, Submenu};
use gpui::{
    Context, Entity, IntoElement, Modifiers, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use gpui_popup::{Layer, Placement};
use std::cell::RefCell;
use std::rc::Rc;

/// The owner of an open menu: it draws the menu at a point and notes what the menu tells it.
struct Owner {
    menu: Option<Entity<PopupMenu>>,
    events: Vec<MenuEvent>,
}

impl Render for Owner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(
            self.menu
                .as_ref()
                .map(|menu| PopupMenu::placed(menu, Placement::At(point(px(100.), px(100.))), cx)),
        )
    }
}

/// What the test's items did, in order.
type Chosen = Rc<RefCell<Vec<&'static str>>>;

fn item(label: &'static str, chosen: &Chosen) -> MenuEntry {
    let chosen = chosen.clone();
    MenuItem::new(label, move |_, _| chosen.borrow_mut().push(label)).into()
}

/// Opens `entries` in a new window; `bar` makes it a menu of a menu bar.
fn open(
    entries: Vec<MenuEntry>,
    bar: bool,
    cx: &mut TestAppContext,
) -> (Entity<Owner>, VisualTestContext) {
    let window = cx.open_window(size(px(800.), px(600.)), |window, cx| {
        let menu = PopupMenu::open(entries, Layer::WINDOW, window, cx);
        if bar {
            menu.update(cx, |menu, _| menu.set_bar_menu());
        }
        cx.subscribe(&menu, |owner: &mut Owner, _, e: &MenuEvent, cx| {
            owner.events.push(*e);
            if *e == MenuEvent::Dismissed {
                owner.menu = None;
            }
            cx.notify();
        })
        .detach();
        Owner {
            menu: Some(menu),
            events: Vec::new(),
        }
    });
    let owner = window.root(cx).expect("the window's view");
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (owner, cx)
}

#[gpui::test]
fn the_keyboard_passes_over_disabled_items_and_enter_chooses(cx: &mut TestAppContext) {
    let chosen = Chosen::default();
    let entries = vec![
        item("first", &chosen),
        MenuItem::new("off", |_, _| {}).enabled(false).into(),
        MenuEntry::Separator,
        item("last", &chosen),
    ];
    let (owner, mut cx) = open(entries, false, cx);
    cx.simulate_keystrokes("down down enter");
    assert_eq!(*chosen.borrow(), ["last"]);
    owner.read_with(&cx, |owner, _| {
        assert_eq!(owner.events, [MenuEvent::Dismissed]);
        assert!(owner.menu.is_none());
    });
}

#[gpui::test]
fn up_from_the_first_item_wraps_to_the_last(cx: &mut TestAppContext) {
    let chosen = Chosen::default();
    let entries = vec![item("first", &chosen), item("last", &chosen)];
    let (_, mut cx) = open(entries, false, cx);
    cx.simulate_keystrokes("down up enter");
    assert_eq!(*chosen.borrow(), ["last"]);
}

#[gpui::test]
fn right_opens_a_submenu_and_left_closes_only_it(cx: &mut TestAppContext) {
    let chosen = Chosen::default();
    let entries = vec![
        Submenu::new("more", vec![item("inner", &chosen)]).into(),
        item("outer", &chosen),
    ];
    let (owner, mut cx) = open(entries, false, cx);
    cx.simulate_keystrokes("down right");
    let menu = owner.read_with(&cx, |owner, _| owner.menu.clone().expect("still open"));
    assert!(menu.read_with(&cx, |menu, _| menu.sub.is_some()));

    cx.simulate_keystrokes("left");
    assert!(menu.read_with(&cx, |menu, _| menu.sub.is_none()));
    owner.read_with(&cx, |owner, _| assert!(owner.events.is_empty()));

    cx.simulate_keystrokes("right enter");
    assert_eq!(*chosen.borrow(), ["inner"]);
    owner.read_with(&cx, |owner, _| {
        assert_eq!(owner.events, [MenuEvent::Dismissed]);
    });
}

#[gpui::test]
fn a_menu_bars_menu_reports_its_neighbors_and_esc(cx: &mut TestAppContext) {
    let chosen = Chosen::default();
    let (owner, mut cx) = open(vec![item("a", &chosen)], true, cx);
    cx.simulate_keystrokes("left right escape");
    owner.read_with(&cx, |owner, _| {
        assert_eq!(
            owner.events,
            [
                MenuEvent::Neighbor(Direction::Previous),
                MenuEvent::Neighbor(Direction::Next),
                MenuEvent::Escape,
            ]
        );
    });
}

#[gpui::test]
fn a_press_outside_closes_the_menu(cx: &mut TestAppContext) {
    let chosen = Chosen::default();
    let (owner, mut cx) = open(vec![item("a", &chosen)], false, cx);
    cx.simulate_click(point(px(700.), px(500.)), Modifiers::none());
    owner.read_with(&cx, |owner, _| {
        assert_eq!(owner.events, [MenuEvent::Dismissed]);
    });
    assert!(chosen.borrow().is_empty());
}

#[gpui::test]
fn a_submenu_opens_beside_its_row_on_a_layer_over_its_menu(cx: &mut TestAppContext) {
    let chosen = Chosen::default();
    let inner = MenuItem::new("inner", |_, _| {});
    let entries = vec![
        Submenu::new("more", vec![inner.into()]).into(),
        item("outer", &chosen),
    ];
    let (owner, mut cx) = open(entries, false, cx);
    cx.simulate_keystrokes("down right");
    let menu = owner.read_with(&cx, |owner, _| owner.menu.clone().expect("still open"));
    let (layer, sub_layer, menu_bounds, sub_bounds) = menu.read_with(&cx, |menu, cx| {
        let sub = &menu.sub.as_ref().expect("the submenu is open").menu;
        (
            menu.layer,
            sub.read(cx).layer,
            menu.scroll.bounds(),
            sub.read(cx).scroll.bounds(),
        )
    });
    assert_eq!(sub_layer, layer.popup());
    assert!(sub_bounds.left() >= menu_bounds.right());
    assert_eq!(sub_bounds.top(), menu_bounds.top());
}
