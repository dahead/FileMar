//! The first-person view (`ViewMode::Fps`), UI-free: a folder is a room on a grid of cells, walls standing on whole
//! cells like in the early 2.5D shooters. Subfolders are doors in the walls, the parent folder is the exit door
//! right behind the spawn point, files stand on the floor as sprites. A folder with more items than one room holds
//! is split into wings (rooms of the same folder, reached through wing doors from a hall) by [`room::plan`].
//! [`room`] lays out a room, [`ray`] casts the rays that find the walls, [`walk`] moves the player with collision and
//! [`settings`] holds the view's preferences (field of view, mouse, key bindings) and [`weapon`] what the player holds.

pub mod ray;
pub mod room;
pub mod settings;
pub mod walk;
pub mod weapon;
