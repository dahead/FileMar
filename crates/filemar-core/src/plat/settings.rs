//! Preferences of the platformer view: pixel size, label contrast, the cleanup mode and the key of every action
//! (GPUI key names: `"a"`, `"space"`, `"tab"`, `"/"`). The arrow keys always move (Up interacts, Down drops through
//! a ledge) and Shift always runs, whatever the bindings say.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlatSettings {
    pub pixels: PlatPixels,
    /// Labels and the HUD in black and white with solid plates.
    pub high_contrast: bool,
    /// Problem files (empty files, broken links, duplicates of a comparison) show as harmless critters.
    pub cleanup: bool,
    pub keys: PlatKeys,
}

impl Default for PlatSettings {
    fn default() -> Self {
        PlatSettings { pixels: PlatPixels::Medium, high_contrast: false, cleanup: false, keys: PlatKeys::default() }
    }
}

/// How large the world's pixels are: the height of the image the level is drawn into (the screen shows it at a
/// whole multiple, so it may come out a little taller).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlatPixels {
    Large,
    #[default]
    Medium,
    Small,
}

impl PlatPixels {
    pub fn lines(self) -> u32 {
        match self {
            PlatPixels::Large => 180,
            PlatPixels::Medium => 216,
            PlatPixels::Small => 288,
        }
    }
}

/// What a key does in the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Left,
    Right,
    Jump,
    /// Drops through the ledge the character stands on.
    Down,
    /// Opens the file the character stands at, enters the door, takes the way up or on.
    Interact,
    /// Toggles the item in the selection.
    Tag,
    /// Puts the item into the backpack, or (at no item) empties the backpack here: copy, with Shift move.
    PickUp,
    /// The world map: the folder tree as levels.
    Map,
    /// "Warp to" an item of the folder by name.
    Find,
    /// Fast travel: favorite and recent folders.
    Travel,
    Backpack,
    /// The whole level at a glance with its signposts.
    Overview,
    /// Up to the parent folder.
    Parent,
    /// Back to the view the tab had before.
    Leave,
}

impl Action {
    pub const ALL: [Action; 14] = [
        Action::Left,
        Action::Right,
        Action::Jump,
        Action::Down,
        Action::Interact,
        Action::Tag,
        Action::PickUp,
        Action::Map,
        Action::Find,
        Action::Travel,
        Action::Backpack,
        Action::Overview,
        Action::Parent,
        Action::Leave,
    ];

    /// Whether the action lasts while its key is held instead of happening once.
    pub fn held(self) -> bool {
        matches!(self, Action::Left | Action::Right | Action::Jump | Action::Down)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlatKeys {
    pub left: String,
    pub right: String,
    pub jump: String,
    pub down: String,
    pub interact: String,
    pub tag: String,
    pub pick_up: String,
    pub map: String,
    pub find: String,
    pub travel: String,
    pub backpack: String,
    pub overview: String,
    pub parent: String,
    pub leave: String,
}

impl Default for PlatKeys {
    fn default() -> Self {
        let k = |s: &str| s.to_owned();
        PlatKeys {
            left: k("a"),
            right: k("d"),
            jump: k("space"),
            down: k("s"),
            interact: k("e"),
            tag: k("f"),
            pick_up: k("q"),
            map: k("tab"),
            find: k("/"),
            travel: k("t"),
            backpack: k("b"),
            overview: k("o"),
            parent: k("backspace"),
            leave: k("escape"),
        }
    }
}

impl PlatKeys {
    pub fn get(&self, a: Action) -> &str {
        match a {
            Action::Left => &self.left,
            Action::Right => &self.right,
            Action::Jump => &self.jump,
            Action::Down => &self.down,
            Action::Interact => &self.interact,
            Action::Tag => &self.tag,
            Action::PickUp => &self.pick_up,
            Action::Map => &self.map,
            Action::Find => &self.find,
            Action::Travel => &self.travel,
            Action::Backpack => &self.backpack,
            Action::Overview => &self.overview,
            Action::Parent => &self.parent,
            Action::Leave => &self.leave,
        }
    }

    pub fn set(&mut self, a: Action, key: &str) {
        let slot = match a {
            Action::Left => &mut self.left,
            Action::Right => &mut self.right,
            Action::Jump => &mut self.jump,
            Action::Down => &mut self.down,
            Action::Interact => &mut self.interact,
            Action::Tag => &mut self.tag,
            Action::PickUp => &mut self.pick_up,
            Action::Map => &mut self.map,
            Action::Find => &mut self.find,
            Action::Travel => &mut self.travel,
            Action::Backpack => &mut self.backpack,
            Action::Overview => &mut self.overview,
            Action::Parent => &mut self.parent,
            Action::Leave => &mut self.leave,
        };
        key.clone_into(slot);
    }

    /// The action bound to `key`; the arrow keys move in any case.
    pub fn action(&self, key: &str) -> Option<Action> {
        match key {
            "left" => return Some(Action::Left),
            "right" => return Some(Action::Right),
            "up" => return Some(Action::Interact),
            "down" => return Some(Action::Down),
            _ => {}
        }
        Action::ALL.into_iter().find(|&a| self.get(a).eq_ignore_ascii_case(key))
    }
}
