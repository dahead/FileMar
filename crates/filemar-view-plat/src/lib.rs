//! The platformer view of the list (`MODE`, levels in the UI-free [`model`]): the tab's folder is a side-scrolling
//! level a small character runs and jumps through, drawn as pixel art in the style of the 8- and 16-bit consoles with
//! every text crisp on top. The items stand in the list's own sort order, so folder, sort and selection are the same as
//! in every other view and the window's commands work on them: files as the objects of their kind (a painting showing
//! an image's thumbnail, a television, a speaker, a chest, a scroll, a terminal, a crate) side by side on flat ground,
//! each with a small meter of its size class at its foot, related files as stacks, sparkling when changed today,
//! weathered when untouched for years; folders as narrow houses in a row behind the files (taller for more entries,
//! lit windows when something in them changed this week, a portal door for links, bars over the door where access is denied); the files of a group (of "Group by", or
//! of the sort) in a zone with its own ground and a banner on the back wall; hidden items in secret alcoves. One target is highlighted at a time: the file the character stands at, else
//! the house in front; E (Interact) always means the file, ↑ (Enter) always the house. The left end leads up to the
//! parent folder, the right end on to the next part of a large folder or to the next folder beside this one. Nothing
//! hurts: no pits, no enemies, no timer.
//!
//! [`Plat`] only composes its parts and routes between them: the level and where the character is ([`course`]), the
//! character and its controls ([`player`], [`auto`] click-to-move), the camera and the door transition ([`camera`]),
//! the carried files ([`backpack`], [`trash`] throws files away), the stacks and pictures of the shown items
//! ([`stacks`], [`thumbs`]), the folder's changes and findings ([`live`]), its zones and their names ([`zones`]), the filter's matches ([`finds`]), the bars and panels over the level ([`hud`],
//! [`panels`] the warp, fast travel and backpack lists, [`map`] the world map and the overview) and the frame's canvas
//! ([`paint`], [`kind`] picks its theme). [`input`] and [`keys`] turn mouse and keys into [`act`]ions; a frame is drawn
//! by [`render`] (the level into a small image with [`backdrop`], [`ground`] (each zone in its [`zone_tint`]), [`houses`], [`sprites`], [`bells`] and
//! [`art`]) and the [`Stage`] (the text on top: [`banners`], [`labels`], [`tag_marks`], [`bubble`]).

/// The parts a frame shows and the hit tests read, borrowed from the view's state field by field (so another part
/// can be changed beside it).
macro_rules! stage {
    ($p:expr) => {
        $crate::Stage {
            course: &$p.course,
            watch: &$p.watch,
            exhibits: &$p.exhibits,
            camera: &$p.camera,
            paint: &$p.paint,
            player: &$p.player,
            prefs: &$p.prefs,
            drop_house: $p.drop_house,
            finds: &$p.finds,
        }
    };
}

mod act;
mod art;
mod auto;
mod backdrop;
mod backpack;
mod banners;
mod bells;
mod bubble;
mod camera;
mod course;
mod finds;
mod ground;
mod help;
mod houses;
mod hud;
mod input;
mod keys;
mod kind;
mod labels;
mod list_view;
mod live;
mod map;
mod model;
mod paint;
mod panels;
mod pixels;
mod player;
mod prefs;
mod render;
mod settings;
mod sprites;
mod stacks;
mod tag_marks;
mod theme;
mod thumbs;
mod trash;
mod zone_tint;
mod zones;
mod zoom;

/// The platformer's worker messages.
pub(crate) enum PlatMsg {
    /// What the worker found out about the folder, and the list's load generation it looked at.
    Found { load: u64, found: Box<live::Found> },
    /// Files checked to throw away (whether the trash takes them, how many and how large).
    Trash(Box<trash::Checked>),
}

use crate::model::{Body, Ground, PartIx, Spot, WAY_UP};
use filemar_core::settings::ModeId;
use filemar_core::settings::ViewId;
use filemar_fs::listing::Row;
use filemar_fs::path::Place;
use filemar_ui_base::pen::Pen;
use filemar_view::registry::{ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::view_cx::{ViewMut, ViewRead};
use std::hash::{Hash, Hasher};

/// The view's id, the address of its worker messages.
pub(crate) const ID: ViewId = ViewId::new("plat");
/// Its preferences: its section of the settings (its settings rows change it too).
const PREFS: filemar_core::view_sections::Section<crate::model::PlatSettings> =
    filemar_core::view_sections::Section::new(ID);

/// The view's mode.
pub(crate) const MODE: ModeId = ModeId::new("Platformer");

/// A figure on the lower of two platforms and a coin above the upper one.
fn icon(p: &mut Pen<'_>) {
    p.thick_line((-7.5, 5.5), (0.0, 5.5), 2.0);
    p.thick_line((1.5, 1.0), (7.5, 1.0), 2.0);
    p.fill_rect(-4.0, 2.0, 3.0, 5.0);
    p.circle(4.5, -4.0, 1.9);
}

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[ModeSpec {
        mode: MODE,
        label: filemar_i18n::tr_mark!("cmd.platformer"),
        icon: ModeIcon(icon),
        submenu: Some(filemar_view::view_submenu::ViewSubmenu::ExploreViews),
        part: filemar_view::view_submenu::SubmenuPart::Second,
    }],
    commands: list_view::COMMANDS,
    make: make_of::<Plat>,
    empty: empty_of::<Plat>,
    folder_look: false,
    stays_on_browse: false,
    marks_type_ahead: false,
    filter_marks: &[MODE],
    deep: filemar_view::registry::DeepUse::Drops,
    groups: filemar_view::registry::GroupUse::Shows,
    settings: Some(settings::SETTINGS),
    forget_widths: None,
};

/// An end of the level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LevelEnd {
    /// The left end, with the way up or back.
    Start,
    /// The right end, with the way on.
    End,
}

/// What happens when a door's transition has closed.
#[derive(Clone, Debug)]
enum Then {
    Enter(Place),
    Parent,
}

/// What lies over the level.
#[derive(Default)]
enum Overlay {
    #[default]
    None,
    Map(map::MapChoice),
    Overview,
    Backpack,
    /// Every key of the view.
    Keys,
    List(filemar_view::view_parts::Finder),
}

impl Overlay {
    /// Whether opening `next` over this one closes it instead: the map, the overview, the backpack and the key help
    /// toggle; a list
    /// always opens anew (with its own source).
    fn closed_by(&self, next: &Overlay) -> bool {
        match (self, next) {
            (Overlay::Map(_), Overlay::Map(_))
            | (Overlay::Overview, Overlay::Overview)
            | (Overlay::Backpack, Overlay::Backpack)
            | (Overlay::Keys, Overlay::Keys) => true,
            (
                Overlay::None
                | Overlay::Map(_)
                | Overlay::Overview
                | Overlay::Backpack
                | Overlay::Keys
                | Overlay::List(_),
                _,
            ) => false,
        }
    }
}

/// The parts a frame shows and the hit tests read (see [`stage!`]): the level, the folder's findings, the stacks and
/// pictures, the camera, the canvas and the character.
#[derive(Clone, Copy)]
pub(crate) struct Stage<'a> {
    pub(crate) course: &'a course::Course,
    pub(crate) watch: &'a live::FolderWatch,
    pub(crate) exhibits: &'a stacks::Exhibits,
    pub(crate) camera: &'a camera::PlatCamera,
    pub(crate) paint: &'a paint::PlatCanvas,
    pub(crate) player: &'a player::PlayerControl,
    /// The settings as the view reads them.
    pub(crate) prefs: &'a prefs::Prefs,
    /// The folder (list item) of the house a drag would drop into.
    pub(crate) drop_house: Option<filemar_fs::listing::ItemIx>,
    /// The filter's matches in the level.
    pub(crate) finds: &'a finds::Finds,
}

/// The view's state: the composition of its parts; the logic lives in the parts, the state routes between them.
#[derive(Default)]
pub(crate) struct Plat {
    /// The view Esc goes back to.
    back_to: Option<ModeId>,
    course: course::Course,
    player: player::PlayerControl,
    camera: camera::PlatCamera,
    pack: backpack::Backpack,
    exhibits: stacks::Exhibits,
    screen: hud::PlatHud,
    paint: paint::PlatCanvas,
    watch: live::FolderWatch,
    /// The folder (list item) of the house a drag would drop into: it is outlined.
    drop_house: Option<filemar_fs::listing::ItemIx>,
    /// The filter's matches: selected, lit by a beam, the rest faded.
    finds: finds::Finds,
    /// The item under the pointer in the last paint and the tooltip's place (window coordinates).
    hover: filemar_view::view_parts::Hover<filemar_fs::listing::ItemIx>,
    /// The settings as the view reads them, from the last `settings_changed`.
    prefs: prefs::Prefs,
}

impl Plat {
    /// Keeps the level fitting the list (each paint): another folder starts the character anew, a change of the
    /// same folder rebuilds the level around them.
    fn sync(&mut self, vcx: &mut ViewMut<'_>) {
        let cleanup = self.prefs.own.cleanup;
        let key = course::BuiltFor {
            view: vcx.core.view_stamp(),
            content: vcx.core.content().version(),
            part: self.course.part,
            cleanup,
        };
        if self.course.built == Some(key) {
            return;
        }
        let new_folder = self.course.folder.as_ref() != vcx.core.place();
        if new_folder {
            self.course.folder = vcx.core.place().cloned();
            if let Some(place) = vcx.core.place() {
                self.screen.visited.visit(place);
            }
            self.course.part = PartIx::default();
            self.watch.live = Default::default();
            self.player.auto = None;
            self.exhibits.fanned = None;
            self.course.seed = hash_of(vcx.core.folder()) as u32;
            self.paint.theme_for = None;
            let depth = vcx.core.place().map_or(0, |p| filemar_view::explore::breadcrumbs::Breadcrumbs::chain(p).len());
            self.course.ground = if depth > crate::theme::UNDERGROUND { Ground::Cave } else { Ground::Surface };
        }
        self.course.part = self.course.part.min(PartIx::last(vcx.core.shown().view().len()));
        let arrival = self.course.arrival(vcx);
        if let Some(pos) = arrival {
            self.course.part = PartIx::of(pos);
        }
        let anchor = if new_folder { None } else { self.course.anchor(self.player.body.x()) };
        self.course.build(vcx, &mut self.exhibits, cleanup);
        self.course.built = Some(course::BuiltFor { part: self.course.part, ..key });
        let r = vcx.read();
        let stacks = self.exhibits.stacks_now(&r);
        match arrival.and_then(|pos| self.course.spot(&r, pos, stacks)) {
            Some(spot) => {
                self.player.body.place_on(&self.course.level, spot);
                self.camera.cam = None;
            }
            None if new_folder => {
                self.player.body = Body::at(WAY_UP.beside(2.5));
                self.camera.cam = None;
            }
            None => {
                // Back where the anchor says after the level was rebuilt (the camera moves along).
                let spot = anchor.and_then(|a| self.course.spot(&r, a.pos, stacks).map(|s| s.beside(a.dx)));
                self.player.keep_place(&self.course.level, spot, &mut self.camera.cam);
            }
        }
    }

    /// Builds the level again for the part and stack now set.
    fn rebuild(&mut self, vcx: &mut ViewMut<'_>) {
        self.course.built = None;
        self.sync(vcx);
    }

    /// Shows another part of the level with the character at its end `at`.
    fn show_part(&mut self, vcx: &mut ViewMut<'_>, part: PartIx, at: LevelEnd) {
        self.course.part = part;
        self.rebuild(vcx);
        let x = match at {
            LevelEnd::Start => 1.0,
            LevelEnd::End => self.course.level.width - 1.0,
        };
        self.player.body.place_on(&self.course.level, Spot::on_ground(x));
        self.camera.cam = None;
    }

    /// Puts the character at the item in list row `pos` (switching to its part) and makes it the cursor.
    fn warp_to_pos(&mut self, vcx: &mut ViewMut<'_>, pos: Row) {
        let Some(item) = pos.item(vcx.core.shown().view()) else { return };
        if PartIx::of(pos) != self.course.part {
            self.course.part = PartIx::of(pos);
            self.course.built = None;
        }
        self.sync(vcx);
        self.player.auto = None;
        let r = vcx.read();
        if let Some(spot) = self.course.spot(&r, pos, self.exhibits.stacks_now(&r)) {
            self.player.body.place_on(&self.course.level, spot);
            self.camera.cam = None;
        }
        vcx.core.select().set_cursor(Some(item));
    }
}

/// How many parts the folder's level has.
fn parts(vcx: &ViewRead<'_>) -> usize {
    PartIx::count(vcx.core.shown().view().len())
}

/// The zones of the list's shown order: its groups while it is grouped ("Group by"), else the groups of its sort.
fn zoning<C: std::ops::Deref<Target = filemar_view::core::ListCore>>(
    vcx: &filemar_view::view_cx::ViewCx<'_, C>,
) -> model::Zoning {
    model::Zoning::new(vcx.core.shown().sort().key, vcx.row_facts().groups().heads)
}

/// A number that stays the same for the same value.
fn hash_of(v: &(impl Hash + ?Sized)) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}
