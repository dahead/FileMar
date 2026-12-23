//! A field drawn in a test window, with its context menu.

use super::{InputEvent, TextInput};
use gpui::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    Modifiers, MouseButton, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, point, px, size,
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

/// Two fields in a dialog's area 100 px high: one at its top, one 250 px further down, out of view.
struct Scrolled {
    trap: gpui_focus::FocusTrap,
    area: gpui::ScrollHandle,
    fields: [Entity<TextInput>; 2],
}

impl Render for Scrolled {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let [first, last] = self.fields.clone();
        let field = |field| div().flex().flex_none().w(px(300.)).h(px(24.)).child(field);
        let area = gpui_scroll_area::scroll_area(
            "area",
            &self.area,
            gpui_scroll_area::ScrollAxes::Vertical,
            gpui_scroll_area::ScrollbarColors::default(),
        )
        .flex()
        .flex_col()
        .h(px(100.))
        .child(field(first))
        .child(div().h(px(250.)).flex_none())
        .child(field(last));
        self.trap.around(div()).size_full().child(area)
    }
}

#[gpui::test]
fn a_field_reached_by_tab_is_moved_into_view(cx: &mut TestAppContext) {
    cx.update(gpui_focus::init);
    let window = cx.open_window(size(px(800.), px(600.)), |window, cx| Scrolled {
        trap: gpui_focus::FocusTrap::new(cx),
        area: gpui::ScrollHandle::new(),
        fields: [
            cx.new(|cx| TextInput::new(window, cx)),
            cx.new(|cx| TextInput::new(window, cx)),
        ],
    });
    let scrolled = window.root(cx).expect("the window's view");
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    let [first, last] = scrolled.read_with(&cx, |s, _| s.fields.clone());
    cx.update(|window, cx| window.focus(&first.focus_handle(cx), cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    cx.update(|window, cx| assert!(last.focus_handle(cx).is_focused(window)));
    // The area scrolls to its end: 24 + 250 + 24 - 100.
    scrolled.read_with(&cx, |s, _| assert_eq!(s.area.offset().y, px(-198.)));
}

/// A view with a paragraph in a narrow column.
struct Column {
    field: Entity<TextInput>,
    events: Vec<InputEvent>,
}

impl Render for Column {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            div()
                .w(px(120.))
                .flex()
                .child(self.field.clone())
                .debug_selector(|| "column".into()),
        )
    }
}

/// A window with a paragraph holding `text`, the caret at its end.
fn column(text: &str, cx: &mut TestAppContext) -> (Entity<Column>, VisualTestContext) {
    let text = text.to_string();
    let window = cx.open_window(size(px(800.), px(600.)), move |window, cx| {
        let field = cx.new(|cx| {
            let mut field = TextInput::new(window, cx).paragraph();
            field.options_mut().forward_keys = true;
            field.set_text(text, cx);
            field
        });
        cx.subscribe(&field, |column: &mut Column, _, e: &InputEvent, _| {
            column.events.push(e.clone())
        })
        .detach();
        window.focus(&field.focus_handle(cx), cx);
        Column {
            field,
            events: Vec::new(),
        }
    });
    let column = window.root(cx).unwrap();
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    (column, cx)
}

#[gpui::test]
fn a_paragraph_is_as_tall_as_its_rows(cx: &mut TestAppContext) {
    let (_, mut short) = column("one", cx);
    let one = short.debug_bounds("column").unwrap().size.height;
    let (_, mut long) = column("one two three four five six seven eight nine ten", cx);
    let many = long.debug_bounds("column").unwrap().size.height;
    assert!(many >= one * 2., "{many} against {one}");
}

#[gpui::test]
fn up_moves_between_the_rows_and_leaves_from_the_first(cx: &mut TestAppContext) {
    let (column, mut cx) = column("one two three four five six seven eight nine ten", cx);
    cx.simulate_keystrokes("up");
    column.read_with(&cx, |column, _| assert!(column.events.is_empty()));
    cx.simulate_input("X");
    let text = column.read_with(&cx, |column, cx| column.field.read(cx).text().to_owned());
    assert!(text.contains('X') && !text.ends_with('X'), "{text}");
    cx.simulate_keystrokes("up up up up up up up up up up");
    column.read_with(&cx, |column, _| {
        assert!(
            column
                .events
                .iter()
                .any(|e| matches!(e, InputEvent::Key(super::ForwardedKey::Up)))
        );
    });
}
