//! Preferences of the first-person view: field of view, mouse, head bob, crosshair, label contrast, pixel size and
//! the key of every action (GPUI key names: `"w"`, `"tab"`, `"/"`, `"backspace"`). The arrow keys always walk and
//! turn as well, whatever the bindings say.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FpsSettings {
    /// Horizontal field of view in degrees.
    pub fov: u16,
    /// Mouse look speed, 1 (slow) to 10 (fast).
    pub mouse_speed: u8,
    pub invert_y: bool,
    /// The view sways a little while walking (never with reduced motion).
    pub head_bob: bool,
    pub crosshair: CrosshairSize,
    pub crosshair_color: CrosshairColor,
    /// Labels and the HUD in black and white with solid plates.
    pub high_contrast: bool,
    pub pixels: PixelSize,
    pub keys: FpsKeys,
}

impl Default for FpsSettings {
    fn default() -> Self {
        FpsSettings {
            fov: 75,
            mouse_speed: 5,
            invert_y: false,
            head_bob: false,
            crosshair: CrosshairSize::Medium,
            crosshair_color: CrosshairColor::Accent,
            high_contrast: false,
            pixels: PixelSize::Coarse,
            keys: FpsKeys::default(),
        }
    }
}

/// The fields of view the settings offer.
pub const FOVS: [u16; 4] = [60, 75, 90, 105];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrosshairSize {
    Small,
    #[default]
    Medium,
    Large,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrosshairColor {
    /// The system's accent color.
    #[default]
    Accent,
    White,
    Green,
    Yellow,
}

/// How large the world's pixels are: the height of the image the world is drawn into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PixelSize {
    /// 200 lines, like the games of the time.
    #[default]
    Coarse,
    /// 400 lines.
    Fine,
}

impl PixelSize {
    pub fn lines(self) -> u32 {
        match self {
            PixelSize::Coarse => 200,
            PixelSize::Fine => 400,
        }
    }
}

/// What a key does in the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Forward,
    Back,
    StrafeLeft,
    StrafeRight,
    TurnLeft,
    TurnRight,
    /// Opens the aimed file or walks through the aimed door.
    Use,
    /// The tagger: toggles the aimed item in the selection (Shift: every item around it).
    Fire,
    /// Picks the aimed item up into the inventory, or drops the inventory here (copy; Shift: move).
    PickUp,
    Automap,
    Inventory,
    /// "Teleport to" an item of the folder by name.
    Find,
    /// Teleporters: favorite and recent folders.
    Teleport,
    /// Walks out to the parent folder.
    Parent,
    /// Back to the view the tab had before.
    Leave,
}

impl Action {
    pub const ALL: [Action; 15] = [
        Action::Forward,
        Action::Back,
        Action::StrafeLeft,
        Action::StrafeRight,
        Action::TurnLeft,
        Action::TurnRight,
        Action::Use,
        Action::Fire,
        Action::PickUp,
        Action::Automap,
        Action::Inventory,
        Action::Find,
        Action::Teleport,
        Action::Parent,
        Action::Leave,
    ];

    /// Whether the action lasts while its key is held (walking, turning) instead of happening once.
    pub fn held(self) -> bool {
        matches!(
            self,
            Action::Forward
                | Action::Back
                | Action::StrafeLeft
                | Action::StrafeRight
                | Action::TurnLeft
                | Action::TurnRight
        )
    }
}

/// The keys the settings offer for an action.
pub const KEYS: &[&str] = &[
    "a",
    "b",
    "c",
    "d",
    "e",
    "f",
    "g",
    "h",
    "i",
    "j",
    "k",
    "l",
    "m",
    "n",
    "o",
    "p",
    "q",
    "r",
    "s",
    "t",
    "u",
    "v",
    "w",
    "x",
    "y",
    "z",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "tab",
    "space",
    "backspace",
    "escape",
    "enter",
    "/",
    ".",
    ",",
    ";",
    "-",
    "=",
    "[",
    "]",
    "home",
    "end",
    "pageup",
    "pagedown",
    "insert",
    "delete",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FpsKeys {
    pub forward: String,
    pub back: String,
    pub strafe_left: String,
    pub strafe_right: String,
    pub turn_left: String,
    pub turn_right: String,
    #[serde(rename = "use")]
    pub use_item: String,
    pub fire: String,
    pub pick_up: String,
    pub automap: String,
    pub inventory: String,
    pub find: String,
    pub teleport: String,
    pub parent: String,
    pub leave: String,
}

impl Default for FpsKeys {
    fn default() -> Self {
        let k = |s: &str| s.to_owned();
        FpsKeys {
            forward: k("w"),
            back: k("s"),
            strafe_left: k("a"),
            strafe_right: k("d"),
            turn_left: k("j"),
            turn_right: k("l"),
            use_item: k("e"),
            fire: k("f"),
            pick_up: k("q"),
            automap: k("tab"),
            inventory: k("i"),
            find: k("/"),
            teleport: k("t"),
            parent: k("backspace"),
            leave: k("escape"),
        }
    }
}

impl FpsKeys {
    pub fn get(&self, a: Action) -> &str {
        match a {
            Action::Forward => &self.forward,
            Action::Back => &self.back,
            Action::StrafeLeft => &self.strafe_left,
            Action::StrafeRight => &self.strafe_right,
            Action::TurnLeft => &self.turn_left,
            Action::TurnRight => &self.turn_right,
            Action::Use => &self.use_item,
            Action::Fire => &self.fire,
            Action::PickUp => &self.pick_up,
            Action::Automap => &self.automap,
            Action::Inventory => &self.inventory,
            Action::Find => &self.find,
            Action::Teleport => &self.teleport,
            Action::Parent => &self.parent,
            Action::Leave => &self.leave,
        }
    }

    pub fn set(&mut self, a: Action, key: &str) {
        let slot = match a {
            Action::Forward => &mut self.forward,
            Action::Back => &mut self.back,
            Action::StrafeLeft => &mut self.strafe_left,
            Action::StrafeRight => &mut self.strafe_right,
            Action::TurnLeft => &mut self.turn_left,
            Action::TurnRight => &mut self.turn_right,
            Action::Use => &mut self.use_item,
            Action::Fire => &mut self.fire,
            Action::PickUp => &mut self.pick_up,
            Action::Automap => &mut self.automap,
            Action::Inventory => &mut self.inventory,
            Action::Find => &mut self.find,
            Action::Teleport => &mut self.teleport,
            Action::Parent => &mut self.parent,
            Action::Leave => &mut self.leave,
        };
        key.clone_into(slot);
    }

    /// The action bound to `key`; the arrow keys walk and turn in any case.
    pub fn action(&self, key: &str) -> Option<Action> {
        match key {
            "up" => return Some(Action::Forward),
            "down" => return Some(Action::Back),
            "left" => return Some(Action::TurnLeft),
            "right" => return Some(Action::TurnRight),
            _ => {}
        }
        Action::ALL.into_iter().find(|&a| self.get(a).eq_ignore_ascii_case(key))
    }
}
