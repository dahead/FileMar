//! Preferences of the platformer view: pixel size, label contrast, the cleanup mode and the key of every action (GPUI
//! key names: `"a"`, `"space"`, `"tab"`, `"/"`). The arrow keys always move (Up and Down take the lift, Up a spring,
//! Down drops through the floor), Enter uses what the character stands at unless an action is bound to it, and Shift
//! always runs.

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
/// whole multiple, so it may come out a little taller). A level has as many storeys as fit that height, at least
/// three; where even those do not fit, the camera follows the character up and down.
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
    /// The lift up; on a spring: be thrown up.
    Up,
    /// The lift down; elsewhere drops through the floor to the one below.
    Down,
    /// Uses what the character stands at: opens a file (an archive: looks into it), enters a folder, takes the way
    /// up or on.
    Interact,
    /// Toggles the item in the selection.
    Tag,
    /// Turns around which way the items fill the storeys.
    Turn,
    /// Puts the item into the backpack, or (at no item) empties the backpack here: copy, with Shift move.
    PickUp,
    /// Empties the backpack into the folder stood at (else into the shown folder): copy, with Shift move.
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
        Action::Up,
        Action::Down,
        Action::Interact,
        Action::Tag,
        Action::Turn,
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
            Action::Up => "up",
            Action::Down => "down",
            Action::Interact => "interact",
            Action::Tag => "tag",
            Action::Turn => "turn",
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
            Action::Up => Key::W,
            Action::Down => Key::S,
            Action::Interact => Key::E,
            Action::Tag => Key::F,
            Action::Turn => Key::V,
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
        matches!(self, Action::Left | Action::Right | Action::Jump | Action::Up | Action::Down)
    }

    /// The arrow keys move, Up and Down take the lift (Down elsewhere drops through the floor), Enter uses what the
    /// character stands at like Interact.
    fn of_fixed(key: Key) -> Option<Action> {
        match key {
            Key::ArrowLeft => Some(Action::Left),
            Key::ArrowRight => Some(Action::Right),
            Key::ArrowUp => Some(Action::Up),
            Key::ArrowDown => Some(Action::Down),
            Key::Enter => Some(Action::Interact),
            _ => None,
        }
    }
}
