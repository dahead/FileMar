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

mod bell;
mod body;
mod discard;
mod house;
mod kind;
mod level;
mod reach;
mod settings;
mod sign;
mod terrain;
pub use bell::{RISE as BELL_RISE, SIZE as BELL_SIZE, rung as bell_rung};
pub use body::{Body, HALF_W, Input};
pub use discard::{Measured, measure as measure_discard, room as discard_room};
pub use house::{HOUSE_W, height as house_height, lit as house_lit};
pub use kind::{Content, Family, Remembered, classify};
pub use level::{Entry, FILE_W, GROUND, Level, PART_ITEMS, TERRACE, TILE_PX, WAY_REACH, WAY_UP_X};
pub use reach::check as check_reach;
pub use settings::{Action, PlatPixels, PlatSettings};
pub use sign::{Sign, Signer};
pub use terrain::{CLASS_LIMITS, EPS as TERRAIN_EPS, FloorKind, TOP_CLASS};
