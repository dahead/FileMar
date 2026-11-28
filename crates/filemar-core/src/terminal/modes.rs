//! The modes a program running in the terminal sets: plain values the emulator keeps and the UI reads.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseMode {
    #[default]
    Off,
    /// Presses and releases (mode 1000).
    Click,
    /// Also motion while a button is down (1002).
    Drag,
    /// All motion (1003).
    Motion,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Block,
    Underline,
    Bar,
}

impl CursorShape {
    /// DECSCUSR parameter → shape (0–2 block, 3–4 underline, 5–6 bar).
    pub(crate) fn from_param(p: u16) -> CursorShape {
        match p {
            3 | 4 => CursorShape::Underline,
            5 | 6 => CursorShape::Bar,
            _ => CursorShape::Block,
        }
    }
}

/// Terminal modes set by the running program.
#[derive(Clone, Copy, Debug)]
pub struct Modes {
    /// Cursor keys send `ESC O A` instead of `ESC [ A` (DECCKM).
    pub(crate) app_cursor: bool,
    pub(crate) app_keypad: bool,
    pub(crate) autowrap: bool,
    /// Cursor addressing relative to the scroll region (DECOM).
    pub origin: bool,
    pub insert: bool,
    /// Line feed also returns the carriage (LNM).
    pub(crate) newline: bool,
    pub(crate) bracketed_paste: bool,
    pub cursor_visible: bool,
    pub mouse: MouseMode,
    /// Mouse reports in the SGR format (1006).
    pub(crate) sgr_mouse: bool,
    pub(crate) focus_events: bool,
    pub alt_screen: bool,
}

impl Default for Modes {
    fn default() -> Self {
        Modes {
            app_cursor: false,
            app_keypad: false,
            autowrap: true,
            origin: false,
            insert: false,
            newline: false,
            bracketed_paste: false,
            cursor_visible: true,
            mouse: MouseMode::Off,
            sgr_mouse: false,
            focus_events: false,
            alt_screen: false,
        }
    }
}
