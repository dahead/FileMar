//! What is to be seen on the monitor and on the note.

use gpui::{
    AnyView, App, ClickEvent, Context, Entity, Pixels, Render, ScrollHandle, SharedString, Size,
    Window, div, prelude::*, px, rgb, size,
};
use gpui_scroll_area::{ScrollAxes, ScrollbarColors, scroll_area};
use gpui_text_input::TextInput;

/// A list of files with a filter, a button and a tooltip.
pub(crate) struct Screen {
    filter: Entity<TextInput>,
    list: ScrollHandle,
    chosen: Option<usize>,
    presses: usize,
}

impl Screen {
    pub(crate) const SIZE: Size<Pixels> = size(px(960.), px(600.));
    const FILES: usize = 40;

    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| TextInput::new(window, cx).with_placeholder("Filter"));
        cx.observe(&filter, |_, _, cx| cx.notify()).detach();
        Self {
            filter,
            list: ScrollHandle::new(),
            chosen: None,
            presses: 0,
        }
    }

    fn press(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.presses += 1;
        cx.notify();
    }
}

impl Render for Screen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let filter = self.filter.read(cx).text().to_lowercase();
        let files = (1..=Self::FILES)
            .map(|number| (number, format!("Document {number}.txt")))
            .filter(|(_, name)| name.to_lowercase().contains(&filter))
            .map(|(number, name)| {
                div()
                    .id(number)
                    .flex_none()
                    .px_4()
                    .py_1()
                    .when(self.chosen == Some(number), |row| row.bg(rgb(0x2f6fb5)))
                    .hover(|row| row.bg(rgb(0x35506e)))
                    .on_click(cx.listener(move |screen, _, _, cx| {
                        screen.chosen = Some(number);
                        cx.notify();
                    }))
                    .child(name)
            });
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .bg(rgb(0x1d2733))
            // The wheel scrolls the list and does not move the viewer.
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .text_color(rgb(0xe8edf2))
            .text_size(px(24.))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(rgb(0x101820))
                            .child(self.filter.clone()),
                    )
                    .child(
                        div()
                            .id("button")
                            .px_4()
                            .py_2()
                            .rounded_md()
                            .bg(rgb(0x2f6fb5))
                            .hover(|button| button.bg(rgb(0x4a8fd8)))
                            .tooltip(|_, cx| Hint::show("A tooltip on the screen", cx))
                            .on_click(cx.listener(Self::press))
                            .child(format!("Pressed {} times", self.presses)),
                    ),
            )
            .child(
                scroll_area(
                    "files",
                    &self.list,
                    ScrollAxes::Vertical,
                    ScrollbarColors::default(),
                )
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .children(files),
            )
    }
}

/// A piece of paper to write on.
pub(crate) struct Note {
    text: Entity<TextInput>,
}

impl Note {
    pub(crate) const SIZE: Size<Pixels> = size(px(400.), px(400.));

    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| {
            let mut text = TextInput::new(window, cx).multiline(8);
            text.set_text("Call Anna\nWater the plant".to_string(), cx);
            text
        });
        Self { text }
    }
}

impl Render for Note {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .p_6()
            .bg(rgb(0xf6e58a))
            .text_color(rgb(0x2a2a30))
            .text_size(px(30.))
            .child(self.text.clone())
    }
}

struct Hint(SharedString);

impl Hint {
    fn show(text: &'static str, cx: &mut App) -> AnyView {
        cx.new(|_| Self(text.into())).into()
    }
}

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded_md()
            .bg(rgb(0xf2f2f2))
            .text_color(rgb(0x202020))
            .text_size(px(20.))
            .child(self.0.clone())
    }
}
