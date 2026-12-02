//! Preferences of the platformer view: pixel size, label contrast, the cleanup mode and the key of every action
//! (GPUI key names: `"a"`, `"space"`, `"tab"`, `"/"`). The arrow keys always move (Up enters the house in front)
//! and Shift always runs, whatever the bindings say.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PlatSettings {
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
/// whole multiple, so it may come out a little taller). The largest pixels still fit the vertical budget of the
/// terrain (`plat::terrain`): the highest pedestal with its file and bell, the houses' terrace and the bars.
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
    /// The whole level at a glance with its signposts.
    Overview,
    /// Up to the parent folder.
    Parent,
    /// Back to the view the tab had before.
    Leave,
}

impl Action {
    pub(crate) const ALL: [Action; 16] = [
        Action::Left,
        Action::Right,
        Action::Jump,
        Action::Interact,
        Action::Enter,
        Action::Tag,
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
    ];

    /// Whether the action lasts while its key is held instead of happening once.
    pub(crate) fn held(self) -> bool {
        matches!(self, Action::Left | Action::Right | Action::Jump)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PlatKeys {
    pub left: String,
    pub right: String,
    pub jump: String,
    pub interact: String,
    pub enter: String,
    pub tag: String,
    pub pick_up: String,
    pub drop: String,
    pub discard: String,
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
            interact: k("e"),
            enter: k("w"),
            tag: k("f"),
            pick_up: k("q"),
            drop: k("g"),
            discard: k("x"),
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
    pub(crate) fn get(&self, a: Action) -> &str {
        match a {
            Action::Left => &self.left,
            Action::Right => &self.right,
            Action::Jump => &self.jump,
            Action::Interact => &self.interact,
            Action::Enter => &self.enter,
            Action::Tag => &self.tag,
            Action::PickUp => &self.pick_up,
            Action::Drop => &self.drop,
            Action::Discard => &self.discard,
            Action::Map => &self.map,
            Action::Find => &self.find,
            Action::Travel => &self.travel,
            Action::Backpack => &self.backpack,
            Action::Overview => &self.overview,
            Action::Parent => &self.parent,
            Action::Leave => &self.leave,
        }
    }

    pub(crate) fn set(&mut self, a: Action, key: &str) {
        let slot = match a {
            Action::Left => &mut self.left,
            Action::Right => &mut self.right,
            Action::Jump => &mut self.jump,
            Action::Interact => &mut self.interact,
            Action::Enter => &mut self.enter,
            Action::Tag => &mut self.tag,
            Action::PickUp => &mut self.pick_up,
            Action::Drop => &mut self.drop,
            Action::Discard => &mut self.discard,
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
    pub(crate) fn action(&self, key: &str) -> Option<Action> {
        match key {
            "left" => return Some(Action::Left),
            "right" => return Some(Action::Right),
            "up" => return Some(Action::Enter),
            _ => {}
        }
        Action::ALL.into_iter().find(|&a| self.get(a).eq_ignore_ascii_case(key))
    }
}
