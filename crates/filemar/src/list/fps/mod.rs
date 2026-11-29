//! The first-person view of the list (`ViewMode::Fps`, rooms in core `fps`): the tab's folder is a room the player
//! walks through in the style of the early 2.5D shooters. The player comes in on a landing, steps down into a hall
//! where the files stand on terraces left and right of an aisle, sorted into zones by kind with a sign each, and
//! further down into a gallery of doors to the subfolders (with their name and entry count, a larger folder has a
//! taller door), so every folder lies deeper than its parent; the exit to the parent is right behind the spawn
//! point. Files are sprites of their class, as tall as the logarithm of their size, glowing when changed today and
//! worn when untouched for years; a folder larger than one room is split into wings. The items are the list's own,
//! so the folder and the selection are the same as in every other view, and the window's commands work on them.
//!
//! [`paint`] draws a frame ([`render`] and [`world`] the world into a small image with [`art`] and [`pixels`],
//! [`labels`] the crisp names and the aimed item's panel on top, [`hud`] the status bar, the inventory and
//! messages), [`input`] and [`keys`] turn mouse and keys into [`act`]ions (use, tag, pick up, walk out) and
//! [`weapons`] (what the left button does), [`panels`] are the find, teleport and inventory lists, [`automap`] the
//! map, [`live`] the watcher's changes and the doors' entry counts.

mod act;
pub(in crate::list) mod art;
mod automap;
mod hud;
mod input;
mod keys;
mod labels;
mod list_view;
mod live;
mod paint;
mod panels;
mod pixels;
mod render;
mod weapons;
mod world;

use super::FileList;
use super::built::ViewStamp;
use super::core::{IndexStamp, ItemRef};
use super::geom::Rect;
use crate::list::view_cx::{ViewMut, ViewRead};
use art::DoorKind;
use filemar_core::settings::ViewMode;
use filemar_fs::listing::ItemIx;
use filemar_scenes::fps::Style;
use filemar_scenes::fps::Weapon;
use filemar_scenes::fps::{self, Plan};
use filemar_scenes::fps::{Glide, Player};
use filemar_scenes::fps::{Opening, Room};
use filemar_scenes::scape::FileClass;
use gpui::RenderImage;
use std::path::PathBuf;
use std::sync::Arc;

/// What the crosshair is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    /// A file standing in the room (its item).
    File(ItemIx),
    /// A door of the room.
    Door(u16),
}

/// What happens when a glide ends.
#[derive(Clone, Debug)]
enum Then {
    Enter(PathBuf),
    Wing(u16),
    Parent,
    /// In front of a file (its item).
    Teleport(ItemRef),
}

/// What lies over the world.
#[derive(Default)]
enum Overlay {
    #[default]
    None,
    Automap,
    Inventory,
    List(panels::Finder),
}

/// The room and what it was built for: the folder's plan, the wing shown, the room, the hash of each spot's file
/// name ([`super::core::Content::name_key`], so a refresh that renumbers the items finds the files again), the shown
/// items, content version and wing it was built for, the folder it shows (another one puts the player at its spawn
/// point) and the folder just walked out of (the player arrives in front of its door once it is in the room).
#[derive(Default)]
struct Level {
    plan: Plan,
    wing: u16,
    room: Room,
    spot_names: Vec<u64>,
    built: Option<(ViewStamp, u64, u16)>,
    folder: PathBuf,
    came_from: Option<PathBuf>,
}

/// The player and how it moves: a glide on its way and what follows it, the bits of the held walking and turning
/// actions, whether Shift runs, when the last frame moved the player (`None`: standing still), the mouse look.
#[derive(Default)]
struct Steering {
    player: Player,
    glide: Option<(Glide, Then)>,
    held: u32,
    run: bool,
    last: Option<f64>,
    look: input::Look,
}

/// The held weapon, the wheel's turn not yet used for a switch, the beam on its way (when it was fired), what the
/// crosshair is on, and when the weapon last fired.
#[derive(Default)]
struct Arms {
    weapon: Weapon,
    wheel: f32,
    beam: Option<(f64, Then)>,
    aim: Option<Target>,
    fired: Option<f64>,
}

/// What a frame is drawn with: the canvas, the world image of the last frame (dropped from the atlas when the next
/// one replaces it), the view's area, the sprites and doors drawn, the theme, and how far the room's light reaches
/// (cells).
#[derive(Default)]
struct FpsCanvas {
    canvas: render::Canvas,
    image: Option<Arc<RenderImage>>,
    area: Rect,
    sprites: Vec<render::SpriteDraw>,
    doors: Vec<render::DoorLook>,
    theme: usize,
    light: f32,
}

/// The carried files (references, not copies), and whether some come from a folder they cannot be moved out of (an
/// archive): those are only copied.
#[derive(Default)]
struct Pack {
    inventory: Vec<PathBuf>,
    from_read_only: bool,
}

/// What lies over the world: the overlay, the folders walked through (for the automap), the toast, the HUD's hit
/// areas, and whether the mouse was captured once (the controls hint is gone).
#[derive(Default)]
struct FpsHud {
    overlay: Overlay,
    visited: Vec<PathBuf>,
    toast: Option<(String, f64)>,
    hud: hud::Hits,
    captured_once: bool,
}

/// The watcher's changes in the room and the folder's counts.
#[derive(Default)]
struct Watch {
    live: live::Live,
    counts: live::Counts,
}

#[derive(Default)]
pub(super) struct Fps {
    /// The view Esc goes back to.
    back_to: Option<ViewMode>,
    level: Level,
    steer: Steering,
    arms: Arms,
    paint: FpsCanvas,
    pack: Pack,
    screen: FpsHud,
    watch: Watch,
}

impl Fps {
    /// The view was switched to the first-person view from `from`.
    pub(super) fn entered(&mut self, from: ViewMode) {
        self.back_to = Some(from);
        self.level.built = None;
        self.level.folder = PathBuf::new();
        self.screen.overlay = Overlay::None;
        self.steer.held = 0;
    }

    /// The view Esc returns to.
    fn back_to(&self) -> ViewMode {
        self.back_to.filter(|&m| m != ViewMode::Fps).unwrap_or(ViewMode::Details)
    }

    /// Keeps the room fitting the list (each paint): another folder spawns the player anew, a change of the same
    /// folder rebuilds the room around them.
    fn sync(&mut self, vcx: &mut ViewMut<'_>) {
        let key = (vcx.core.view_stamp(), vcx.core.content().version());
        if self.level.built.is_some_and(|b| (b.0, b.1) == key && b.2 == self.level.wing) {
            return;
        }
        let new_folder = self.level.folder != vcx.core.folder();
        // Spots go to the same files again: by their item indices while those still mean the same files, by their
        // names after a refresh that renumbered the items.
        let same_wing =
            self.level.built.is_some_and(|b| b.2 == self.level.wing && vcx.core.content().same_load(b.0.index))
                && !new_folder;
        let renumbered = self.level.built.map(|b| b.0.index).filter(|&s| same_wing && !vcx.core.content().accepts(s));
        self.level.plan = fps::plan(vcx.core.shown().view().len());
        if new_folder {
            self.level.folder = vcx.core.folder().to_path_buf();
            self.visit(vcx);
            self.level.wing = 0;
            self.watch.live = Default::default();
            self.steer.glide = None;
            self.arms.beam = None;
        } else if self.level.wing as usize >= self.level.plan.wings.len() {
            self.level.wing = 0;
        }
        let arrival = self.arrival(vcx);
        if let Some((wing, _)) = arrival {
            self.level.wing = wing;
        }
        let mut keep = same_wing.then(|| std::mem::take(&mut self.level.room));
        if let (Some(room), Some(stamp)) = (keep.as_mut(), renumbered) {
            self.renumber_spots(vcx, room, stamp);
        }
        self.build_room(vcx, keep.as_ref());
        self.level.built = Some((key.0, key.1, self.level.wing));
        let r = &self.level.room;
        match arrival {
            Some((_, door)) => {
                let d = r.doors()[door];
                let (x, y) = d.front(0.7);
                self.steer.player = Player::at(r, x, y, d.facing() + std::f32::consts::PI);
            }
            None if new_folder || !same_wing => {
                self.steer.player = Player::at(r, r.spawn().0, r.spawn().1, r.spawn().2)
            }
            None => {
                self.steer.player.keep_inside(r);
                self.steer.player.settle(r, 0.0);
            }
        }
    }

    /// The wing and door the player arrives at after walking out of a subfolder, once that folder is listed.
    fn arrival(&mut self, vcx: &mut ViewMut<'_>) -> Option<(u16, usize)> {
        self.level.came_from.as_ref()?;
        if vcx.is_loading() {
            return None;
        }
        let from = self.level.came_from.take()?;
        let name = from.file_name()?;
        let pos = vcx.core.shown().view().iter().position(|&i| vcx.core.listing().os_name(i) == name)?;
        let item = vcx.core.shown().view()[pos];
        let wing = self.level.plan.leaf_of(pos);
        let w = &self.level.plan.wings[wing as usize];
        let doors = self.door_openings(&vcx.read(), w);
        let door = doors.iter().position(|&o| o == Opening::Folder(item))? + 1;
        Some((wing, door))
    }

    /// The doors of a wing besides its way out: its own wings, or its folders.
    fn door_openings(&self, vcx: &ViewRead<'_>, w: &fps::Wing) -> Vec<Opening> {
        if !w.children.is_empty() {
            return w.children.iter().map(|&c| Opening::Wing(c)).collect();
        }
        let dirs = vcx.core.shown().view()[w.range.clone()].iter().filter(|&&i| vcx.core.listing().item(i).is_dir());
        dirs.map(|&i| Opening::Folder(i)).collect()
    }

    fn build_room(&mut self, vcx: &mut ViewMut<'_>, keep: Option<&Room>) {
        let w = self.level.plan.wings[self.level.wing as usize].clone();
        let out = if self.level.wing == 0 { Opening::Exit } else { Opening::Back };
        let doors = self.door_openings(&vcx.read(), &w);
        let files: Vec<(ItemIx, u8)> = if w.children.is_empty() {
            let range = vcx.core.shown().view()[w.range.clone()].iter().copied();
            let files = range.filter(|&i| !vcx.core.listing().item(i).is_dir());
            files.map(|i| (i, art::class_index(self.class(&vcx.read(), i)) as u8)).collect()
        } else {
            Vec::new()
        };
        let style = Style::new(self.seed(&vcx.read()), files.len());
        self.level.room = style.lay_out(out, &doors, &files, keep);
        self.level.spot_names.clear();
        self.level.spot_names.extend(self.level.room.spots().iter().map(|s| vcx.core.content().name_key(s.item)));
        self.paint.light = self.light(&vcx.read(), &w);
        let mut counts = [0usize; 8];
        for &(_, zone) in &files {
            counts[zone as usize] += 1;
        }
        let top = FileClass::ALL.into_iter().max_by_key(|&c| counts[art::class_index(c)]);
        let this_pc = vcx.core.place().kind().is_this_pc();
        self.paint.theme = if this_pc { art::TECH } else { art::theme_of(top.filter(|_| !files.is_empty())) };
    }

    /// Gives the spots of `room` (built for the items of `stamp`) the files' indices after a refresh renumbered
    /// them, found by name; the spot of a file that is gone is dropped.
    fn renumber_spots(&self, vcx: &mut ViewMut<'_>, room: &mut Room, stamp: IndexStamp) {
        let mut names = self.level.spot_names.iter();
        room.keep_spots(|s| {
            let found =
                names.next().and_then(|&name| vcx.core.content_mut().resolve_named(&mut stamp.named(s.item, name)));
            if let Some(item) = found {
                s.item = item;
            }
            found.is_some()
        });
    }

    /// A number that stays the same for the shown folder and wing, so its room keeps its style.
    fn seed(&self, vcx: &ViewRead<'_>) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        vcx.core.folder().hash(&mut h);
        self.level.wing.hash(&mut h);
        h.finish()
    }

    /// How far the light reaches in a wing: further when something in it changed lately, less when all of it is
    /// old, so busy folders are bright and forgotten ones dim.
    fn light(&self, vcx: &ViewRead<'_>, w: &fps::Wing) -> f32 {
        let newest =
            vcx.core.shown().view()[w.range.clone()].iter().map(|&i| vcx.core.listing().item(i).modified).max();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let ages = crate::theme::fps::LIGHT_AGE;
        let factor = match newest.map(|m| now - m) {
            Some(age) if age < ages[0].0 => ages[0].1,
            Some(age) if age < ages[1].0 => ages[1].1,
            Some(_) => ages[2].1,
            None => 1.0,
        };
        crate::theme::fps::LIGHT_RANGE * factor
    }

    fn visit(&mut self, vcx: &mut ViewMut<'_>) {
        let v = &mut self.screen.visited;
        if !v.iter().any(|p| p == vcx.core.folder()) {
            v.push(vcx.core.folder().to_path_buf());
            if v.len() > crate::theme::fps::VISITED_MAX {
                v.remove(0);
            }
        }
    }

    fn class(&self, vcx: &ViewRead<'_>, item: ItemIx) -> FileClass {
        FileClass::of(vcx.core.listing().ext(item))
    }

    /// The kind of door `d` of the room.
    fn door_kind(&self, vcx: &ViewRead<'_>, d: usize) -> DoorKind {
        match self.level.room.doors()[d].opening {
            Opening::Exit => DoorKind::Exit,
            Opening::Back => DoorKind::Back,
            Opening::Wing(_) => DoorKind::Wing,
            Opening::Folder(_) if vcx.core.place().kind().is_this_pc() => DoorKind::Elevator,
            Opening::Folder(i) => {
                let it = vcx.core.listing().item(i);
                if it.is_link() {
                    DoorKind::Portal
                } else if it.is_hidden() {
                    DoorKind::Secret
                } else {
                    DoorKind::Folder
                }
            }
        }
    }

    /// What the crosshair was on in the last paint, while the room was built for the items shown now; `None`
    /// between a change of the list and the next paint.
    fn aimed(&self, vcx: &ViewRead<'_>) -> Option<Target> {
        let current = self.level.built.is_some_and(|b| b.0 == vcx.core.view_stamp() && b.2 == self.level.wing);
        self.arms.aim.filter(|_| current)
    }

    /// The list item the crosshair is on (a file, or the folder behind a door), see [`Self::aimed`].
    fn aimed_item(&self, vcx: &ViewRead<'_>) -> Option<ItemIx> {
        self.aimed(vcx).and_then(|t| self.target_item(t))
    }

    /// The list item a target stands for (a file, or the folder behind a door).
    fn target_item(&self, t: Target) -> Option<ItemIx> {
        match t {
            Target::File(i) => Some(i),
            Target::Door(d) => match self.level.room.doors().get(d as usize)?.opening {
                Opening::Folder(i) => Some(i),
                _ => None,
            },
        }
    }

    /// "first – last": the names a wing holds, each cut to as few letters as tell it apart from the neighboring
    /// wings (like a dictionary's guide words).
    fn wing_range(&self, vcx: &ViewRead<'_>, wing: u16) -> String {
        let r = self.level.plan.wings[wing as usize].range.clone();
        if r.is_empty() {
            return String::new();
        }
        let name = |pos: usize| vcx.display_name(vcx.core.shown().view()[pos]);
        let before = (r.start > 0).then(|| name(r.start - 1));
        let after = (r.end < vcx.core.shown().view().len()).then(|| name(r.end));
        let first = fps::guide_word(name(r.start), before, crate::theme::fps::GUIDE_MAX);
        let last = fps::guide_word(name(r.end - 1), after, crate::theme::fps::GUIDE_MAX);
        filemar_i18n::tf!("fps.wing_range", first, last)
    }

    /// Shows a short message above the status bar; one frame after its time takes it away again.
    fn toast(&mut self, text: String, cx: &mut gpui::Context<FileList>) {
        self.screen.toast = Some((text, crate::anim::now()));
        let wait = std::time::Duration::from_secs_f64(crate::theme::fps::TOAST);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// Puts the player in front of the item at view position `pos` (switching to its wing).
    fn teleport_to(&mut self, vcx: &mut ViewMut<'_>, item: ItemIx) {
        let Some(pos) = vcx.core.shown().view().iter().position(|&i| i == item) else { return };
        self.sync(vcx);
        let wing = self.level.plan.leaf_of(pos);
        if wing != self.level.wing {
            self.level.wing = wing;
            self.build_room(vcx, None);
            self.level.built = Some((vcx.core.view_stamp(), vcx.core.content().version(), wing));
        }
        self.steer.glide = None;
        let r = &self.level.room;
        if let Some(s) = r.spot_of(item).map(|s| r.spots()[s]) {
            let (x, y, angle) = r.view_of(&s);
            self.steer.player = Player::at(r, x, y, angle);
        } else if let Some(d) = r.door_of(Opening::Folder(item)).map(|d| r.doors()[d]) {
            let (x, y) = d.front(1.3);
            self.steer.player = Player::at(r, x, y, d.facing());
        }
        vcx.core.sel_mut().set_cursor(Some(item));
    }

    /// Where the rename field shows: under the aimed item's panel.
    pub(in crate::list) fn rename_rect(&self, height: f32) -> Rect {
        let a = self.paint.area;
        let w = crate::theme::fps::PANEL_W.min(a.width() - 32.0);
        Rect::from_min_size(super::geom::v2(a.center().x - w / 2.0, a.top() + 110.0), super::geom::v2(w, height))
    }

    /// Where a context menu opened with the keyboard appears: at the crosshair.
    pub(in crate::list) fn menu_anchor(&self) -> gpui::Point<gpui::Pixels> {
        self.paint.area.center().to_point()
    }
}
