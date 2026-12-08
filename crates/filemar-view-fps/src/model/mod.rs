//! The first-person view (mode `"Fps"`), UI-free: a folder is a room on a grid of cells, walls standing on whole
//! cells like in the early 2.5D shooters, every cell with its own floor and ceiling height. Subfolders are doors in
//! a gallery deeper down, the parent folder is the exit door right behind the spawn point, files stand on terraces
//! as sprites. A folder with more items than one room holds is split into wings (rooms of the same folder, reached
//! through wing doors from a hall) by [`plan`]. [`room`] holds a room, [`layout`] lays it out, [`ray`] marches the
//! rays through its cells, [`walk`] moves the player with collision, [`settings`] holds the view's preferences
//! (field of view, mouse, key bindings) and [`weapon`] what the player holds.

mod layout;
mod plan;
mod ray;
mod room;
mod settings;
mod walk;
mod weapon;
pub(crate) use layout::Style;
pub(crate) use plan::{Plan, Wing, WingId, guide_word, plan};
pub(crate) use ray::{March, Side};
pub(crate) use room::{Cell, DoorIx, Facing, Opening, Pose, Room};
pub(crate) use settings::{Action, CrosshairColor, CrosshairSize, Fov, FpsSettings, MouseSpeed, PixelSize};
pub(crate) use walk::{Glide, Player};
pub(crate) use weapon::{Task, Weapon};
