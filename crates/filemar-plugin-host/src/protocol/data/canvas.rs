//! Canvas surfaces (API 0.9): their input, size, focus, visibility and motion for the plugin, and the pixels of
//! their images. Display lists travel as the SDK's own type (`filemar_plugin_api::canvas::DisplayList`).

use super::Blob;
use serde::{Deserialize, Serialize};

/// An event of a canvas surface for its plugin; see `filemar_plugin_api::abi::canvas_events`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CanvasEvent {
    pub surface: String,
    /// Id of the window it happened in.
    pub window: String,
    pub input: CanvasInput,
}

/// What happened on a canvas. Positions are the canvas's logical pixels; `button(s)` `BUTTON_*`, `modifiers`
/// `MODIFIER_*`; `hit` the hit id under the pointer (0: none).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum CanvasInput {
    PointerDown {
        x: f32,
        y: f32,
        button: u32,
        clicks: u32,
        modifiers: u32,
        hit: u64,
    },
    PointerUp {
        x: f32,
        y: f32,
        button: u32,
        modifiers: u32,
        hit: u64,
    },
    PointerMove {
        x: f32,
        y: f32,
        buttons: u32,
        modifiers: u32,
        hit: u64,
    },
    Wheel {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        modifiers: u32,
        hit: u64,
    },
    KeyDown {
        key: String,
        text: String,
        modifiers: u32,
        repeat: bool,
    },
    KeyUp {
        key: String,
        modifiers: u32,
    },
    Size {
        width: f32,
        height: f32,
        scale: f32,
    },
    Focus(bool),
    Visibility(bool),
    /// Animations should be calm.
    Motion(bool),
}

impl CanvasInput {
    /// The event's `EVENT_CANVAS_*` kind.
    pub fn kind(&self) -> u32 {
        use filemar_plugin_api::abi::*;
        match self {
            CanvasInput::PointerDown { .. } => EVENT_CANVAS_POINTER_DOWN,
            CanvasInput::PointerUp { .. } => EVENT_CANVAS_POINTER_UP,
            CanvasInput::PointerMove { .. } => EVENT_CANVAS_POINTER_MOVE,
            CanvasInput::Wheel { .. } => EVENT_CANVAS_WHEEL,
            CanvasInput::KeyDown { .. } => EVENT_CANVAS_KEY_DOWN,
            CanvasInput::KeyUp { .. } => EVENT_CANVAS_KEY_UP,
            CanvasInput::Size { .. } => EVENT_CANVAS_SIZE,
            CanvasInput::Focus(_) => EVENT_CANVAS_FOCUS,
            CanvasInput::Visibility(_) => EVENT_CANVAS_VISIBILITY,
            CanvasInput::Motion(_) => EVENT_CANVAS_MOTION,
        }
    }
}

/// The pixels of a canvas's image: straight RGBA, `width * height * 4` bytes.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CanvasPixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Blob,
}

// The values of an event are finite (filemar sends them), so equality is total.
impl Eq for CanvasEvent {}
