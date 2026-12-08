//! Preferences of the first-person view: field of view, mouse, head bob, crosshair, label contrast, pixel size and
//! the key of every action (GPUI key names: `"w"`, `"tab"`, `"/"`, `"backspace"`). The arrow keys always walk and
//! turn as well, whatever the bindings say.

use filemar_core::keys::Key;
use filemar_view::explore::keys::{ExploreAction, KeyBindings};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct FpsSettings {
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
    pub keys: KeyBindings<Action>,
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
            keys: KeyBindings::default(),
        }
    }
}

/// The fields of view the settings offer.
pub(crate) const FOVS: [u16; 4] = [60, 75, 90, 105];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CrosshairSize {
    Small,
    #[default]
    Medium,
    Large,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CrosshairColor {
    /// The system's accent color.
    #[default]
    Accent,
    White,
    Green,
    Yellow,
}

/// How large the world's pixels are: the height of the image the world is drawn into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum PixelSize {
    /// 200 lines, like the games of the time.
    #[default]
    Coarse,
    /// 400 lines.
    Fine,
}

impl PixelSize {
    pub(crate) fn lines(self) -> u32 {
        match self {
            PixelSize::Coarse => 200,
            PixelSize::Fine => 400,
        }
    }
}

/// What a key does in the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Action {
    Forward,
    Back,
    StrafeLeft,
    StrafeRight,
    TurnLeft,
    TurnRight,
    /// Opens the aimed file or walks through the aimed door.
    Use,
    /// Fires the held weapon (Shift: its second task).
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

impl ExploreAction for Action {
    const ALL: &'static [Action] = &[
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

    fn stored_name(self) -> &'static str {
        match self {
            Action::Forward => "forward",
            Action::Back => "back",
            Action::StrafeLeft => "strafe_left",
            Action::StrafeRight => "strafe_right",
            Action::TurnLeft => "turn_left",
            Action::TurnRight => "turn_right",
            Action::Use => "use",
            Action::Fire => "fire",
            Action::PickUp => "pick_up",
            Action::Automap => "automap",
            Action::Inventory => "inventory",
            Action::Find => "find",
            Action::Teleport => "teleport",
            Action::Parent => "parent",
            Action::Leave => "leave",
        }
    }

    fn default_key(self) -> Key {
        match self {
            Action::Forward => Key::W,
            Action::Back => Key::S,
            Action::StrafeLeft => Key::A,
            Action::StrafeRight => Key::D,
            Action::TurnLeft => Key::J,
            Action::TurnRight => Key::L,
            Action::Use => Key::E,
            Action::Fire => Key::F,
            Action::PickUp => Key::Q,
            Action::Automap => Key::Tab,
            Action::Inventory => Key::I,
            Action::Find => Key::Slash,
            Action::Teleport => Key::T,
            Action::Parent => Key::Backspace,
            Action::Leave => Key::Escape,
        }
    }

    fn held(self) -> bool {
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

    /// The arrow keys walk and turn.
    fn of_arrow(key: Key) -> Option<Action> {
        match key {
            Key::ArrowUp => Some(Action::Forward),
            Key::ArrowDown => Some(Action::Back),
            Key::ArrowLeft => Some(Action::TurnLeft),
            Key::ArrowRight => Some(Action::TurnRight),
            _ => None,
        }
    }
}
