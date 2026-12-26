//! The first-person view of the list (`MODE`, rooms in the UI-free [`model`]): the tab's folder is a room the player
//! walks through in the style of the early 2.5D shooters. The player comes in on a landing, steps down into a hall
//! where the files stand on terraces left and right of an aisle, sorted into zones by kind with a sign each, and
//! further down into a gallery of doors to the subfolders (with their name and entry count, a larger folder has a
//! taller door), so every folder lies deeper than its parent; the exit to the parent is right behind the spawn point.
//! Files are sprites of their class, as tall as the logarithm of their size, glowing when changed today and worn when
//! untouched for years; a folder larger than one room is split into wings. The items are the list's own, so the folder
//! and the selection are the same as in every other view, and the window's commands work on them.
//!
//! `Fps` only composes its parts and routes the calls between them: the [`level`] (the room built for the folder), the
//! player's [`steer`]ing, the held weapons ([`weapons`]), the frame's canvas ([`paint`]), the carried files ([`pack`]),
//! what lies over the world ([`hud`]) and the watcher's changes and counts ([`live`]).
//!
//! [`paint`] draws a frame ([`render`] and [`world`] the world into a small image with [`art`] and [`pixels`],
//! [`labels`] the crisp names and the aimed item's panel on top, [`hud`] the status bar, the inventory and messages),
//! [`input`] and [`keys`] turn mouse and keys into [`act`]ions (use, tag, pick up, walk out) and [`weapons`] (what the
//! left button does), [`panels`] are the find, teleport and inventory lists, [`automap`] the map, [`live`] the
//! watcher's changes and the doors' entry counts.

mod act;
pub(crate) mod art;
mod automap;
mod hud;
mod input;
mod keys;
mod labels;
mod level;
mod list_view;
mod live;
mod model;
mod pack;
mod paint;
mod panels;
mod pixels;
mod prefs;
mod render;
mod settings;
mod steer;
mod theme;
mod weapons;
mod world;

use filemar_core::settings::ModeId;
use filemar_core::settings::ViewId;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
use filemar_ui_base::pen::Pen;
use filemar_view::core::ItemRef;
use filemar_view::registry::{FolderChange, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::view_cx::ViewMut;

/// The view's id, the address of its worker messages.
pub(crate) const ID: ViewId = ViewId::new("fps");
/// Its preferences: its section of the settings (its settings rows change it too).
const PREFS: filemar_core::view_sections::Section<model::FpsSettings> = filemar_core::view_sections::Section::new(ID);

/// The view's mode.
pub(crate) const MODE: ModeId = ModeId::new("Fps");

/// A crosshair.
fn icon(p: &mut Pen<'_>) {
    p.circle(0.0, 0.0, 4.8);
    p.fill_circle(0.0, 0.0, 1.0);
    for (dx, dy) in [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)] {
        p.line((dx * 2.8, dy * 2.8), (dx * 7.5, dy * 7.5));
    }
}

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[ModeSpec {
        mode: MODE,
        label: filemar_i18n::tr_mark!("cmd.fps"),
        icon: ModeIcon(icon),
        submenu: Some(filemar_view::view_submenu::ViewSubmenu::ExploreViews),
        part: filemar_view::view_submenu::SubmenuPart::Second,
    }],
    commands: list_view::COMMANDS,
    make: make_of::<Fps>,
    empty: empty_of::<Fps>,
    folder_look: false,
    stays_on_browse: false,
    folder_change: FolderChange::TurnsPage,
    marks_type_ahead: false,
    filter_marks: &[],
    deep: filemar_view::registry::DeepUse::Drops,
    groups: filemar_view::registry::GroupUse::Passes,
    settings: Some(settings::SETTINGS),
    forget_widths: None,
};

/// What the crosshair is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// A file standing in the room (its item).
    File(ItemIx),
    /// A door of the room.
    Door(model::DoorIx),
}

/// What happens when a glide ends.
#[derive(Clone, Debug)]
pub(crate) enum Then {
    Enter(Place),
    Wing(model::WingId),
    Parent,
    /// In front of a file (its item).
    Teleport(ItemRef),
}

/// What lies over the world.
#[derive(Default)]
pub(crate) enum Overlay {
    #[default]
    None,
    Automap,
    Inventory,
    List(filemar_view::view_parts::Finder),
}

impl Overlay {
    /// Whether opening `next` over this one closes it instead: the automap and the inventory toggle; a list always
    /// opens anew (with its own source).
    fn closed_by(&self, next: &Overlay) -> bool {
        match (self, next) {
            (Overlay::Automap, Overlay::Automap) | (Overlay::Inventory, Overlay::Inventory) => true,
            (Overlay::None | Overlay::Automap | Overlay::Inventory | Overlay::List(_), _) => false,
        }
    }
}

#[derive(Default)]
pub(crate) struct Fps {
    /// The view Esc goes back to.
    back_to: Option<ModeId>,
    level: level::Level,
    steer: steer::Steering,
    arms: weapons::Arms,
    paint: paint::FpsCanvas,
    pack: pack::Pack,
    screen: hud::FpsHud,
    watch: live::Watch,
    /// The settings as the view reads them, from the last `settings_changed`.
    prefs: prefs::Prefs,
}

impl Fps {
    /// Keeps the room fitting the list (each paint): another folder spawns the player anew, a change of the same
    /// folder rebuilds the room around them.
    fn sync(&mut self, vcx: &mut ViewMut<'_>) {
        let Some(synced) = self.level.sync(vcx) else { return };
        if synced.folder == level::FolderVisit::New {
            if let Some(place) = vcx.core.place() {
                self.screen.visited.visit(place);
            }
            self.watch.live = Default::default();
            self.steer.walk = None;
            self.arms.beam = None;
        }
        self.steer.place(&self.level.room, synced.place);
    }

    /// Puts the player in front of `item` (switching to its wing).
    fn teleport_to(&mut self, vcx: &mut ViewMut<'_>, item: ItemIx) {
        let Some(pos) = vcx.core.shown().view().iter().position(|&i| i == item) else { return };
        self.sync(vcx);
        self.level.show_wing_of(vcx, pos);
        self.steer.walk = None;
        self.steer.face(&self.level.room, item);
        vcx.core.select().set_cursor(Some(item));
    }
}
