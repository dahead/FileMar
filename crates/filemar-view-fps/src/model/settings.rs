//! Preferences of the first-person view: field of view, mouse, head bob, crosshair, label contrast, pixel size and
//! the key of every action (GPUI key names: `"w"`, `"tab"`, `"/"`, `"backspace"`). The arrow keys always walk and
//! turn as well, whatever the bindings say.

use filemar_core::keys::Key;
use filemar_view::explore::keys::{ExploreAction, KeyBindings};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct FpsSettings {
    pub fov: Fov,
    pub mouse_speed: MouseSpeed,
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
            fov: Fov::default(),
            mouse_speed: MouseSpeed::default(),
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

/// The horizontal field of view, stored as its degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u16", into = "u16")]
pub(crate) enum Fov {
    Deg60,
    #[default]
    Deg75,
    Deg90,
    Deg105,
}

impl Fov {
    pub(crate) const ALL: [Fov; 4] = [Fov::Deg60, Fov::Deg75, Fov::Deg90, Fov::Deg105];

    pub(crate) fn degrees(self) -> u16 {
        match self {
            Fov::Deg60 => 60,
            Fov::Deg75 => 75,
            Fov::Deg90 => 90,
            Fov::Deg105 => 105,
        }
    }

    pub(crate) fn radians(self) -> f32 {
        f32::from(self.degrees()).to_radians()
    }
}

/// Stored degrees that are none of the offered ones (a hand-written settings file) give the nearest one.
impl From<u16> for Fov {
    fn from(degrees: u16) -> Fov {
        Fov::ALL.into_iter().min_by_key(|f| f.degrees().abs_diff(degrees)).unwrap_or_default()
    }
}

impl From<Fov> for u16 {
    fn from(fov: Fov) -> u16 {
        fov.degrees()
    }
}

/// The mouse look speed, 1 (slow) to 10 (fast), stored as that number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub(crate) struct MouseSpeed(u8);

impl MouseSpeed {
    const SLOWEST: u8 = 1;
    const FASTEST: u8 = 10;
    const MIDDLE: u8 = 5;

    /// Every speed, the slowest first.
    pub(crate) fn all() -> impl Iterator<Item = MouseSpeed> {
        (Self::SLOWEST..=Self::FASTEST).map(MouseSpeed)
    }

    /// The speed's number as the settings show it.
    pub(crate) fn number(self) -> u8 {
        self.0
    }

    /// How much faster than the middle speed the view turns.
    pub(crate) fn factor(self) -> f32 {
        f32::from(self.0) / f32::from(Self::MIDDLE)
    }
}

impl Default for MouseSpeed {
    fn default() -> Self {
        MouseSpeed(Self::MIDDLE)
    }
}

/// A stored number outside the range gives the nearest speed.
impl From<u8> for MouseSpeed {
    fn from(n: u8) -> MouseSpeed {
        MouseSpeed(n.clamp(Self::SLOWEST, Self::FASTEST))
    }
}

impl From<MouseSpeed> for u8 {
    fn from(speed: MouseSpeed) -> u8 {
        speed.0
    }
}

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
