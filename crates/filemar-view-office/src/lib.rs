//! The office view (`MODE`): a planner in a 3D office that shows what the user worked on, what is up today and what is
//! planned next. It always shows the whole office, whatever folder the tab shows. [`model`] holds its projects, tasks
//! and notes and their rules, UI-free.
//!
//! `OfficeView` only composes its parts: the [`room`] (walls, window, desk and their light), the [`viewer`] who stands
//! in it, walks and looks around, and the [`pointer`]. While much moves ([`unrest`]), the picture is less sharp.
//! [`paint`] draws a frame, [`input`] turns mouse and keys into steps of the viewer and uses of the room's things. The
//! [`wall_calendar`] shows what the projects have when, and chooses the one the user works on; its notes and tasks hang
//! on the pinboard ([`board`]). The sheets are [`papers`], and what stands on them is a [`print`]. [`editor`] is the
//! sheet the user writes on. On the [`desk`] stand the timer and the clock radio, which go by the [`clockwork`], and
//! more, which the user can place anew ([`placing`]); [`focus`] is what the keyboard is on. All of it is about the
//! [`current`] project, which has one [`badge`] everywhere. The [`computer`] on the desk manages the projects and their
//! files, and those of the project on the desk lie there as papers too ([`documents`]), both with their [`thumbnails`]; the user's own
//! [`pictures`] stand there in frames. On the [`seasons_picture`] they choose the season outside. When the user takes up another
//! project, its papers and notes take the place of the old ones in an [`exchange`]. Files are clipped to a project with
//! a [`clip`]. The app keeps the office for all windows ([`keeper`]) and works on the files ([`disk`]).

mod badge;
mod board;
mod changes;
mod clip;
pub mod clockwork;
mod computer;
mod current;
mod dates;
mod desk;
pub mod disk;
mod documents;
mod editor;
mod exchange;
mod focus;
mod input;
pub mod keeper;
mod list_view;
pub mod model;
mod paint;
mod paper_font;
mod papers;
mod pictures;
mod placing;
mod pointer;
mod prefs;
mod print;
mod repeat;
mod room;
mod scout;
mod seasons_picture;
mod thumbnails;
mod unrest;
mod vessel;
mod viewer;
mod wall_calendar;
mod wording;

use filemar_core::settings::{ModeId, ViewId};
use filemar_ui_base::anim::Motion;
use filemar_ui_base::pen::Pen;
use filemar_view::registry::{DeepUse, FolderChange, GroupUse, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::view_submenu::{SubmenuPart, ViewSubmenu};

/// The view's mode.
const MODE: ModeId = ModeId::new("Office");

/// A pinboard with two sheets over a desk.
fn icon(p: &mut Pen<'_>) {
    p.rect(0.0, -3.5, 13.0, 7.0);
    p.fill_rect(-3.0, -3.5, 3.0, 3.0);
    p.fill_rect(2.5, -3.5, 3.0, 3.0);
    p.line((-7.5, 3.0), (7.5, 3.0));
    p.line((-5.5, 3.0), (-5.5, 7.0));
    p.line((5.5, 3.0), (5.5, 7.0));
}

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ViewId::new("office"),
    modes: &[ModeSpec {
        mode: MODE,
        label: filemar_i18n::tr_mark!("cmd.office"),
        icon: ModeIcon(icon),
        submenu: Some(ViewSubmenu::ExploreViews),
        part: SubmenuPart::Third,
    }],
    commands: &[],
    make: make_of::<OfficeView>,
    empty: empty_of::<OfficeView>,
    folder_look: false,
    stays_on_browse: false,
    folder_change: FolderChange::StaysInPlace,
    marks_type_ahead: false,
    filter_marks: &[],
    deep: DeepUse::Drops,
    groups: GroupUse::Passes,
    settings: Some(prefs::SETTINGS),
    forget_widths: None,
};

#[derive(Default)]
struct OfficeView {
    room: room::Room,
    viewer: viewer::Viewer,
    pointer: pointer::Pointer,
    /// Whether the picture moves.
    unrest: unrest::Unrest,
    calendar: wall_calendar::WallCalendar,
    board: board::Pinboard,
    /// Whether the last click hit free cork: a second one makes a task there.
    free_click: bool,
    /// The last click made a new task: the second one of a double click belongs to it.
    made_task: bool,
    /// What the last click hit: a second one brings it close.
    clicked: Option<room::Thing>,
    /// The computer on the desk.
    computer: computer::Computer,
    /// The things on the desk and under it.
    desk: desk::Desk,
    /// The papers on the desk.
    documents: documents::Documents,
    /// The desk pad below them.
    pad: documents::pad::DeskPad,
    /// The picture frames on the desk.
    pictures: pictures::FramedPictures,
    /// The picture of the four seasons on the wall.
    seasons: seasons_picture::SeasonsPicture,
    /// The furnishing the user turns.
    turning: Option<placing::Turning>,
    /// What the keyboard is on.
    chosen: Option<focus::Stop>,
    /// Where the user went under the desk from with a sheet in their hand.
    carried_from: Option<viewer::Stand>,
    /// Where the reading glasses were in the last frame.
    glasses: desk::Glasses,
    /// The hand that turns the timer.
    grip: Option<desk::Grip>,
    /// What the user goes to it for with the next frame.
    to_visit: Option<computer::Visit>,
    /// What the computer is to show with the next frame without the user going to it.
    to_show: Option<computer::Visit>,
    /// The project whose files were last looked for, while it is on the desk.
    looked_for: Option<model::ProjectId>,
    /// The sheet the user writes on.
    editor: Option<editor::Editor>,
    /// The sheet that is taken from the board with the next frame.
    to_open: Option<board::ToOpen>,
    /// The room of this frame with its elements, from their layout to the paint.
    frame: Option<paint::Picture>,
    /// When (seconds of the animation clock) the next frame comes by itself, for the light outside and the clocks.
    next_look: Option<f64>,
    /// How much the view animates, from the last `settings_changed`.
    motion: Motion,
}
