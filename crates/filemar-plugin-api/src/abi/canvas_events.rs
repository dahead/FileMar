//! The events of canvas surfaces (API 0.9, [`super::canvas`]): the user's input, the canvas's size, focus and
//! visibility, and whether animations should be calm. Every one comes to the plugin of the surface without a
//! subscription, through [`super::FmPluginApi::on_event`] with its kind.
//!
//! Their kinds are no `EVENT_*` flags (those are bits, and nearly all are taken): numbers above every flag, that
//! [`super::FmHostApi::subscribe`] neither needs nor takes.
//!
//! | Kind | Struct |
//! |---|---|
//! | [`EVENT_CANVAS_POINTER_DOWN`], [`EVENT_CANVAS_POINTER_UP`] | [`FmCanvasButtonEvent`] |
//! | [`EVENT_CANVAS_POINTER_MOVE`] | [`FmCanvasMoveEvent`] |
//! | [`EVENT_CANVAS_WHEEL`] | [`FmCanvasWheelEvent`] |
//! | [`EVENT_CANVAS_KEY_DOWN`], [`EVENT_CANVAS_KEY_UP`] | [`FmCanvasKeyEvent`] |
//! | [`EVENT_CANVAS_SIZE`] | [`FmCanvasSizeEvent`] |
//! | [`EVENT_CANVAS_FOCUS`] | [`FmCanvasFocusEvent`] |
//! | [`EVENT_CANVAS_VISIBILITY`] | [`FmCanvasVisibilityEvent`] |
//! | [`EVENT_CANVAS_MOTION`] | [`FmCanvasMotionEvent`] |
//!
//! Positions are the canvas's logical pixels, (0, 0) at its top left corner, before any transform of the list.

use super::FmStr;

/// A mouse button went down over the canvas.
pub const EVENT_CANVAS_POINTER_DOWN: u32 = 0x8000_0100;
/// A mouse button went up (over the canvas, or anywhere after it went down there).
pub const EVENT_CANVAS_POINTER_UP: u32 = 0x8000_0200;
/// The pointer moved over the canvas: while a button is held (dragging, also outside the canvas), and with
/// [`super::CANVAS_HOVER`] while none is.
pub const EVENT_CANVAS_POINTER_MOVE: u32 = 0x8000_0300;
/// The wheel or the touchpad scrolled over the canvas.
pub const EVENT_CANVAS_WHEEL: u32 = 0x8000_0400;
/// A key went down while the canvas has the keyboard and filemar has no shortcut for it.
pub const EVENT_CANVAS_KEY_DOWN: u32 = 0x8000_0500;
/// A key went up while the canvas has the keyboard.
pub const EVENT_CANVAS_KEY_UP: u32 = 0x8000_0600;
/// The canvas has a new size or scale in a window (and when it shows there first).
pub const EVENT_CANVAS_SIZE: u32 = 0x8000_0700;
/// The canvas got or lost the keyboard (a click gives it the keyboard).
pub const EVENT_CANVAS_FOCUS: u32 = 0x8000_0800;
/// The canvas started or stopped showing in a window – its tab became active or not, its pane opened or closed.
/// Stop animating where it shows nowhere.
pub const EVENT_CANVAS_VISIBILITY: u32 = 0x8000_0900;
/// Whether animations should be calm: sent when the canvas shows in a window first and when it changes.
pub const EVENT_CANVAS_MOTION: u32 = 0x8000_0A00;

/// The kinds of canvas events, for checks.
pub const EVENT_CANVAS_KINDS: [u32; 10] = [
    EVENT_CANVAS_POINTER_DOWN,
    EVENT_CANVAS_POINTER_UP,
    EVENT_CANVAS_POINTER_MOVE,
    EVENT_CANVAS_WHEEL,
    EVENT_CANVAS_KEY_DOWN,
    EVENT_CANVAS_KEY_UP,
    EVENT_CANVAS_SIZE,
    EVENT_CANVAS_FOCUS,
    EVENT_CANVAS_VISIBILITY,
    EVENT_CANVAS_MOTION,
];

/// A mouse button; [`FmCanvasMoveEvent::buttons`] holds several.
pub const BUTTON_LEFT: u32 = 1 << 0;
pub const BUTTON_RIGHT: u32 = 1 << 1;
pub const BUTTON_MIDDLE: u32 = 1 << 2;

/// Keys held with the input.
pub const MODIFIER_SHIFT: u32 = 1 << 0;
pub const MODIFIER_CONTROL: u32 = 1 << 1;
pub const MODIFIER_ALT: u32 = 1 << 2;
/// The Windows key, Super on Linux.
pub const MODIFIER_PLATFORM: u32 = 1 << 3;

/// [`EVENT_CANVAS_POINTER_DOWN`] and [`EVENT_CANVAS_POINTER_UP`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasButtonEvent {
    pub size: usize,
    pub surface: FmStr,
    pub window: FmStr,
    pub x: f32,
    pub y: f32,
    /// `BUTTON_*`.
    pub button: u32,
    /// 1 for a single click, 2 for the second of a double click, ….
    pub clicks: u32,
    /// `MODIFIER_*`.
    pub modifiers: u32,
    /// The hit id of the topmost item under the pointer that has one ([`super::FmCanvasHit::id`]); 0: none.
    pub hit: u64,
}

/// [`EVENT_CANVAS_POINTER_MOVE`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasMoveEvent {
    pub size: usize,
    pub surface: FmStr,
    pub window: FmStr,
    pub x: f32,
    pub y: f32,
    /// The `BUTTON_*` held; 0: none (hover).
    pub buttons: u32,
    pub modifiers: u32,
    pub hit: u64,
}

/// [`EVENT_CANVAS_WHEEL`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasWheelEvent {
    pub size: usize,
    pub surface: FmStr,
    pub window: FmStr,
    pub x: f32,
    pub y: f32,
    /// How far it scrolled, in logical pixels; a positive `dy` scrolls the content down (the wheel turned
    /// towards the user), a positive `dx` to the right.
    pub dx: f32,
    pub dy: f32,
    pub modifiers: u32,
    pub hit: u64,
}

/// [`EVENT_CANVAS_KEY_DOWN`] and [`EVENT_CANVAS_KEY_UP`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasKeyEvent {
    pub size: usize,
    pub surface: FmStr,
    pub window: FmStr,
    /// The key's name as filemar's shortcuts write it: `"a"`, `"enter"`, `"left"`, `"f5"`, `"space"`, ….
    pub key: FmStr,
    /// The text the key types (with Shift: `"A"`); empty for a key that types none and for a key going up.
    pub text: FmStr,
    pub modifiers: u32,
    /// 1: the key is held and repeats.
    pub repeat: u32,
}

/// [`EVENT_CANVAS_SIZE`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasSizeEvent {
    pub size: usize,
    pub surface: FmStr,
    pub window: FmStr,
    /// In logical pixels.
    pub width: f32,
    pub height: f32,
    /// Physical pixels per logical pixel (an image of `width · scale` pixels is sharp).
    pub scale: f32,
}

/// [`EVENT_CANVAS_FOCUS`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasFocusEvent {
    pub size: usize,
    pub surface: FmStr,
    pub window: FmStr,
    /// 1: the canvas has the keyboard now; 0: it lost it.
    pub focused: u32,
}

/// [`EVENT_CANVAS_VISIBILITY`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasVisibilityEvent {
    pub size: usize,
    pub surface: FmStr,
    pub window: FmStr,
    /// 1: it shows in the window now; 0: no longer.
    pub visible: u32,
}

/// [`EVENT_CANVAS_MOTION`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmCanvasMotionEvent {
    pub size: usize,
    pub surface: FmStr,
    pub window: FmStr,
    /// 1: show changes at once instead of animating them ("Reduce motion", or no graphics card); 0: animate.
    pub reduced: u32,
}
