//! maynard: sheets of light behind glass buttons with engraved text. The background follows the
//! mouse; a click changes between day and night.

use gpui::{
    App, Bands, BoxShadow, Context, Hsla, LayeredLight, MouseButton, MouseMoveEvent, Point, Render,
    Sky, TextShadow, Window, WindowOptions, div, hsla, point, prelude::*, px, rgb,
};
use gpui_platform::application;

struct Scene {
    sky: Sky,
    camera: Point<f32>,
}

impl Render for Scene {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (deep, lit) = match self.sky {
            Sky::Day => (rgb(0x81A8D8), rgb(0xEDF4FE)),
            Sky::Night => (rgb(0x070F1A), rgb(0x6FB6F8)),
        };
        let glass = |top: [u32; 2], bottom: [u32; 2]| {
            let color = |hex| Hsla::from(rgb(hex));
            Bands::with_step(top.map(color), 0.5, bottom.map(color))
        };
        let button = |label: &'static str, fill: Bands| {
            div()
                .px_4()
                .py_1()
                .rounded_full()
                .border_1()
                .border_color(rgb(0x494949))
                .bg(fill)
                .shadow(vec![BoxShadow::new(px(0.), px(1.), hsla(0., 0., 1., 0.5))])
                .child(label)
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .gap_4()
            .text_color(rgb(0x111418))
            .bg(LayeredLight {
                sky: self.sky,
                deep: deep.into(),
                lit: lit.into(),
                camera: self.camera,
                scale_factor: window.scale_factor(),
            })
            .on_mouse_move(cx.listener(|scene, event: &MouseMoveEvent, window, cx| {
                let size = window.viewport_size();
                scene.camera = point(
                    2. * (event.position.x / size.width) - 1.,
                    2. * (event.position.y / size.height) - 1.,
                );
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|scene, _, _, cx| {
                    scene.sky = match scene.sky {
                        Sky::Day => Sky::Night,
                        Sky::Night => Sky::Day,
                    };
                    cx.notify();
                }),
            )
            .text_shadow(TextShadow {
                color: hsla(0., 0., 1., 0.6),
                offset: point(px(0.), px(1.)),
            })
            .child(button(
                "Share",
                glass([0xFFFFFF, 0xEFEEEF], [0xE1E1E1, 0xFFFFFF]),
            ))
            .child(button(
                "Open",
                glass([0xCAE3FD, 0xA5CEF7], [0x79B5F2, 0xDAFFFF]),
            ))
    }
}

fn main() {
    application().run(|cx: &mut App| {
        cx.open_window(WindowOptions::default(), |_, cx| {
            cx.new(|_| Scene {
                sky: Sky::Day,
                camera: Point::default(),
            })
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
