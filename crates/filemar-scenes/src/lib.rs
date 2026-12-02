//! filemar's scene models of the special views: the 3D landscape (`scape`), the timeline's skyline (`timeline`),
//! metro, first person (`fps`), platformer (`plat`), space, calendar and library. Presentation models over file data
//! from `filemar-fs`: no UI, no application model (folder colors and tags come in as data), no platform code. Each
//! view's saved preferences are plain records here, kept in the view's own section of the settings.

pub mod calendar;
pub mod fps;
pub mod library;
pub mod metro;
pub mod plat;
pub mod scape;
pub mod space;
pub mod timeline;
