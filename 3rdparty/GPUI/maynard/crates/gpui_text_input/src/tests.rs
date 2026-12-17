//! A field drawn in a test window, with its context menu.

use super::{InputEvent, TextInput};
use gpui::{
    AppContext as _, Context, Entity, Focusable as _, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, point,
    px, size,
};
use gpui_popup::Layer;

/// A view with one field in its top left corner, noting what the field tells it.
struct Form {
    field: Entity<TextInput>,
    events: Vec<InputEvent>,
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            div()
                .flex()
                .w(px(300.))
                .h(px(24.))
                .child(self.field.clone()),
        )
    }
}

/// A window with a field holding `text`, on `layer`.
fn form(text: &str, layer: Layer, cx: &mut TestAppContext) -> (Entity<Form>, VisualTestContext) {
    let text = text.to_string();
    let window = cx.open_window(size(px(800.), px(600.)), move |window, cx| {
        let field = cx.new(|cx| {
            let mut field = TextInput::new(window, cx).on_layer(layer);
            field.set_text(text, cx);
            field
        });
        cx.subscribe(&field, |form: &mut Form, _, e: &InputEvent, _| {
            form.events.push(e.clone())
        })
        .detach();
        Form {
            field,
            events: Vec::new(),
        }
    });
    let form = window.root(cx).expect("the window's view");
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (form, cx)
}

fn right_click(cx: &mut VisualTestContext) {
    let at = point(px(250.), px(12.));
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn a_right_click_opens_the_menu_with_the_keyboard(cx: &mut TestAppContext) {
    let (form, mut cx) = form("hello", Layer::WINDOW.dialog(), cx);
    right_click(&mut cx);
    let field = form.read_with(&cx, |form, _| form.field.clone());
    let menu = field.read_with(&cx, |field, _| field.menu().map(|open| open.menu.clone()));
    let menu = menu.expect("the menu is open");
    cx.update(|window, cx| {
        assert!(menu.focus_handle(cx).is_focused(window));
    });
}

#[gpui::test]
fn esc_closes_the_menu_and_the_field_keeps_the_keyboard(cx: &mut TestAppContext) {
    let (form, mut cx) = form("hello", Layer::WINDOW, cx);
    right_click(&mut cx);
    cx.simulate_keystrokes("escape");
    let field = form.read_with(&cx, |form, _| form.field.clone());
    assert!(field.read_with(&cx, |field, _| field.menu().is_none()));
    cx.update(|window, cx| {
        assert!(field.focus_handle(cx).is_focused(window));
    });
    form.read_with(&cx, |form, _| {
        assert!(
            !form.events.iter().any(|e| matches!(e, InputEvent::Blur)),
            "the field was never left"
        );
    });
}

#[gpui::test]
fn choosing_select_all_selects_the_text(cx: &mut TestAppContext) {
    let (form, mut cx) = form("hello", Layer::WINDOW, cx);
    right_click(&mut cx);
    // Up from no highlight goes to the last entry: Select all.
    cx.simulate_keystrokes("up enter");
    let field = form.read_with(&cx, |form, _| form.field.clone());
    field.read_with(&cx, |field, _| {
        assert_eq!(field.selection(), 0..5);
        assert!(field.menu().is_none());
    });
}
