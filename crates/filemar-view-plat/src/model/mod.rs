//! The 2D platformer view (mode `"Platformer"`), UI-free: a folder is a side-scrolling level a small character runs
//! and jumps through. The items stand along the level in the list's own order: files side by side in narrow slots on
//! the ground and on platforms in several storeys above it, those of a group (of "Group by", or of the sort: a
//! letter, a year, a type, a size class) on platforms of their own; subfolders are round openings in tunnels under
//! the ground. The level's left end leads up to the parent folder. A folder with more items than one level holds is
//! cut into parts joined at their ends. [`level`] is a level and answers questions about it, [`plan`] lays one out,
//! [`section`] is a stretch of it with its lift and spring, [`storey`] counts its storeys, [`spot`] is a place to
//! stand, [`opening`] a folder's opening, [`body`] moves the character (forgiving jumps, dropping through floors,
//! lifts and springs), [`route`] finds and runs the quickest way to a place, [`dog`] is the search dog that runs
//! ahead to the filter's matches, [`reach`] checks that everything in a level can be reached, [`kind`] picks a
//! folder's theme family, [`world`] the world it lies in by its depth, [`daylight`] is the light of the sky by the
//! clock, [`exhibit`] says what an item is shown as, [`zone`] names the zones, [`settings`] holds the view's
//! preferences and keys.

mod body;
mod daylight;
mod dog;
mod exhibit;
mod kind;
mod level;
mod opening;
mod plan;
mod reach;
mod route;
mod section;
mod settings;
mod spot;
mod storey;
mod world;
mod zone;
pub(crate) use body::{Body, Cabin, Facing, Input, Pace, Touchdown};
pub(crate) use daylight::{DayTime, Daylight};
pub(crate) use dog::{Dog, DogStep, Wait};
pub(crate) use exhibit::{Exhibit, FileProblem, MarkShape, OpeningKind};
pub(crate) use kind::{Content, Family, ThemeId, classify};
pub(crate) use level::{
    FILE_W, Level, LevelEnd, PartIx, Placed, Platform, Secret, SectionIx, SignPlace, Span, TILE_PX, Target, WAY_UP,
    ZoneIx,
};
pub(crate) use opening::{OPENING_W, bubbles};
pub(crate) use plan::{Arrangement, Entry, EntryKind};
pub(crate) use reach::check as check_reach;
pub(crate) use route::{Guidance, QUICK, Trip};
pub(crate) use section::{Climb, Lift, Spring};
pub(crate) use settings::{Action, PlatPixels, PlatSettings};
pub(crate) use spot::Spot;
pub(crate) use storey::{Direction, GROUND, STOREY_H, Storeys, TOP_ROOM};
pub(crate) use world::World;
pub(crate) use zone::{ZoneName, Zoning};
