//! The platformer view of the list (`MODE`, levels in the UI-free [`model`]): the tab's folder is a side-scrolling
//! level a small character runs and jumps through, drawn as pixel art in the style of the 8- and 16-bit consoles with
//! every text crisp on top. The items stand in the list's own sort order, so folder, sort and selection are the same
//! as in every other view and the window's commands work on them: files as the objects of their kind (a painting
//! showing an image's thumbnail, a television, a speaker, a chest, a scroll, a terminal, a crate) on the ground and
//! on platforms in several storeys above it, related files as stacks, sparkling when changed today, weathered when
//! untouched for years; folders as round openings in tunnels under the ground (the kind of file they hold most of
//! inside, bubbles when something in them changed this week, a sparkling rim for links, a grate where access is
//! denied); the files of a group (of "Group by", or of the sort) on platforms in a tint of their own with a sign over
//! the first; hidden items in secret alcoves; a checkered flag on the file opened last. The deeper the folder, the
//! deeper its world (meadow, mushroom forest, cave), and outdoors the sky follows the clock. Whatever the character
//! stands at is highlighted, and one key uses it. Floors are passed from below by jumping and dropped through; each
//! section of the level has a lift through all its storeys and a spring that throws the character up to the top one;
//! when the order changes, the symbols fly to their new places. The left end leads up to the parent folder, the right
//! end on to the next part of a large folder, to the next folder beside this one or back to the start. Nothing hurts:
//! no pits, no enemies, no timer.
//!
//! [`Plat`] only composes its parts and routes between them: the level and where the character is ([`course`]), the
//! character and its controls ([`player`], [`auto`] the way it finds by itself to a click), the camera and the door
//! transition ([`camera`]), the carried files ([`backpack`], [`trash`] throws files away), the stacks and pictures of
//! the shown items ([`stacks`], [`thumbs`]), the folder's changes and findings ([`live`]), its zones and their names
//! ([`zones`]), the filter's matches ([`finds`]) and the dog that leads to them ([`search_dog`]), the bars and panels
//! over the level ([`hud`], [`panels`] the warp, fast travel and backpack lists, [`map`] the world map and the
//! overview) and the frame's canvas ([`paint`], [`kind`] picks its theme). [`input`] and [`keys`] turn mouse and keys
//! into [`act`]ions; a frame is drawn by [`render`] (the level into a small image with [`backdrop`], [`ground`],
//! [`platforms`] of a [`material`] (in their [`zone_tint`]), [`openings`], [`lifts`], [`sprites`] and [`art`]) and
//! the [`Stage`] (the text on top: [`signs`], [`labels`], [`marks`], [`nameplate`]); [`flights`] moves the symbols
//! when the level is laid out anew, [`puffs`] are the clouds of who vanishes and appears elsewhere and the dust of a
//! landing, [`landings`] how it is felt; [`depth`] says which world the folder lies in, [`last_opened`] which file
//! carries the checkered flag.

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
            drop_folder: $p.drop_folder,
            finds: &$p.finds,
            flights: &$p.flights,
            dog: &$p.dog,
            last_opened: &$p.last_opened,
            landings: &$p.landings,
        }
    };
}

mod act;
mod art;
mod auto;
mod backdrop;
mod backpack;
mod camera;
mod course;
mod depth;
mod finds;
mod flights;
mod ground;
mod help;
mod hud;
mod input;
mod keys;
mod kind;
mod labels;
mod landings;
mod last_opened;
mod lifts;
mod list_view;
mod live;
mod map;
mod marks;
mod material;
mod model;
mod nameplate;
mod openings;
mod paint;
mod panels;
mod pixels;
mod platforms;
mod player;
mod prefs;
mod puffs;
mod render;
mod search_dog;
mod settings;
mod signs;
mod sprites;
mod stacks;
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

use crate::flights::Settling;
use crate::model::{Body, LevelEnd, PartIx, WAY_UP};
use filemar_core::settings::ModeId;
use filemar_core::settings::ViewId;
use filemar_fs::listing::Row;
use filemar_fs::path::Place;
use filemar_ui_base::pen::Pen;
use filemar_view::registry::{FolderChange, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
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
    folder_change: FolderChange::TurnsPage,
    marks_type_ahead: false,
    filter_marks: &[MODE],
    deep: filemar_view::registry::DeepUse::Drops,
    groups: filemar_view::registry::GroupUse::Shows,
    settings: Some(settings::SETTINGS),
    forget_widths: None,
};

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
    /// The folder (list item) a drag would drop into.
    pub(crate) drop_folder: Option<filemar_fs::listing::ItemIx>,
    /// The filter's matches in the level.
    pub(crate) finds: &'a finds::Finds,
    /// The symbols on their way to new places.
    pub(crate) flights: &'a flights::Flights,
    /// The search dog.
    pub(crate) dog: &'a search_dog::SearchDog,
    /// The file opened last in the folder.
    pub(crate) last_opened: &'a last_opened::LastOpened,
    /// How the character's last landing is felt.
    pub(crate) landings: &'a landings::Landings,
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
    /// The folder (list item) a drag would drop into: it is outlined.
    drop_folder: Option<filemar_fs::listing::ItemIx>,
    /// The filter's matches: selected, lit by a beam, the rest faded.
    finds: finds::Finds,
    /// The symbols on their way to new places after the level was laid out anew.
    flights: flights::Flights,
    /// Runs ahead to the filter's matches.
    dog: search_dog::SearchDog,
    /// The clouds where the character or the dog vanished and appeared.
    puffs: puffs::Puffs,
    /// Where the lifts' cabins are.
    cabins: lifts::Cabins,
    /// The file opened last in the folder: it carries a checkered flag.
    last_opened: last_opened::LastOpened,
    /// How the character's last landing is felt.
    landings: landings::Landings,
    /// The item under the pointer in the last paint and the tooltip's place (window coordinates).
    hover: filemar_view::view_parts::Hover<filemar_fs::listing::ItemIx>,
    /// The level was laid out from a folder read to its end (else nothing flies when more of it comes in).
    level_whole: bool,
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
            arrangement: self.course.arrangement,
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
            self.dog.call_back();
            self.exhibits.fanned = None;
            self.course.stand = None;
            self.course.seed = hash_of(vcx.core.folder()) as u32;
            self.paint.theme_for = None;
        }
        self.course.part = self.course.part.min(PartIx::last(vcx.core.shown().view().len()));
        let arrival = self.course.arrival(vcx);
        // The item stood at takes the character along, into another part as well.
        let stood = self.course.stand.and_then(|mut stand| Some((vcx.core.resolve_named(&mut stand.item)?, stand)));
        let stood = stood.and_then(|(item, stand)| {
            let row = filemar_fs::listing::row_of(vcx.core.shown().view(), item)?;
            Some((row, stand))
        });
        if let Some(pos) = arrival.or(stood.map(|(row, _)| row)) {
            self.course.part = PartIx::of(pos);
        }
        let same_part = self.course.built.is_some_and(|b| b.part == self.course.part);
        let was_shown = std::mem::replace(&mut self.level_whole, !vcx.is_loading()) && !new_folder && same_part;
        self.course.build(vcx, &mut self.exhibits, cleanup);
        self.course.built = Some(course::BuiltFor { part: self.course.part, ..key });
        let r = vcx.read();
        let still = !was_shown || self.prefs.motion.transitions_off();
        self.flights.settle(&r, &self.course.level, if still { Settling::AtOnce } else { Settling::Moving });
        if let Some(goal) = &mut self.player.auto {
            goal.plan_anew();
        }
        if same_part {
            self.dog.settle(&self.course.level);
        } else {
            self.dog.call_back();
        }
        let stacks = self.exhibits.stacks_now(&r);
        match arrival.and_then(|pos| self.course.spot(&r, pos, stacks)) {
            Some(spot) => {
                self.player.body.place_on(&self.course.level, spot);
                self.camera.cam = None;
            }
            None if new_folder => {
                self.player.body = Body::at(WAY_UP);
                self.camera.cam = None;
            }
            None => {
                let to = stood.and_then(|(row, stand)| Some((stand, self.course.spot(&r, row, stacks)?)));
                self.course.stand = to.map(|(stand, spot)| {
                    self.player.body.carry(stand.spot, spot);
                    course::Stand { spot, ..stand }
                });
                self.player.body.settle(&self.course.level);
                // Fallen or carried along: the next frame looks where the character is now.
                self.player.last = None;
            }
        }
    }

    /// Builds the level again for the part and stack now set.
    fn rebuild(&mut self, vcx: &mut ViewMut<'_>) {
        self.course.built = None;
        self.sync(vcx);
    }

    /// Shows another part of the level with the character at the way at its end `at`, in a tunnel when it was in one.
    fn show_part(&mut self, vcx: &mut ViewMut<'_>, part: PartIx, at: LevelEnd) {
        self.course.part = part;
        self.course.stand = None;
        let y = self.player.body.y();
        self.rebuild(vcx);
        self.player.body.place_on(&self.course.level, self.course.level.way(at, y));
        self.camera.cam = None;
    }

    /// Puts the character at the item in list row `pos` (switching to its part) and makes it the cursor.
    fn warp_to_pos(&mut self, vcx: &mut ViewMut<'_>, pos: Row) {
        let Some(item) = pos.item(vcx.core.shown().view()) else { return };
        if PartIx::of(pos) != self.course.part {
            self.course.part = PartIx::of(pos);
            self.course.stand = None;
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
