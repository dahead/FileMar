//! The 2D platformer view (mode `"Platformer"`), UI-free: a folder is a side-scrolling level a small character runs and
//! jumps through. The items stand along the level in the list's own order, files side by side in narrow slots on the
//! flat ground, subfolders as narrow houses in a row behind them, the files of a group (of "Group by", or of the
//! sort: a letter, a year, a type, a size class) in a zone of their own; the level's left end leads up to the parent
//! folder. A folder with more items than one level holds is cut into parts joined at their ends. [`level`] lays a
//! level out, [`size`] sorts files into size classes, [`spot`] is a place to stand, [`house`] sizes the houses, [`body`] moves the character
//! (forgiving jumps: jump buffering, variable height), [`bell`] rings the bell over a file that toggles its selection
//! (while the bells are shown), [`reach`] checks that no bell rings while crossing a level and every bell rings from
//! below, [`kind`] picks a folder's theme family, [`exhibit`] says what an item is shown as, [`zone`] names the
//! zones, [`settings`] holds the view's preferences and keys.

mod bell;
mod body;
mod exhibit;
mod house;
mod kind;
mod level;
mod reach;
mod settings;
mod size;
mod spot;
mod zone;
pub(crate) use bell::{Bells, RISE as BELL_RISE, SIZE as BELL_SIZE};
pub(crate) use body::{Body, Facing, Input};
pub(crate) use exhibit::{Exhibit, FileProblem, HouseKind, MarkShape};
pub(crate) use house::{HOUSE_W, House, TALL as HOUSE_TALL, lit as house_lit};
pub(crate) use kind::{Content, Family, Ground, ThemeId, classify};
pub(crate) use level::{
    Entry, EntryKind, FILE_W, GROUND, HouseIx, Level, ObjectIx, PartIx, Secret, Span, TERRACE, TILE_PX, WAY_UP, ZoneIx,
};
pub(crate) use reach::check as check_reach;
pub(crate) use settings::{Action, PlatPixels, PlatSettings};
pub(crate) use size::SizeClass;
pub(crate) use spot::Spot;
pub(crate) use zone::{ZoneName, Zoning};
