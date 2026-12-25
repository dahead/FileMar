//! What a control is ([`Role`]) and what state it is in ([`State`]), without saying how that looks.

use super::Elevation;
use crate::theme::Palette;
use gpui::Rgba;

/// What a control or bar lies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// The window itself: title bar, tab strip.
    Window,
    /// Bars: toolbar, status bar.
    Layer,
    /// The file list, the sidebar, cards of settings.
    Content,
    /// Menus, dialogs and cards over the interface.
    Popup,
}

impl Ground {
    pub fn color(self, p: &Palette) -> Rgba {
        match self {
            Ground::Window => p.window,
            Ground::Layer => p.layer,
            Ground::Content => p.content,
            Ground::Popup => p.popup,
        }
    }
}

/// Whether something that stays switched is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Latch {
    Off,
    On,
}

impl Latch {
    pub fn of(on: bool) -> Latch {
        if on { Latch::On } else { Latch::Off }
    }
}

/// How a row of a list stands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Unpicked,
    /// Marked without the accent: the entry the keyboard is on, an opened row, a selection without the focus.
    Marked,
    /// Selected.
    Picked,
    /// Selected in the list half that does not have the focus.
    Dimmed,
    /// The one answer the dialog's button takes.
    Answer,
}

impl Pick {
    /// [`Pick::Picked`] if `picked`.
    pub fn of(picked: bool) -> Pick {
        if picked { Pick::Picked } else { Pick::Unpicked }
    }

    /// [`Pick::Marked`] if `marked`.
    pub fn mark(marked: bool) -> Pick {
        if marked { Pick::Marked } else { Pick::Unpicked }
    }
}

/// What a text field is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Idle,
    /// It has the keyboard.
    Focused,
    /// Its text cannot be used.
    Invalid,
}

impl Entry {
    pub fn focused(focused: bool) -> Entry {
        if focused { Entry::Focused } else { Entry::Idle }
    }
}

/// What a control is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The ground of the whole window.
    Window,
    /// A bar across the window or a pane.
    Bar(Ground),
    /// A pane, or a box that groups content.
    Panel(Ground),
    /// Content that fills a pane, on the pane's own ground.
    Inlay(Ground),
    /// A quiet tile that sets a few words apart from what it lies on.
    Tile(Ground),
    /// A push button.
    Button(Ground),
    /// The button Enter clicks.
    PrimaryButton,
    /// A button that shows its frame only under the pointer: toolbars, icons.
    QuietButton(Ground),
    /// A quiet button beside what matters: closes, clears or resizes it.
    SideButton(Ground),
    /// A quiet button inside a row or tab that is lit up itself.
    RowButton(Ground),
    /// The window's minimize and maximize buttons.
    CaptionButton,
    /// The window's close button.
    CloseWindow,
    /// A button that opens a choice or records keys, on meanwhile.
    Opener(Latch),
    /// A quiet button that stays pressed.
    Toggle(Ground, Latch),
    /// A toggle in a frame, and the buttons that stand beside such toggles.
    FramedToggle(Latch),
    /// The box of a check box, the ring of a radio button.
    Check(Latch),
    /// The track of a switch.
    Switch(Latch),
    /// The part of a slider one takes hold of.
    Knob,
    /// A rounded chip that filters.
    Chip(Latch),
    /// A text field.
    Field(Entry),
    /// A field in a bar: address, search, filter.
    BarField(Entry),
    /// A tab of the tab strip; on: the one in front.
    Tab(Latch),
    /// A shell's tab above the terminal; on: the one shown.
    Pill(Latch),
    /// An entry of a dialog's page list; on: the page shown.
    PageEntry(Latch),
    /// A row of a list.
    Row(Ground, Pick),
    /// The head of a list's column.
    ColumnHead,
    /// A card over the list: a file operation, the shelf's drop zone.
    Card,
    /// What hangs at the pointer: the names of dragged items, the treemap's facts.
    PointerLabel,
    /// A short remark at a field or row.
    Note,
    Tooltip,
    /// Menus and lists that fold out.
    Menu,
    Dialog,
    /// A panel over the window that is no dialog of settings or questions: quick look, a group's name.
    Sheet,
}

/// What a control is going through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Rest,
    Hovered,
    Pressed,
    /// It cannot be used now.
    Unavailable,
}

impl State {
    /// The height of a control in this state.
    fn control(self) -> Elevation {
        match self {
            State::Rest => Elevation::CONTROL,
            State::Hovered => Elevation::RAISED,
            State::Pressed => Elevation::PANEL,
            State::Unavailable => Elevation::GROUND,
        }
    }

    /// The height of something that lies flat until the pointer is over it.
    fn flat_at_rest(self) -> Elevation {
        match self {
            State::Rest | State::Unavailable => Elevation::GROUND,
            State::Hovered => Elevation::RAISED,
            State::Pressed => Elevation::PANEL,
        }
    }
}

impl Role {
    /// Whether a control of this role stays where it is under the pointer: the window's own buttons end at the
    /// window's edge, a column's head at the head beside it.
    pub(super) fn keeps_place(self) -> bool {
        matches!(self, Role::CaptionButton | Role::CloseWindow | Role::ColumnHead)
    }

    /// How high a control of this role lies for the parallax; `None` for what does not sway: what carries controls
    /// (they sway on it), rows (the list stays calm), and what is only a part of a control or lies over everything.
    pub(super) fn depth(self) -> Option<Elevation> {
        match self {
            Role::Button(_)
            | Role::PrimaryButton
            | Role::QuietButton(_)
            | Role::Opener(_)
            | Role::Toggle(..)
            | Role::FramedToggle(_)
            | Role::Chip(_)
            | Role::Field(_)
            | Role::BarField(_)
            | Role::Pill(_)
            | Role::PageEntry(_) => Some(Elevation::CONTROL),
            Role::Window
            | Role::Bar(_)
            | Role::Panel(_)
            | Role::Inlay(_)
            | Role::Tile(_)
            | Role::SideButton(_)
            | Role::RowButton(_)
            | Role::CaptionButton
            | Role::CloseWindow
            | Role::Check(_)
            | Role::Switch(_)
            | Role::Knob
            | Role::Tab(_)
            | Role::Row(..)
            | Role::ColumnHead
            | Role::Card
            | Role::PointerLabel
            | Role::Note
            | Role::Tooltip
            | Role::Menu
            | Role::Dialog
            | Role::Sheet => None,
        }
    }

    /// How high a control of this role hovers in `state`.
    pub fn elevation(self, state: State) -> Elevation {
        match self {
            Role::Window | Role::Inlay(_) | Role::Tile(_) | Role::ColumnHead => Elevation::GROUND,
            Role::Bar(_) | Role::Panel(_) => Elevation::PANEL,
            Role::Button(_)
            | Role::PrimaryButton
            | Role::Opener(_)
            | Role::FramedToggle(_)
            | Role::Check(_)
            | Role::Switch(_)
            | Role::Knob
            | Role::Chip(_)
            | Role::Field(_)
            | Role::BarField(_)
            | Role::Toggle(_, Latch::On)
            | Role::Pill(Latch::On)
            | Role::PageEntry(Latch::On) => state.control(),
            Role::QuietButton(_)
            | Role::SideButton(_)
            | Role::RowButton(_)
            | Role::CaptionButton
            | Role::CloseWindow
            | Role::Toggle(_, Latch::Off)
            | Role::Pill(Latch::Off)
            | Role::PageEntry(Latch::Off)
            | Role::Tab(Latch::Off)
            | Role::Row(_, Pick::Unpicked) => state.flat_at_rest(),
            Role::Row(_, Pick::Marked | Pick::Picked | Pick::Dimmed | Pick::Answer) => state.control(),
            Role::Tab(Latch::On) => Elevation::FRONT,
            Role::Note => Elevation::RAISED,
            Role::Card | Role::PointerLabel | Role::Tooltip => Elevation::CARD,
            Role::Menu | Role::Dialog | Role::Sheet => Elevation::OVERLAY,
        }
    }
}
