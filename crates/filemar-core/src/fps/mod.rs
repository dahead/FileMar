//! The first-person view (`ViewMode::Fps`), UI-free: a folder is a room on a grid of cells, walls standing on whole
//! cells like in the early 2.5D shooters, every cell with its own floor and ceiling height. Subfolders are doors in
//! a gallery deeper down, the parent folder is the exit door right behind the spawn point, files stand on terraces
//! as sprites. A folder with more items than one room holds is split into wings (rooms of the same folder, reached
//! through wing doors from a hall) by [`plan`]. [`room`] holds a room, [`layout`] lays it out, [`ray`] marches the
//! rays through its cells, [`walk`] moves the player with collision, [`settings`] holds the view's preferences
//! (field of view, mouse, key bindings) and [`weapon`] what the player holds.

pub mod layout;
pub mod plan;
pub mod ray;
pub mod room;
pub mod settings;
pub mod walk;
pub mod weapon;
