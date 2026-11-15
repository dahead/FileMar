//! The events of API 0.9's canvas surfaces, each as its struct with its kind (no `EVENT_*` flag).

use crate::protocol::{CanvasEvent, CanvasInput};
use filemar_plugin_api::abi::{
    FmCanvasButtonEvent, FmCanvasFocusEvent, FmCanvasKeyEvent, FmCanvasMotionEvent, FmCanvasMoveEvent,
    FmCanvasSizeEvent, FmCanvasVisibilityEvent, FmCanvasWheelEvent, FmStr,
};
use std::ffi::c_void;

/// Hands a canvas's event to `send` as its kind and struct.
pub(super) fn deliver(event: &CanvasEvent, send: &dyn Fn(u32, *const c_void) -> bool) -> bool {
    let (surface, window) = (FmStr::new(&event.surface), FmStr::new(&event.window));
    let kind = event.input.kind();
    macro_rules! hand {
        ($raw:expr) => {{
            let raw = $raw;
            send(kind, (&raw const raw).cast())
        }};
    }
    match &event.input {
        CanvasInput::PointerDown { x, y, button, clicks, modifiers, hit } => hand!(FmCanvasButtonEvent {
            size: size_of::<FmCanvasButtonEvent>(),
            surface,
            window,
            x: *x,
            y: *y,
            button: *button,
            clicks: *clicks,
            modifiers: *modifiers,
            hit: *hit,
        }),
        CanvasInput::PointerUp { x, y, button, modifiers, hit } => hand!(FmCanvasButtonEvent {
            size: size_of::<FmCanvasButtonEvent>(),
            surface,
            window,
            x: *x,
            y: *y,
            button: *button,
            clicks: 1,
            modifiers: *modifiers,
            hit: *hit,
        }),
        CanvasInput::PointerMove { x, y, buttons, modifiers, hit } => hand!(FmCanvasMoveEvent {
            size: size_of::<FmCanvasMoveEvent>(),
            surface,
            window,
            x: *x,
            y: *y,
            buttons: *buttons,
            modifiers: *modifiers,
            hit: *hit,
        }),
        CanvasInput::Wheel { x, y, dx, dy, modifiers, hit } => hand!(FmCanvasWheelEvent {
            size: size_of::<FmCanvasWheelEvent>(),
            surface,
            window,
            x: *x,
            y: *y,
            dx: *dx,
            dy: *dy,
            modifiers: *modifiers,
            hit: *hit,
        }),
        CanvasInput::KeyDown { key, text, modifiers, repeat } => hand!(FmCanvasKeyEvent {
            size: size_of::<FmCanvasKeyEvent>(),
            surface,
            window,
            key: FmStr::new(key),
            text: FmStr::new(text),
            modifiers: *modifiers,
            repeat: u32::from(*repeat),
        }),
        CanvasInput::KeyUp { key, modifiers } => hand!(FmCanvasKeyEvent {
            size: size_of::<FmCanvasKeyEvent>(),
            surface,
            window,
            key: FmStr::new(key),
            text: FmStr::EMPTY,
            modifiers: *modifiers,
            repeat: 0,
        }),
        CanvasInput::Size { width, height, scale } => hand!(FmCanvasSizeEvent {
            size: size_of::<FmCanvasSizeEvent>(),
            surface,
            window,
            width: *width,
            height: *height,
            scale: *scale,
        }),
        CanvasInput::Focus(focused) => hand!(FmCanvasFocusEvent {
            size: size_of::<FmCanvasFocusEvent>(),
            surface,
            window,
            focused: u32::from(*focused),
        }),
        CanvasInput::Visibility(visible) => hand!(FmCanvasVisibilityEvent {
            size: size_of::<FmCanvasVisibilityEvent>(),
            surface,
            window,
            visible: u32::from(*visible),
        }),
        CanvasInput::Motion(reduced) => hand!(FmCanvasMotionEvent {
            size: size_of::<FmCanvasMotionEvent>(),
            surface,
            window,
            reduced: u32::from(*reduced),
        }),
    }
}
