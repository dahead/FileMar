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
    /// DECSCUSR parameter → shape (omitted, 1 and 2 block, 3–4 underline, 5–6 bar).
    pub(crate) fn from_param(param: Option<u16>) -> CursorShape {
        match param {
            Some(3 | 4) => CursorShape::Underline,
            Some(5 | 6) => CursorShape::Bar,
            _ => CursorShape::Block,
        }
    }
}

/// Which of the two screens is shown: the shell's (with the scrollback) or the one of a full-screen program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenKind {
    #[default]
    Primary,
    Alternate,
}

/// Terminal modes set by the running program.
#[derive(Clone, Copy, Debug)]
pub struct Modes {
    /// Cursor keys send `ESC O A` instead of `ESC [ A` (DECCKM).
    pub app_cursor: bool,
    pub app_keypad: bool,
    pub autowrap: bool,
    /// Cursor addressing relative to the scroll region (DECOM).
    pub origin: bool,
    pub insert: bool,
    /// Line feed also returns the carriage (LNM).
    pub newline: bool,
    pub bracketed_paste: bool,
    pub cursor_visible: bool,
    pub mouse: MouseMode,
    /// Mouse reports in the SGR format (1006).
    pub sgr_mouse: bool,
    pub focus_events: bool,
    pub screen: ScreenKind,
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
            screen: ScreenKind::Primary,
        }
    }
}
