//! What the player holds in the first-person view: each weapon gives the left button (and the fire key) one task,
//! held down with Shift, Ctrl or Alt it does its second one. The mouse wheel goes through them in this order, the
//! keys 1 to 4 pick one directly.

use filemar_core::keys::Key;
use filemar_fs::transfer::TransferMode;

/// Which of its two tasks a weapon does: its first, or its second (Shift, Ctrl or Alt held).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Task {
    Primary,
    Second,
}

impl Task {
    /// How the grabber drops what it carries with this task: as a copy, or (second) as a move.
    pub(crate) fn drop_mode(self) -> TransferMode {
        match self {
            Task::Primary => TransferMode::Copy,
            Task::Second => TransferMode::Move,
        }
    }
}

/// The weapons in the order the wheel goes through them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Weapon {
    /// Opens the aimed file or walks through the aimed door (second: a folder in a new tab).
    Hand,
    /// Toggles the aimed item in the selection (second: every file around it).
    #[default]
    Selector,
    /// Beams the player into the aimed folder or in front of the aimed file from afar (second: out to the parent).
    Beam,
    /// Picks the aimed item (or the tagged ones) up, or drops what it carries as a copy (second: as a move).
    Grabber,
}

impl Weapon {
    pub(crate) const ALL: [Weapon; 4] = [Weapon::Hand, Weapon::Selector, Weapon::Beam, Weapon::Grabber];

    pub(crate) fn index(self) -> usize {
        Weapon::ALL.iter().position(|&w| w == self).unwrap_or(0)
    }

    /// The weapon `steps` places further in the wheel's order (negative: back), wrapping around.
    pub(crate) fn cycled(self, steps: i32) -> Weapon {
        let n = Weapon::ALL.len() as i32;
        Weapon::ALL[(self.index() as i32 + steps).rem_euclid(n) as usize]
    }

    /// The weapon of number key `key` (`"1"` to `"4"`).
    pub(crate) fn of_key(key: Key) -> Option<Weapon> {
        let n = usize::from(key.digit()?);
        Weapon::ALL.get(n.checked_sub(1)?).copied()
    }
}
