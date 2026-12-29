//! Forms a look gives to pieces that differ by more than their surface: how the title bar holds the tabs and the
//! window's buttons, scroll bars, tabs, switches, progress bars, sliders and the headings of groups.

use super::super::metrics as m;
use crate::geom::V2;
use gpui::{Rgba, WindowButton, WindowButtonLayout};

/// How the window's title bar holds the tabs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TitleBarForm {
    /// The tabs stand in the title bar, beside the window's buttons.
    Joined,
    /// The title bar names the shown folder between the window's buttons; the tabs have a row of their own below it.
    Headed {
        /// Height of the bar with the title.
        head: f32,
        /// Height of the row of tabs.
        tabs: f32,
    },
}

impl TitleBarForm {
    /// Height of the title bar with the tabs.
    pub fn height(self) -> f32 {
        match self {
            TitleBarForm::Joined => m::TITLE_BAR_HEIGHT,
            TitleBarForm::Headed { head, tabs } => head + tabs,
        }
    }
}

/// Where a window or a dialog has its buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptionPlace {
    /// All at the right end, closing last.
    AtEnd,
    /// Closing at the left end, the others at the right.
    CloseFirst,
    /// All at the left end, closing first.
    AtStart,
}

impl CaptionPlace {
    /// Which of a window's buttons stand at which end of its title bar, from left to right.
    pub fn layout(self) -> WindowButtonLayout {
        use WindowButton::{Close, Maximize, Minimize};
        let (left, right) = match self {
            CaptionPlace::AtEnd => ([None; 3], [Some(Minimize), Some(Maximize), Some(Close)]),
            CaptionPlace::CloseFirst => ([Some(Close), None, None], [Some(Maximize), Some(Minimize), None]),
            CaptionPlace::AtStart => ([Some(Close), Some(Minimize), Some(Maximize)], [None; 3]),
        };
        WindowButtonLayout { left, right }
    }
}

/// What the buttons of a window show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptionMarks {
    /// A line, a square and a cross.
    Symbols,
    /// Small boxes: a box in the box makes the window larger, two lines fold it away, an empty one closes it.
    Boxes,
}

/// Thin lines across a title bar, dark ones below light ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pinstripes {
    pub light: Rgba,
    pub shade: Rgba,
    /// How many pairs lie below each other.
    pub pairs: u8,
}

impl Pinstripes {
    /// The height of all lines together.
    pub fn height(&self) -> f32 {
        2.0 * f32::from(self.pairs)
    }
}

/// The light and the shade along the edges of something raised, for what is drawn as lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bevel {
    pub light: Rgba,
    pub shade: Rgba,
}

/// The outline of a tab.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabForm {
    /// A box; only the front tab and the one under the pointer have it.
    Plate,
    /// The rider of a file folder: every tab has it, narrower at the top by `slant` at each side.
    Rider {
        slant: f32,
        /// Space above it in the row of tabs.
        head: f32,
    },
}

impl TabForm {
    /// Whether a line parts two tabs at rest, which have no outline of their own.
    pub fn parted(self) -> bool {
        match self {
            TabForm::Plate => true,
            TabForm::Rider { .. } => false,
        }
    }

    /// What the slanted sides take from the title and the close button at each end.
    pub fn beside(self) -> f32 {
        match self {
            TabForm::Plate => 0.0,
            TabForm::Rider { slant, .. } => slant / 2.0,
        }
    }

    /// How far the middle of a tab's title lies below the middle of its place in the row.
    pub fn drop(self) -> f32 {
        match self {
            TabForm::Plate => 0.0,
            TabForm::Rider { head, .. } => head / 2.0,
        }
    }
}

/// How a tool that is in effect, the title of a group and the front half of a split view stand out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectMark {
    /// In the accent color.
    Accent,
    /// By their form alone: the tool stays pressed, the rest is plain text.
    Form,
}

/// How the small arrows are drawn that open a menu, fold a branch or show a sort order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowForm {
    /// Two thin lines.
    Lines,
    /// A solid triangle of whole pixels.
    Solid,
}

/// The thumb of a scroll bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollThumb {
    pub width: f32,
    /// Its width under the pointer and while it is dragged.
    pub active_width: f32,
    pub radius: f32,
}

/// A scroll bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollForm {
    /// A thumb alone, over the content.
    Overlay(ScrollThumb),
    /// A channel beside the content, there even while nothing scrolls, with an arrow at each end.
    Channel {
        breadth: f32,
        /// Length of the box with the arrow.
        arrow: f32,
    },
}

impl ScrollForm {
    /// Thickness of the strip at the edge of a list in which an overlay takes the pointer.
    const OVERLAY: f32 = 10.0;

    /// Thickness of the bar.
    pub fn breadth(self) -> f32 {
        match self {
            ScrollForm::Overlay(_) => Self::OVERLAY,
            ScrollForm::Channel { breadth, .. } => breadth,
        }
    }

    /// What the content of a list leaves free for the bar even while nothing scrolls.
    pub fn reserved(self) -> f32 {
        match self {
            ScrollForm::Overlay(_) => 0.0,
            ScrollForm::Channel { breadth, .. } => breadth,
        }
    }

    /// Length of the arrow at each end of a bar `length` long with a thumb of at least `thumb`: a bar too short for
    /// all of them goes without the arrows.
    pub fn arrow_in(self, length: f32, thumb: f32) -> f32 {
        match self {
            ScrollForm::Channel { arrow, .. } if length >= 2.0 * arrow + thumb => arrow,
            ScrollForm::Channel { .. } | ScrollForm::Overlay(_) => 0.0,
        }
    }
}

/// What turns a setting on and off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SwitchForm {
    /// A knob that slides in a track.
    Track {
        track: V2,
        knob: V2,
        /// Whether its state stands in words beside it.
        worded: bool,
    },
    /// A check box.
    CheckBox,
}

/// A progress bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProgressForm {
    pub height: f32,
    pub radius: f32,
}

impl ProgressForm {
    pub const THIN: ProgressForm = ProgressForm { height: 4.0, radius: 2.0 };
}

/// The outline of a slider's knob.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnobShape {
    /// A box or disk.
    Plate,
    /// A box with a point at its lower end.
    Pointer,
}

/// A slider's sizes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderForm {
    pub knob: V2,
    pub shape: KnobShape,
    /// Height of the groove.
    pub groove: f32,
}

/// Where the heading of a group box stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadPlace {
    Above,
    /// In the upper line of the box, which it interrupts.
    InLine,
}

/// The sheet of the details view, where a look rules it like a table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListSheet {
    /// Behind the rows.
    pub ground: Rgba,
    /// Behind the column the list is sorted by.
    pub sorted: Rgba,
    /// The line below each row.
    pub line: Rgba,
}
