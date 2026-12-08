//! What a CSI sequence asks for, once its numeric parameter is read: which part to erase, which report to send,
//! which tab stops to clear, which mode to set. Each type is made from the parameter where the sequence is
//! dispatched; a parameter the emulator does not support makes none.

use super::csi::Private;
use super::modes::MouseMode;
use super::writer::SaveCursor;
use std::ops::Range;

/// The part of a line (EL) or of the screen (ED) to erase, seen from the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EraseRange {
    /// From the cursor to the end.
    ToEnd,
    /// From the start to the cursor, the cursor's cell included.
    ToStart,
    All,
}

impl EraseRange {
    /// `None` stands for an omitted (or zero) parameter.
    pub(crate) fn from_param(param: Option<u16>) -> Option<EraseRange> {
        match param {
            None => Some(EraseRange::ToEnd),
            Some(1) => Some(EraseRange::ToStart),
            Some(2) => Some(EraseRange::All),
            Some(_) => None,
        }
    }

    /// The columns erased in the cursor's row of `cols` columns, the cursor in column `col`.
    pub(crate) fn cols(self, col: usize, cols: usize) -> Range<usize> {
        match self {
            EraseRange::ToEnd => col..cols,
            EraseRange::ToStart => 0..col + 1,
            EraseRange::All => 0..cols,
        }
    }

    /// The rows erased as a whole on a screen of `lines` rows, the cursor in row `row`.
    pub(crate) fn whole_rows(self, row: usize, lines: usize) -> Range<usize> {
        match self {
            EraseRange::ToEnd => row + 1..lines,
            EraseRange::ToStart => 0..row,
            EraseRange::All => 0..lines,
        }
    }
}

/// What ED erases: a part of the screen, or the scrollback (xterm's `3`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EraseDisplay {
    Screen(EraseRange),
    History,
}

impl EraseDisplay {
    pub(crate) fn from_param(param: Option<u16>) -> Option<EraseDisplay> {
        match param {
            Some(3) => Some(EraseDisplay::History),
            other => EraseRange::from_param(other).map(EraseDisplay::Screen),
        }
    }
}

/// The report DSR asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StatusReport {
    /// Whether the terminal works (`5`).
    Status,
    /// Where the cursor is (`6`).
    Cursor,
}

impl StatusReport {
    pub(crate) fn from_param(param: Option<u16>) -> Option<StatusReport> {
        match param {
            Some(5) => Some(StatusReport::Status),
            Some(6) => Some(StatusReport::Cursor),
            _ => None,
        }
    }
}

/// The tab stops TBC clears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabClear {
    /// The one in the cursor's column.
    Here,
    All,
}

impl TabClear {
    pub(crate) fn from_param(param: Option<u16>) -> Option<TabClear> {
        match param {
            None => Some(TabClear::Here),
            Some(3) => Some(TabClear::All),
            Some(_) => None,
        }
    }
}

/// A mode SM/RM switch on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Ansi(AnsiMode),
    /// A private mode (the sequence carries `?`).
    Dec(DecMode),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AnsiMode {
    /// Printed characters push the rest of the row right (IRM, 4).
    Insert,
    /// Line feed also returns the carriage (LNM, 20).
    Newline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecMode {
    /// Cursor keys send application sequences (DECCKM, 1).
    AppCursor,
    /// Cursor addressing relative to the scroll region (DECOM, 6).
    Origin,
    /// Printing past the last column goes on in the next row (DECAWM, 7).
    Autowrap,
    /// The cursor is shown (DECTCEM, 25).
    CursorVisible,
    /// The alternate screen is shown (47, 1047; 1049 also saves and restores the cursor).
    AltScreen(SaveCursor),
    /// Set saves the cursor, reset restores it (1048).
    SavedCursor,
    /// Mouse events are reported: presses (1000), also dragging (1002), all motion (1003).
    MouseClick,
    MouseDrag,
    MouseMotion,
    /// The program hears when the terminal gets and loses the focus (1004).
    FocusEvents,
    /// Mouse reports in the SGR format (1006).
    SgrMouse,
    /// Pasted text is framed (2004).
    BracketedPaste,
}

impl DecMode {
    /// The mouse reporting this mode switches on, if it is one of the mouse modes.
    pub(crate) fn mouse(self) -> Option<MouseMode> {
        match self {
            DecMode::MouseClick => Some(MouseMode::Click),
            DecMode::MouseDrag => Some(MouseMode::Drag),
            DecMode::MouseMotion => Some(MouseMode::Motion),
            _ => None,
        }
    }

    fn from_param(param: u16) -> Option<DecMode> {
        Some(match param {
            1 => DecMode::AppCursor,
            6 => DecMode::Origin,
            7 => DecMode::Autowrap,
            25 => DecMode::CursorVisible,
            47 | 1047 => DecMode::AltScreen(SaveCursor::No),
            1048 => DecMode::SavedCursor,
            1049 => DecMode::AltScreen(SaveCursor::Yes),
            1000 => DecMode::MouseClick,
            1002 => DecMode::MouseDrag,
            1003 => DecMode::MouseMotion,
            1004 => DecMode::FocusEvents,
            1006 => DecMode::SgrMouse,
            2004 => DecMode::BracketedPaste,
            _ => return None,
        })
    }
}

impl AnsiMode {
    fn from_param(param: u16) -> Option<AnsiMode> {
        match param {
            4 => Some(AnsiMode::Insert),
            20 => Some(AnsiMode::Newline),
            _ => None,
        }
    }
}

impl Mode {
    /// The mode parameter `param` names in a sequence with the marker `private`: an ANSI mode without one, a DEC
    /// mode after `?`.
    pub(crate) fn from_param(private: Option<Private>, param: u16) -> Option<Mode> {
        match private {
            None => AnsiMode::from_param(param).map(Mode::Ansi),
            Some(Private::Question) => DecMode::from_param(param).map(Mode::Dec),
            Some(Private::Greater | Private::Less | Private::Equals) => None,
        }
    }
}
