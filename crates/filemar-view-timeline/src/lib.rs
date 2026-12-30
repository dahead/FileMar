//! The timeline view of the list (`MODE`, towers in the UI-free `model::skyline`): the shown items as a skyline along
//! one time axis (horizontal, oldest left, or vertical, oldest at the top, from the settings), one tower per unit of
//! time that holds items, its segments one item each in its class's tint and as tall as the logarithm of its size (a
//! folder: of its entry count), the axis labels on the ground below. Empty units take no room. The view scales itself:
//! a folder comes in with the unit that tells its items apart best while the whole skyline still fits the view, its
//! towers spread over the width; the wheel changes the pitch and goes on to the next finer or coarser unit at its ends
//! (kept until the tab opens another folder, saved with a folder's view), keeping the skyline's length: days grow wide
//! and then part into hours, which grow wider still. Towers wide enough show their segments' icon, name or thumbnail
//! ([`detail`]) and stack them, each tower in its own columns and height, so that they get as large as its room allows;
//! the hovered tower or axis label is summed up on a plaque on the ground ([`plaque`]); the watcher's changes grow,
//! crumble and fly ([`live`]); Alt+hover and type-ahead light up their matches ([`spot`]). The scenery stands still
//! ([`scenery`]): the sky goes from deep
//! night on the oldest side to dawn on the newest, the coarser unit stands as faint silhouettes behind the towers,
//! weekend days and night hours darken the ground, and files changed within the last day have a lit window. The dots of
//! a jump and the fade of a cut tower have tooltips ([`tips`]); a far way to the keyboard's item or a label's range
//! glides ([`glide`]). Items are the list's own, so selection, commands, context menu and drags work as in every view
//! ([`input`] for mouse and keys, [`paint`], [`axis`] and [`fx`] for a frame, [`frame`] for where things lie on screen,
//! [`zoom`] for the pitch, [`sync`] for the towers, [`scan`] for the folders' entry counts).

mod axis;
mod detail;
mod frame;
mod fx;
mod glide;
mod input;
mod list_view;
mod live;
mod model;
mod paint;
mod plaque;
mod prefs;
mod scan;
mod scenery;
mod spot;
mod sync;
mod theme;
mod tips;
mod zoom;

use filemar_core::settings::ViewId;
use filemar_fs::listing::Row;
use filemar_ui_base::pen::Pen;
use filemar_view::registry::{FolderChange, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
use frame::{Frame, Hit, Stand};
use zoom::Zoom;

use crate::model::Skyline;
use crate::model::{AxisTime, Pitch, PosVec, Shape, SkyPos, StackClass, Stretch, TimeUnit, When};
use crate::theme as tm;
use filemar_core::settings::ColumnId;
use filemar_core::settings::ModeId;
use filemar_fs::listing::{DateKind, ItemIx, ItemVec, Listing};
use filemar_fs::time::Timestamp;
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_view::built::{Built, ViewStamp};
use filemar_view::core::ListCore;
use filemar_view::core::NamedRef;
use filemar_view::subfolder_counts::SubfolderCounts;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_parts::Hover;
use std::path::PathBuf;

/// The view's id, the address of its worker messages.
pub(crate) const ID: ViewId = ViewId::new("timeline");
/// Its preferences: its section of the settings.
const PREFS: filemar_core::view_sections::Section<TimelinePrefs> = filemar_core::view_sections::Section::new(ID);

/// Its section of a folder's look (`ViewSpec::folder_look`: a tab browsing on drops it).
const LOOK: filemar_core::view_sections::Section<TimelineLook> = filemar_core::view_sections::Section::new(ID);

#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct TimelineLook {
    /// The unit the user zoomed to (`None`: the one fitting the folder's time span).
    unit: Option<TimeUnit>,
}

#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct TimelinePrefs {
    /// How it lies: running from left to right, or from top to bottom; stored as the bool `vertical`.
    #[serde(rename = "vertical", with = "filemar_ui_base::axis::vertical_flag")]
    orientation: Orientation,
}

/// The view's mode.
pub(crate) const MODE: ModeId = ModeId::new("Timeline");

/// An axis with three events, their stems above and below it.
fn icon(p: &mut Pen<'_>) {
    p.line((-7.5, 0.0), (7.5, 0.0));
    p.fill_circle(-4.5, 0.0, 1.8);
    p.fill_circle(0.5, 0.0, 1.8);
    p.fill_circle(5.0, 0.0, 1.8);
    p.line((-4.5, 0.0), (-4.5, -5.5));
    p.line((0.5, 0.0), (0.5, 5.5));
    p.line((5.0, 0.0), (5.0, -5.5));
}

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[ModeSpec {
        mode: MODE,
        label: filemar_i18n::tr_mark!("cmd.timeline"),
        icon: ModeIcon(icon),
        submenu: Some(filemar_view::view_submenu::ViewSubmenu::DataViews),
        part: filemar_view::view_submenu::SubmenuPart::Second,
    }],
    commands: list_view::COMMANDS,
    make: make_of::<Timeline>,
    empty: empty_of::<Timeline>,
    folder_look: true,
    stays_on_browse: false,
    folder_change: FolderChange::TurnsPage,
    marks_type_ahead: true,
    filter_marks: &[],
    deep: filemar_view::registry::DeepUse::Drops,
    groups: filemar_view::registry::GroupUse::Passes,
    settings: None,
    forget_widths: None,
};

/// The date the timeline shows: one of a file's dates, or the time its metadata last changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AxisDate {
    Kind(DateKind),
    Changed,
}

impl AxisDate {
    /// The date shown for a list sorted by column `key`: the sorted date column's, else the modified date.
    fn of_sort(key: ColumnId) -> AxisDate {
        [AxisDate::Kind(DateKind::Created), AxisDate::Kind(DateKind::Accessed), AxisDate::Changed]
            .into_iter()
            .find(|date| date.column() == key)
            .unwrap_or(AxisDate::Kind(DateKind::Modified))
    }

    /// The column that shows this date.
    fn column(self) -> ColumnId {
        match self {
            AxisDate::Kind(DateKind::Modified) => ColumnId::MODIFIED,
            AxisDate::Kind(DateKind::Created) => ColumnId::CREATED,
            AxisDate::Kind(DateKind::Accessed) => ColumnId::ACCESSED,
            AxisDate::Changed => ColumnId::CHANGED,
        }
    }

    /// This date of `item`, where the file system records it.
    fn of(self, listing: &Listing, item: ItemIx) -> Option<Timestamp> {
        match self {
            AxisDate::Kind(kind) => listing.date(item, kind),
            AxisDate::Changed => listing.changed(item),
        }
    }
}

/// What the items' times and classes come from: the shown items, what they hold (content version) and the date
/// shown.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ItemsKey {
    view: ViewStamp,
    content: u64,
    date: AxisDate,
}

/// Where a new unit lands: the tower standing at `when` comes to the screen position `at` along the axis.
#[derive(Clone, Copy)]
struct Anchor {
    when: When,
    at: f32,
}

/// A label of the axis on screen, and what it names.
#[derive(Clone, Copy)]
struct AxisLabel {
    rect: Rect,
    stretch: Stretch,
}

/// The items in the skyline's order, and each shown item's position in it.
#[derive(Default)]
pub(crate) struct Order {
    pub(crate) by_pos: PosVec<ItemIx>,
    item_pos: ItemVec<Option<SkyPos>>,
}

impl Order {
    /// The position of `item` in the skyline's order.
    pub(crate) fn pos_of(&self, item: ItemIx) -> Option<SkyPos> {
        self.item_pos.get(item).copied().flatten()
    }
}

/// One build of the towers, counted: what a press, a summary or a spotlight was made on is void once they were
/// built anew.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct TowersBuild(u64);

impl TowersBuild {
    /// The build after this one.
    fn next(self) -> TowersBuild {
        TowersBuild(self.0 + 1)
    }

    /// How many builds came before this one.
    pub(crate) fn count(self) -> u64 {
        self.0
    }
}

/// The folder and the unit the view was set up for.
#[derive(Clone, PartialEq, Eq)]
struct ScaledFor {
    folder: PathBuf,
    unit: TimeUnit,
}

/// The items in the skyline's order with what they were built for, and the scratch they are built from.
#[derive(Default)]
struct Towers {
    /// The items in the skyline's order, for the towers (counted by `placed`) and the shown items they were built
    /// for.
    order: Built<(TowersBuild, ViewStamp), Order>,
    items_built: Option<ItemsKey>,
    /// The unit the towers were built for.
    built_unit: Option<TimeUnit>,
    /// The build of the towers standing now.
    placed: TowersBuild,
    /// Where each row of the towers standing now stands on the axis, and (scratch) in its tower.
    times: Vec<When>,
    classes: Vec<StackClass>,
    /// Scratch: the items' known times ascending.
    sorted: Vec<AxisTime>,
}

/// The time unit and the pitch along the axis, and what decides them.
struct Scale {
    unit: TimeUnit,
    fitting: Vec<TimeUnit>,
    /// What each fitting unit makes of the items, coarsest first.
    shapes: Vec<(TimeUnit, Shape)>,
    /// The unit that fits the items best.
    automatic: TimeUnit,
    scaled_for: Option<ScaledFor>,
    /// Where a new unit lands.
    pending_anchor: Option<Anchor>,
    pitch: Pitch,
    /// The pitch spreads the towers over the view (until the user zooms).
    fitted: bool,
    /// The pitch a new unit reached by zooming starts with (the skyline keeps its length).
    pending_pitch: Option<Pitch>,
    /// The unit changes because the user asked for it (by zooming), not because another fits the items better.
    unit_requested: bool,
}

impl Default for Scale {
    fn default() -> Self {
        Scale {
            unit: TimeUnit::Months,
            fitting: Vec::new(),
            shapes: Vec::new(),
            automatic: TimeUnit::Months,
            scaled_for: None,
            pending_anchor: None,
            pitch: Pitch::START,
            fitted: true,
            pending_pitch: None,
            unit_requested: false,
        }
    }
}

/// How the view moves: a zoom and a glide in progress, and the cursor item the view last scrolled to.
#[derive(Default)]
struct Motion {
    zoom: Option<Zoom>,
    glide: Option<glide::Glide>,
    followed: Option<NamedRef>,
}

/// The axis labels of the last paint, and their scratch buffer.
#[derive(Default)]
struct AxisLabels {
    labels: Vec<AxisLabel>,
    buf: String,
}

/// The skyline's scenery: the watcher's changes on screen, the effects and the lit windows.
#[derive(Default)]
struct Scenery {
    live: live::Live,
    fx: fx::Effects,
    recent: scenery::Recent,
}

/// The folders' weights: their scan, the scans that arrived (the weights are set for one of them), and the folders'
/// entry counts.
#[derive(Default)]
struct Weights {
    scan: scan::ScanState,
    scans: u64,
    weighed: Option<u64>,
    counts: SubfolderCounts,
}

#[derive(Default)]
pub(crate) struct Timeline {
    /// The settings as the view reads them, from the last `settings_changed`.
    prefs: prefs::Prefs,
    sky: Skyline,
    towers: Towers,
    scale: Scale,
    motion: Motion,
    frame: Frame,
    axis: AxisLabels,
    hover: Hover<Hit>,
    /// The summary of the hovered tower or label.
    plaque: plaque::PlaqueCache,
    scenery: Scenery,
    /// The items lit by Alt+hover or type-ahead.
    spot: spot::Spot,
    input: input::InputState,
    weights: Weights,
}

impl Timeline {
    /// The scroll offset along the axis, and setting it.
    fn offset(&self, vcx: &ViewRead<'_>) -> f32 {
        self.frame.lane().of(vcx.core.viewport().scroll().offset)
    }

    fn set_offset(&mut self, vcx: &mut ViewMut<'_>, offset: f32) {
        self.frame.lane().set(&mut vcx.core.viewport_mut().scroll_mut().offset, offset);
    }

    /// The items in the skyline's order, while the towers were built for the items shown now; `None` between a
    /// change of the list and the next paint.
    pub(crate) fn order(&self, vcx: &ViewRead<'_>) -> Option<&Order> {
        self.towers.order.get((self.towers.placed, vcx.core.view_stamp()))
    }

    /// Whether the towers were built for the items shown now (input before the next paint may find them stale).
    fn current(&self, vcx: &ViewRead<'_>) -> bool {
        self.order(vcx).is_some()
    }

    /// The row of the item under window point `p` (drop targets).
    pub(crate) fn row_under(&self, vcx: &ViewRead<'_>, p: V2) -> Option<Row> {
        if !self.current(vcx) {
            return None;
        }
        let pos = self.hit(p)?.segment()?;
        self.sky.row_at(pos)
    }

    /// The view counts the cursor item as followed (it scrolls there, or the user put it there).
    fn follows_cursor(&mut self, core: &ListCore) {
        self.motion.followed = core.sel().cursor().map(|c| core.content().named_ref(c));
    }

    /// The position of `item` in the skyline's order, while it is the one of the items shown now.
    fn pos_of(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<SkyPos> {
        self.order(vcx)?.pos_of(item)
    }

    /// Where the rename field goes in the timeline: beside the item's segment.
    pub(crate) fn field_rect(&self, vcx: &ViewRead<'_>, item: ItemIx, height: f32) -> Option<Rect> {
        let seg = self.segment_rect(self.pos_of(vcx, item)?)?;
        let area = self.frame.area;
        let x = (seg.right() + 8.0).min(area.right() - tm::RENAME_WIDTH - 4.0).max(area.left() + 4.0);
        let y = (seg.center().y - height / 2.0).clamp(area.top() + 4.0, area.bottom() - height - 4.0);
        Some(Rect::from_min_size(v2(x, y), v2(tm::RENAME_WIDTH, height)))
    }

    /// The date the timeline shows: the sorted date column's, else the modified date.
    fn source(&self, vcx: &ViewRead<'_>) -> AxisDate {
        AxisDate::of_sort(vcx.core.shown().sort().key)
    }

    /// The unit the timeline's towers stand in, once there are towers.
    pub(crate) fn unit(&self, vcx: &ViewRead<'_>) -> Option<TimeUnit> {
        self.towers.built_unit.filter(|_| vcx.core.mode() == crate::MODE && !self.sky.is_empty())
    }

    /// What the status bar says of the timeline: the date it shows and the unit of its towers ("Timeline: Date
    /// created · months"), since the view itself shows neither.
    pub(crate) fn status_line(&self, vcx: &ViewRead<'_>) -> Option<String> {
        let column = vcx.host().columns().get(self.source(vcx).column());
        let date = filemar_i18n::t(column.map_or("", |spec| spec.label));
        Some(match self.unit(vcx)? {
            TimeUnit::Years => filemar_i18n::tf!("timeline.status_years", date),
            TimeUnit::Months => filemar_i18n::tf!("timeline.status_months", date),
            TimeUnit::Days => filemar_i18n::tf!("timeline.status_days", date),
            TimeUnit::Hours => filemar_i18n::tf!("timeline.status_hours", date),
        })
    }

    /// The view was switched to the timeline: it comes in with its time travel.
    pub(crate) fn entered(&mut self) {
        self.scale.scaled_for = None;
    }
}
