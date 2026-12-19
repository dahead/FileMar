//! The 2D platformer view (mode `"Platformer"`), UI-free: a folder is a side-scrolling level a small character runs and
//! jumps through. The items stand along the level in the list's own order, files on pedestals as high as their size
//! class (every one reachable with a single jump), subfolders as narrow houses in a row behind them, the files of a
//! group (of "Group by", or of the sort: a letter, a year, a type, a size class) in a zone of their own; the level's
//! left end leads up to the parent folder. A folder with more items than one level holds is cut into parts joined at
//! their ends. [`level`] lays a level out on the [`terrain`] (pedestals and steps), [`house`] sizes the houses,
//! [`body`] moves the character (forgiving jumps: coyote time, jump buffering, variable height), [`bell`] rings the
//! bell over a file that toggles its selection (while the bells are shown), [`reach`] checks that a level can be
//! walked without ringing one, [`kind`] picks a folder's theme family, [`exhibit`] says what an item is shown as,
//! [`zone`] names the zones, [`settings`] holds the view's preferences and keys.

mod bell;
mod body;
mod exhibit;
mod house;
mod kind;
mod level;
mod reach;
mod settings;
mod terrain;
mod zone;
pub(crate) use bell::{Bells, RISE as BELL_RISE, SIZE as BELL_SIZE};
pub(crate) use body::{Body, Facing, HALF_W, Input};
pub(crate) use exhibit::{Exhibit, FileProblem, HouseKind, MarkShape};
pub(crate) use house::{HOUSE_W, House, TALL as HOUSE_TALL, height as house_height, lit as house_lit};
pub(crate) use kind::{Content, Family, Ground, ThemeId, classify};
pub(crate) use level::{
    Entry, EntryKind, FILE_W, GROUND, HouseIx, Level, ObjectIx, PartIx, TERRACE, TILE_PX, WAY_REACH, WAY_UP_X,
};
pub(crate) use reach::check as check_reach;
pub(crate) use settings::{Action, PlatPixels, PlatSettings};
pub(crate) use terrain::{EPS as TERRAIN_EPS, FloorKind, SizeClass, Span};
pub(crate) use zone::{ZoneName, Zoning};
