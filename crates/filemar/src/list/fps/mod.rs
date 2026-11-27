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
pub(in crate::list) use list_view::FpsView;

use super::FileList;
use super::geom::Rect;
use art::DoorKind;
use filemar_core::fps::layout::Style;
use filemar_core::fps::plan::{self, Plan};
use filemar_core::fps::room::{Opening, Room};
use filemar_core::fps::walk::{Glide, Player};
use filemar_core::fps::weapon::Weapon;
use filemar_core::scape::class::FileClass;
use filemar_core::settings::ViewMode;
use gpui::RenderImage;
use std::path::PathBuf;
use std::sync::Arc;

/// What the crosshair is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    /// A file standing in the room (its item).
    File(u32),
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
    Teleport(u32),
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

#[derive(Default)]
pub(super) struct Fps {
    /// The view Esc goes back to.
    back_to: Option<ViewMode>,
    plan: Plan,
    wing: u16,
    room: Room,
    /// What the room was built for: load generation, view version, content version, wing.
    built: Option<(u64, u64, u64, u16)>,
    /// The folder the room shows: another one puts the player at its spawn point.
    folder: PathBuf,
    /// The folder just walked out of: the player arrives in front of its door once it is in the room.
    came_from: Option<PathBuf>,
    player: Player,
    glide: Option<(Glide, Then)>,
    /// The held weapon, the wheel's turn not yet used for a switch, and the beam on its way (when it was fired).
    weapon: Weapon,
    wheel: f32,
    beam: Option<(f64, Then)>,
    /// Bits of the held walking and turning actions, and whether Shift runs.
    held: u32,
    run: bool,
    /// When the last frame moved the player (`None`: standing still).
    last: Option<f64>,
    look: input::Look,
    canvas: render::Canvas,
    /// The world image of the last frame (dropped from the atlas when the next one replaces it).
    image: Option<Arc<RenderImage>>,
    area: Rect,
    sprites: Vec<render::SpriteDraw>,
    doors: Vec<render::DoorLook>,
    theme: usize,
    /// How far the room's light reaches (cells).
    light: f32,
    aim: Option<Target>,
    overlay: Overlay,
    /// The carried files (references, not copies).
    inventory: Vec<PathBuf>,
    /// Some carried files come from a folder they cannot be moved out of (an archive): they are only copied.
    from_read_only: bool,
    /// Folders walked through, for the automap.
    visited: Vec<PathBuf>,
    toast: Option<(String, f64)>,
    fired: Option<f64>,
    live: live::Live,
    counts: live::Counts,
    hud: hud::Hits,
    /// The mouse was captured once: the controls hint is gone.
    captured_once: bool,
}

impl FileList {
    pub fn is_fps(&self) -> bool {
        self.core.mode() == ViewMode::Fps
    }

    /// The view was switched to the first-person view from `from`.
    pub(super) fn fps_entered(&mut self, from: ViewMode) {
        self.views.fps.back_to = Some(from);
        self.views.fps.built = None;
        self.views.fps.folder = PathBuf::new();
        self.views.fps.overlay = Overlay::None;
        self.views.fps.held = 0;
    }

    /// The view Esc returns to.
    fn fps_back_to(&self) -> ViewMode {
        self.views.fps.back_to.filter(|&m| m != ViewMode::Fps).unwrap_or(ViewMode::Details)
    }

    /// Keeps the room fitting the list (each paint): another folder spawns the player anew, a change of the same
    /// folder rebuilds the room around them.
    fn fps_sync(&mut self) {
        let key = (self.core.load_generation, self.core.view_version, self.core.content_version);
        if self.views.fps.built.is_some_and(|b| (b.0, b.1, b.2) == key && b.3 == self.views.fps.wing) {
            return;
        }
        let new_folder = self.views.fps.folder != self.core.folder;
        let same_wing = self.views.fps.built.is_some_and(|b| b.3 == self.views.fps.wing) && !new_folder;
        self.views.fps.plan = plan::plan(self.core.view.len());
        if new_folder {
            self.views.fps.folder = self.core.folder.clone();
            self.fps_visit();
            self.views.fps.wing = 0;
            self.views.fps.live = Default::default();
            self.views.fps.glide = None;
            self.views.fps.beam = None;
        } else if self.views.fps.wing as usize >= self.views.fps.plan.wings.len() {
            self.views.fps.wing = 0;
        }
        let arrival = self.fps_arrival();
        if let Some((wing, _)) = arrival {
            self.views.fps.wing = wing;
        }
        let keep = same_wing.then(|| std::mem::take(&mut self.views.fps.room));
        self.fps_build_room(keep.as_ref());
        self.views.fps.built = Some((key.0, key.1, key.2, self.views.fps.wing));
        let fps = &mut *self.views.fps;
        let r = &fps.room;
        match arrival {
            Some((_, door)) => {
                let d = r.doors[door];
                let (x, y) = d.front(0.7);
                fps.player = Player::at(r, x, y, d.facing() + std::f32::consts::PI);
            }
            None if new_folder || !same_wing => fps.player = Player::at(r, r.spawn.0, r.spawn.1, r.spawn.2),
            None => {
                fps.player.keep_inside(r);
                fps.player.settle(r, 0.0);
            }
        }
    }

    /// The wing and door the player arrives at after walking out of a subfolder, once that folder is listed.
    fn fps_arrival(&mut self) -> Option<(u16, usize)> {
        self.views.fps.came_from.as_ref()?;
        if self.is_loading() {
            return None;
        }
        let from = self.views.fps.came_from.take()?;
        let name = from.file_name()?;
        let pos = self.core.view.iter().position(|&i| self.core.listing.os_name(i as usize) == name)?;
        let item = self.core.view[pos];
        let wing = self.views.fps.plan.leaf_of(pos);
        let w = &self.views.fps.plan.wings[wing as usize];
        let doors = self.fps_door_openings(w);
        let door = doors.iter().position(|&o| o == Opening::Folder(item))? + 1;
        Some((wing, door))
    }

    /// The doors of a wing besides its way out: its own wings, or its folders.
    fn fps_door_openings(&self, w: &plan::Wing) -> Vec<Opening> {
        if !w.children.is_empty() {
            return w.children.iter().map(|&c| Opening::Wing(c)).collect();
        }
        let dirs = self.core.view[w.range.clone()].iter().filter(|&&i| self.core.listing.item(i as usize).is_dir());
        dirs.map(|&i| Opening::Folder(i)).collect()
    }

    fn fps_build_room(&mut self, keep: Option<&Room>) {
        let w = self.views.fps.plan.wings[self.views.fps.wing as usize].clone();
        let out = if self.views.fps.wing == 0 { Opening::Exit } else { Opening::Back };
        let doors = self.fps_door_openings(&w);
        let files: Vec<(u32, u8)> = if w.children.is_empty() {
            let range = self.core.view[w.range.clone()].iter().copied();
            let files = range.filter(|&i| !self.core.listing.item(i as usize).is_dir());
            files.map(|i| (i, art::class_index(self.fps_class(i)) as u8)).collect()
        } else {
            Vec::new()
        };
        let style = Style::new(self.fps_seed(), files.len());
        self.views.fps.room = Room::build(out, &doors, &files, style, keep);
        self.views.fps.light = self.fps_light(&w);
        let mut counts = [0usize; 8];
        for &(_, zone) in &files {
            counts[zone as usize] += 1;
        }
        let top = FileClass::ALL.into_iter().max_by_key(|&c| counts[art::class_index(c)]);
        let this_pc = filemar_core::virtual_folder::is_this_pc(&self.core.folder);
        self.views.fps.theme = if this_pc { art::TECH } else { art::theme_of(top.filter(|_| !files.is_empty())) };
    }

    /// A number that stays the same for the shown folder and wing, so its room keeps its style.
    fn fps_seed(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.core.folder.hash(&mut h);
        self.views.fps.wing.hash(&mut h);
        h.finish()
    }

    /// How far the light reaches in a wing: further when something in it changed lately, less when all of it is
    /// old, so busy folders are bright and forgotten ones dim.
    fn fps_light(&self, w: &plan::Wing) -> f32 {
        let newest = self.core.view[w.range.clone()].iter().map(|&i| self.core.listing.item(i as usize).modified).max();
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

    fn fps_visit(&mut self) {
        let v = &mut self.views.fps.visited;
        if !v.contains(&self.core.folder) {
            v.push(self.core.folder.clone());
            if v.len() > crate::theme::fps::VISITED_MAX {
                v.remove(0);
            }
        }
    }

    fn fps_class(&self, item: u32) -> FileClass {
        FileClass::of(self.core.listing.ext(item as usize))
    }

    /// The kind of door `d` of the room.
    fn fps_door_kind(&self, d: usize) -> DoorKind {
        match self.views.fps.room.doors[d].opening {
            Opening::Exit => DoorKind::Exit,
            Opening::Back => DoorKind::Back,
            Opening::Wing(_) => DoorKind::Wing,
            Opening::Folder(_) if filemar_core::virtual_folder::is_this_pc(&self.core.folder) => DoorKind::Elevator,
            Opening::Folder(i) => {
                let it = self.core.listing.item(i as usize);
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

    /// The list item a target stands for (a file, or the folder behind a door).
    fn fps_target_item(&self, t: Target) -> Option<u32> {
        match t {
            Target::File(i) => Some(i),
            Target::Door(d) => match self.views.fps.room.doors.get(d as usize)?.opening {
                Opening::Folder(i) => Some(i),
                _ => None,
            },
        }
    }

    /// "first – last": the names a wing holds, each cut to as few letters as tell it apart from the neighboring
    /// wings (like a dictionary's guide words).
    fn fps_wing_range(&self, wing: u16) -> String {
        let r = self.views.fps.plan.wings[wing as usize].range.clone();
        if r.is_empty() {
            return String::new();
        }
        let name = |pos: usize| self.display_name(self.core.view[pos] as usize);
        let before = (r.start > 0).then(|| name(r.start - 1));
        let after = (r.end < self.core.view.len()).then(|| name(r.end));
        let first = plan::guide_word(name(r.start), before, crate::theme::fps::GUIDE_MAX);
        let last = plan::guide_word(name(r.end - 1), after, crate::theme::fps::GUIDE_MAX);
        filemar_core::tf!("fps.wing_range", first, last)
    }

    /// Shows a short message above the status bar; one frame after its time takes it away again.
    fn fps_toast(&mut self, text: String, cx: &mut gpui::Context<Self>) {
        self.views.fps.toast = Some((text, crate::anim::now()));
        let wait = std::time::Duration::from_secs_f64(crate::theme::fps::TOAST);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// Puts the player in front of the item at view position `pos` (switching to its wing).
    fn fps_teleport_to(&mut self, item: u32) {
        let Some(pos) = self.core.view.iter().position(|&i| i == item) else { return };
        self.fps_sync();
        let wing = self.views.fps.plan.leaf_of(pos);
        if wing != self.views.fps.wing {
            self.views.fps.wing = wing;
            self.fps_build_room(None);
            self.views.fps.built =
                Some((self.core.load_generation, self.core.view_version, self.core.content_version, wing));
        }
        self.views.fps.glide = None;
        let r = &self.views.fps.room;
        if let Some(s) = r.spot_of(item).map(|s| r.spots[s]) {
            let (x, y, angle) = r.view_of(&s);
            self.views.fps.player = Player::at(r, x, y, angle);
        } else if let Some(d) = r.door_of(Opening::Folder(item)).map(|d| r.doors[d]) {
            let (x, y) = d.front(1.3);
            self.views.fps.player = Player::at(r, x, y, d.facing());
        }
        self.core.sel.cursor = Some(item);
    }

    /// Where the rename field shows: under the aimed item's panel.
    pub(in crate::list) fn fps_rename_rect(&self, height: f32) -> Rect {
        let a = self.views.fps.area;
        let w = crate::theme::fps::PANEL_W.min(a.width() - 32.0);
        Rect::from_min_size(super::geom::v2(a.center().x - w / 2.0, a.top() + 110.0), super::geom::v2(w, height))
    }

    /// Where a context menu opened with the keyboard appears: at the crosshair.
    pub(in crate::list) fn fps_context_anchor(&self) -> gpui::Point<gpui::Pixels> {
        self.views.fps.area.center().to_point()
    }
}
