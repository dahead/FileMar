//! The picture view (`MODE`, its UI-free [`model`]): a folder as a wall of large tiles without borders or gaps, a
//! picture's tile filled by its thumbnail. The user chooses the tiles' shape ([`model::TileForm`]) in the View menu
//! or the settings: squares the pictures are cropped to, squares that show each picture whole, or lines of equally
//! high tiles that keep each picture's own shape. Folders and other files are plain dark tiles with icon and name.
//! The tile under the pointer shows its picture's name and size in pixels along its lower edge; a click only selects,
//! as in the classic views. Zooming makes the pictures larger, so fewer are in view, in the view's own steps.
//!
//! Items, order and selection are the list's, and the tiles are laid out as its own geometry
//! (`filemar_view::media_tiles`), so selecting, the rubber band, dragging, the keyboard and scrolling work as in the
//! icon views. The pictures' sizes are read from the files' headers on a worker ([`sizes`]): all of them for tiles in
//! their own shapes, which are laid out again as sizes arrive ([`wall`]), else only the hovered one's. [`paint`]
//! paints a frame, [`list_view`] is the view's interface, [`settings`] its rows on the settings pages.

mod list_view;
mod model;
mod paint;
mod settings;
mod sizes;
mod wall;

use crate::model::PicturePrefs;
use crate::sizes::Sizes;
use crate::wall::Wall;
use filemar_core::settings::{ModeId, ViewId};
use filemar_core::view_sections::Section;
use filemar_ui_base::pen::Pen;
use filemar_view::registry::{DeepUse, FolderChange, GroupUse, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::rows::Header;
use filemar_view::view_submenu::{SubmenuPart, ViewSubmenu};
use std::sync::Arc;

/// The view's id, the name of its section of the settings.
pub(crate) const ID: ViewId = ViewId::new("picture");

/// The view's mode.
pub(crate) const MODE: ModeId = ModeId::new("Pictures");

/// The view's section of the settings.
pub(crate) const PREFS: Section<PicturePrefs> = Section::new(ID);

/// A framed picture of mountains below the sun.
fn icon(p: &mut Pen<'_>) {
    p.rect(0.0, 0.0, 15.0, 12.0);
    p.fill_circle(3.6, -2.6, 1.4);
    p.polyline(&[(-7.0, 4.0), (-2.6, -1.4), (1.2, 3.0), (3.4, 1.0), (7.0, 4.4)]);
}

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[ModeSpec {
        mode: MODE,
        label: filemar_i18n::tr_mark!("cmd.pictures"),
        icon: ModeIcon(icon),
        submenu: Some(ViewSubmenu::MediaViews),
        part: SubmenuPart::First,
    }],
    commands: list_view::COMMANDS,
    make: make_of::<PictureWall>,
    empty: empty_of::<PictureWall>,
    folder_look: false,
    stays_on_browse: false,
    folder_change: FolderChange::TurnsPage,
    marks_type_ahead: false,
    filter_marks: &[],
    deep: DeepUse::Drops,
    groups: GroupUse::Shows,
    settings: Some(settings::SETTINGS),
    forget_widths: None,
};

/// The view's state in one list.
#[derive(Default)]
pub(crate) struct PictureWall {
    /// The view's section of the settings as it was when the view last heard of them.
    prefs: Arc<PicturePrefs>,
    /// The list's rows component paints its rubber band and scroll bar under a header; the wall shows none.
    header: Header,
    /// The pictures' sizes read so far.
    sizes: Sizes,
    /// The tiles as they were last laid out.
    wall: Wall,
}
