//! The 2D platformer view (`ViewMode::Platformer`), UI-free: a folder is a side-scrolling level a small character
//! runs and jumps through. The items stand along the level in the list's own sort order, files on pedestals as high
//! as their size class (every one reachable with a single jump), subfolders as narrow houses in a row behind them,
//! signposts where a sort group of the files starts (a letter, a year, a type, a size class); the level's left end
//! leads up to the parent folder. A folder with more items than one level holds is cut into parts joined at their
//! ends. [`level`] lays a level out on the [`terrain`] (pedestals and steps), [`house`] sizes the houses, [`body`]
//! moves the character (forgiving jumps: coyote time, jump buffering, variable height), [`bell`] rings the bell over
//! a file that toggles its selection, [`reach`] checks that a level can be walked without ringing one, [`discard`]
//! measures files thrown away into the trash, [`kind`] picks a folder's theme family, [`sign`] names the sort
//! groups, [`settings`] holds the view's preferences and keys.

pub mod bell;
pub mod body;
pub mod discard;
pub mod house;
pub mod kind;
pub mod level;
pub mod reach;
pub mod settings;
pub mod sign;
pub mod terrain;
