//! Preferences of the platformer view: pixel size, label contrast, the cleanup mode and the key of every action
//! (GPUI key names: `"a"`, `"space"`, `"tab"`, `"/"`). The arrow keys always move (Up enters the house in front),
//! Enter opens the file stood at unless an action is bound to it, and Shift always runs.

use filemar_core::keys::Key;
use filemar_view::explore::keys::{ExploreAction, KeyBindings};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PlatSettings {
    pub pixels: PlatPixels,
    /// Labels and the HUD in black and white with solid plates.
    pub high_contrast: bool,
    /// Problem files (empty files, broken links, duplicates of a comparison) show as harmless critters.
    pub cleanup: bool,
    pub keys: KeyBindings<Action>,
}

impl Default for PlatSettings {
    fn default() -> Self {
        PlatSettings { pixels: PlatPixels::Medium, high_contrast: false, cleanup: false, keys: KeyBindings::default() }
    }
}

/// How large the world's pixels are: the height of the image the level is drawn into (the screen shows it at a
/// whole multiple, so it may come out a little taller). The largest pixels still fit the level's vertical budget,
/// in tiles above the ground: a file (1.5), the bell over it (its bottom 5 and its top 5.75 tiles up), the
/// character's highest reach (5.3), the houses on their terrace 1.5 tiles up (up to 8.5 tall, so 10 tiles) and a
/// banner over the tallest roof: 165 pixels, and one tile of ground below. With the bars over and under the level
/// (54 window pixels) it needs 208 image lines where the image is shown at twice its size and fewer where it is
/// shown larger; 180 lines did not fit, so the largest pixels are 216 lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum PlatPixels {
    Large,
    #[default]
    Medium,
    Small,
}

impl PlatPixels {
    pub(crate) fn lines(self) -> u32 {
        match self {
            PlatPixels::Large => 216,
            PlatPixels::Medium => 240,
            PlatPixels::Small => 288,
        }
    }
}

/// What a key does in the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Action {
    Left,
    Right,
    Jump,
    /// Opens the file the character stands at (an archive: looks into it), takes the way up or on.
    Interact,
    /// Enters the house (subfolder) the character stands in front of, takes the way up or on.
    Enter,
    /// Toggles the item in the selection.
    Tag,
    /// Shows or hides the bells over the files.
    Bells,
    /// Puts the item into the backpack, or (at no item) empties the backpack here: copy, with Shift move.
    PickUp,
    /// Empties the backpack into the house in front (else into the shown folder): copy, with Shift move.
    Drop,
    /// Throws the backpack's files (else the selection or the item stood at) into the system trash.
    Discard,
    /// The world map: the folder tree as levels.
    Map,
    /// "Warp to" an item of the folder by name.
    Find,
    /// Fast travel: favorite and recent folders.
    Travel,
    Backpack,
    /// The whole level at a glance with its zones.
    Overview,
    /// Up to the parent folder.
    Parent,
    /// Back to the view the tab had before.
    Leave,
    /// Shows every key of the view.
    Help,
}

impl ExploreAction for Action {
    const ALL: &'static [Action] = &[
        Action::Left,
        Action::Right,
        Action::Jump,
        Action::Interact,
        Action::Enter,
        Action::Tag,
        Action::Bells,
        Action::PickUp,
        Action::Drop,
        Action::Discard,
        Action::Map,
        Action::Find,
        Action::Travel,
        Action::Backpack,
        Action::Overview,
        Action::Parent,
        Action::Leave,
        Action::Help,
    ];

    fn stored_name(self) -> &'static str {
        match self {
            Action::Left => "left",
            Action::Right => "right",
            Action::Jump => "jump",
            Action::Interact => "interact",
            Action::Enter => "enter",
            Action::Tag => "tag",
            Action::Bells => "bells",
            Action::PickUp => "pick_up",
            Action::Drop => "drop",
            Action::Discard => "discard",
            Action::Map => "map",
            Action::Find => "find",
            Action::Travel => "travel",
            Action::Backpack => "backpack",
            Action::Overview => "overview",
            Action::Parent => "parent",
            Action::Leave => "leave",
            Action::Help => "help",
        }
    }

    fn default_key(self) -> Key {
        match self {
            Action::Left => Key::A,
            Action::Right => Key::D,
            Action::Jump => Key::Space,
            Action::Interact => Key::E,
            Action::Enter => Key::W,
            Action::Tag => Key::F,
            Action::Bells => Key::R,
            Action::PickUp => Key::Q,
            Action::Drop => Key::G,
            Action::Discard => Key::X,
            Action::Map => Key::Tab,
            Action::Find => Key::Slash,
            Action::Travel => Key::T,
            Action::Backpack => Key::B,
            Action::Overview => Key::O,
            Action::Parent => Key::Backspace,
            Action::Leave => Key::Escape,
            Action::Help => Key::H,
        }
    }

    fn held(self) -> bool {
        matches!(self, Action::Left | Action::Right | Action::Jump)
    }

    /// The arrow keys move, Up enters the house in front, Enter opens the file stood at like Interact.
    fn of_fixed(key: Key) -> Option<Action> {
        match key {
            Key::ArrowLeft => Some(Action::Left),
            Key::ArrowRight => Some(Action::Right),
            Key::ArrowUp => Some(Action::Enter),
            Key::Enter => Some(Action::Interact),
            _ => None,
        }
    }
}
