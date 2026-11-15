//! The events of canvas surfaces in the Rust SDK (API 0.9, [`crate::abi::canvas_events`]).

use crate::Event;
use crate::abi::{self, FmStr, Growable, read_struct};
use crate::canvas::Point;
use std::ffi::c_void;

/// A mouse button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerButton {
    #[default]
    Left,
    Right,
    Middle,
}

impl PointerButton {
    fn from_abi(raw: u32) -> PointerButton {
        match raw {
            abi::BUTTON_RIGHT => PointerButton::Right,
            abi::BUTTON_MIDDLE => PointerButton::Middle,
            _ => PointerButton::Left,
        }
    }
}

/// The mouse buttons held while the pointer moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    pub left: bool,
    pub right: bool,
    pub middle: bool,
}

impl Buttons {
    /// None is held: the pointer hovers.
    pub fn none(self) -> bool {
        !(self.left || self.right || self.middle)
    }
}

/// The keys held with an input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    /// The Windows key, Super on Linux.
    pub platform: bool,
}

impl Modifiers {
    fn from_abi(raw: u32) -> Modifiers {
        Modifiers {
            shift: raw & abi::MODIFIER_SHIFT != 0,
            control: raw & abi::MODIFIER_CONTROL != 0,
            alt: raw & abi::MODIFIER_ALT != 0,
            platform: raw & abi::MODIFIER_PLATFORM != 0,
        }
    }
}

/// # Safety
/// `raw` must be null or point to a struct that starts with its size, as large as that says.
unsafe fn of<T: Growable>(raw: *const c_void) -> Option<T> {
    // SAFETY: forwarded.
    unsafe { read_struct(raw.cast::<T>()) }
}

/// The canvas event of `kind`; `None` for a kind that is none.
///
/// # Safety
/// `raw` must be null or point to the valid struct of `kind`, whose strings live for `'a`.
pub(crate) unsafe fn read<'a>(kind: u32, raw: *const c_void) -> Option<Event<'a>> {
    // SAFETY: the caller guarantees the struct of the kind; every string is borrowed for `'a`.
    unsafe {
        let s = |s: FmStr| s.as_str().ok();
        Some(match kind {
            abi::EVENT_CANVAS_POINTER_DOWN | abi::EVENT_CANVAS_POINTER_UP => {
                let e = of::<abi::FmCanvasButtonEvent>(raw)?;
                let (surface, window) = (s(e.surface)?, s(e.window)?);
                let (at, button) = (Point { x: e.x, y: e.y }, PointerButton::from_abi(e.button));
                let modifiers = Modifiers::from_abi(e.modifiers);
                if kind == abi::EVENT_CANVAS_POINTER_DOWN {
                    Event::CanvasPointerDown { surface, window, at, button, clicks: e.clicks, modifiers, hit: e.hit }
                } else {
                    Event::CanvasPointerUp { surface, window, at, button, modifiers, hit: e.hit }
                }
            }
            abi::EVENT_CANVAS_POINTER_MOVE => {
                let e = of::<abi::FmCanvasMoveEvent>(raw)?;
                let buttons = Buttons {
                    left: e.buttons & abi::BUTTON_LEFT != 0,
                    right: e.buttons & abi::BUTTON_RIGHT != 0,
                    middle: e.buttons & abi::BUTTON_MIDDLE != 0,
                };
                Event::CanvasPointerMove {
                    surface: s(e.surface)?,
                    window: s(e.window)?,
                    at: Point { x: e.x, y: e.y },
                    buttons,
                    modifiers: Modifiers::from_abi(e.modifiers),
                    hit: e.hit,
                }
            }
            abi::EVENT_CANVAS_WHEEL => {
                let e = of::<abi::FmCanvasWheelEvent>(raw)?;
                Event::CanvasWheel {
                    surface: s(e.surface)?,
                    window: s(e.window)?,
                    at: Point { x: e.x, y: e.y },
                    dx: e.dx,
                    dy: e.dy,
                    modifiers: Modifiers::from_abi(e.modifiers),
                    hit: e.hit,
                }
            }
            abi::EVENT_CANVAS_KEY_DOWN | abi::EVENT_CANVAS_KEY_UP => {
                let e = of::<abi::FmCanvasKeyEvent>(raw)?;
                let (surface, window, key) = (s(e.surface)?, s(e.window)?, s(e.key)?);
                let modifiers = Modifiers::from_abi(e.modifiers);
                if kind == abi::EVENT_CANVAS_KEY_DOWN {
                    Event::CanvasKeyDown { surface, window, key, text: s(e.text)?, modifiers, repeat: e.repeat != 0 }
                } else {
                    Event::CanvasKeyUp { surface, window, key, modifiers }
                }
            }
            abi::EVENT_CANVAS_SIZE => {
                let e = of::<abi::FmCanvasSizeEvent>(raw)?;
                let (surface, window) = (s(e.surface)?, s(e.window)?);
                Event::CanvasSize { surface, window, width: e.width, height: e.height, scale: e.scale }
            }
            abi::EVENT_CANVAS_FOCUS => {
                let e = of::<abi::FmCanvasFocusEvent>(raw)?;
                Event::CanvasFocus { surface: s(e.surface)?, window: s(e.window)?, focused: e.focused != 0 }
            }
            abi::EVENT_CANVAS_VISIBILITY => {
                let e = of::<abi::FmCanvasVisibilityEvent>(raw)?;
                Event::CanvasVisibility { surface: s(e.surface)?, window: s(e.window)?, visible: e.visible != 0 }
            }
            abi::EVENT_CANVAS_MOTION => {
                let e = of::<abi::FmCanvasMotionEvent>(raw)?;
                Event::CanvasMotion { surface: s(e.surface)?, window: s(e.window)?, reduced: e.reduced != 0 }
            }
            _ => return None,
        })
    }
}
