//! The 2D platformer view (`ViewMode::Platformer`), UI-free: a folder is a side-scrolling level a small character
//! runs and jumps through. The items stand along the level in the list's own sort order, files on the ground or on
//! low floating ledges (every one reachable with a single jump), subfolders as doors on the ground, signposts where
//! a sort group starts (a letter, a year, a type, a size class); the level's left end leads up to the parent
//! folder. A folder with more items than one level holds is cut into parts joined at their ends. [`level`] lays a
//! level out, [`body`] moves the character (forgiving jumps: coyote time, jump buffering, variable height, ledges
//! passable from below), [`sign`] names the sort groups, [`settings`] holds the view's preferences and keys.

pub mod body;
pub mod level;
pub mod settings;
pub mod sign;
