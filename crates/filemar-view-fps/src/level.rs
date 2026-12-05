//! The level: the room built for the shown folder and wing, kept fitting the list. It answers what the room holds
//! (the doors' kinds and where they lead, the aimed item, the wings' guide words) and tells the player where to stand
//! after it changed ([`Placement`]).

use super::art::{self, DoorKind};
use super::{Target, Then};
use crate::model::{self, Opening, Plan, Room, Style};
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
use filemar_fs::time::Timestamp;
use filemar_fs::tree::FileClass;
use filemar_view::built::ViewStamp;
use filemar_view::core::IndexStamp;
use filemar_view::view_cx::{ViewMut, ViewRead};

/// The room and what it was built for: the folder's plan, the wing shown, the room, the hash of each spot's file
/// name ([`filemar_view::core::Content::name_key`], so a refresh that renumbers the items finds the files again), the
/// shown items, content version and wing it was built for, the folder it shows (another one puts the player at its
/// spawn point), the folder just walked out of (the player arrives in front of its door once it is in the room), the
/// room's theme and how far its light reaches (cells).
#[derive(Default)]
pub(crate) struct Level {
    pub(crate) plan: Plan,
    pub(crate) wing: u16,
    pub(crate) room: Room,
    spot_names: Vec<u64>,
    pub(crate) built: Option<(ViewStamp, u64, u16)>,
    pub(crate) folder: Option<Place>,
    pub(crate) came_from: Option<Place>,
    pub(crate) theme: usize,
    pub(crate) light: f32,
}

/// Where the player stands after the room changed.
#[derive(Clone, Copy)]
pub(crate) enum Placement {
    /// Where they were, kept inside the room.
    Keep,
    /// At the room's spawn point.
    Spawn,
    /// In front of door `.0`, looking into the room.
    Arrive(usize),
}

/// What [`Level::sync`] changed: whether the folder is another one, and where the player stands.
pub(crate) struct Synced {
    pub(crate) folder: FolderVisit,
    pub(crate) place: Placement,
}

/// Whether a rebuilt room shows the folder it showed before.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FolderVisit {
    Same,
    New,
}

/// The class of file `item`.
pub(crate) fn class(vcx: &ViewRead<'_>, item: ItemIx) -> FileClass {
    FileClass::of(vcx.core.listing().ext(item))
}

impl Level {
    /// Keeps the room fitting the list: another folder spawns the player anew, a change of the same folder rebuilds
    /// the room around them. `None`: the room was already built for the list.
    pub(crate) fn sync(&mut self, vcx: &mut ViewMut<'_>) -> Option<Synced> {
        let key = (vcx.core.view_stamp(), vcx.core.content().version());
        if self.built.is_some_and(|b| (b.0, b.1) == key && b.2 == self.wing) {
            return None;
        }
        let folder = if self.folder.as_ref() != vcx.core.place() { FolderVisit::New } else { FolderVisit::Same };
        // Spots go to the same files again: by their item indices while those still mean the same files, by their
        // names after a refresh that renumbered the items.
        let same_wing = self.built.is_some_and(|b| b.2 == self.wing && vcx.core.content().same_load(b.0.index))
            && folder == FolderVisit::Same;
        let renumbered = self.built.map(|b| b.0.index).filter(|&s| same_wing && !vcx.core.content().accepts(s));
        self.plan = model::plan(vcx.core.shown().view().len());
        if folder == FolderVisit::New {
            self.folder = vcx.core.place().cloned();
            self.wing = 0;
        } else if self.wing as usize >= self.plan.wings.len() {
            self.wing = 0;
        }
        let arrival = self.arrival(vcx);
        if let Some((wing, _)) = arrival {
            self.wing = wing;
        }
        let mut keep = same_wing.then(|| std::mem::take(&mut self.room));
        if let (Some(room), Some(stamp)) = (keep.as_mut(), renumbered) {
            self.renumber_spots(vcx, room, stamp);
        }
        self.build_room(vcx, keep.as_ref());
        self.built = Some((key.0, key.1, self.wing));
        let place = match arrival {
            Some((_, door)) => Placement::Arrive(door),
            None if folder == FolderVisit::New || !same_wing => Placement::Spawn,
            None => Placement::Keep,
        };
        Some(Synced { folder, place })
    }

    /// Shows wing `w`, entered from the wing shown now: the player arrives at the door back to it.
    pub(crate) fn enter_wing(&mut self, vcx: &mut ViewMut<'_>, w: u16) -> Placement {
        let from = self.wing;
        self.show_wing(vcx, w);
        match self.room.door_of(Opening::Wing(from)) {
            Some(d) => Placement::Arrive(d),
            None => Placement::Spawn,
        }
    }

    /// Shows the wing that holds view position `pos`.
    pub(crate) fn show_wing_of(&mut self, vcx: &mut ViewMut<'_>, pos: usize) {
        let wing = self.plan.leaf_of(pos);
        if wing != self.wing {
            self.show_wing(vcx, wing);
        }
    }

    fn show_wing(&mut self, vcx: &mut ViewMut<'_>, w: u16) {
        self.wing = w;
        self.build_room(vcx, None);
        self.built = Some((vcx.core.view_stamp(), vcx.core.content().version(), w));
    }

    /// The wing and door the player arrives at after walking out of a subfolder, once that folder is listed.
    fn arrival(&mut self, vcx: &mut ViewMut<'_>) -> Option<(u16, usize)> {
        self.came_from.as_ref()?;
        if vcx.is_loading() {
            return None;
        }
        let from = self.came_from.take()?;
        let name = from.name()?;
        let pos = vcx.core.shown().view().iter().position(|&i| vcx.core.listing().os_name(i) == name)?;
        let item = vcx.core.shown().view()[pos];
        let wing = self.plan.leaf_of(pos);
        let w = &self.plan.wings[wing as usize];
        let doors = door_openings(&vcx.read(), w);
        let door = doors.iter().position(|&o| o == Opening::Folder(item))? + 1;
        Some((wing, door))
    }

    fn build_room(&mut self, vcx: &mut ViewMut<'_>, keep: Option<&Room>) {
        let w = self.plan.wings[self.wing as usize].clone();
        let out = if self.wing == 0 { Opening::Exit } else { Opening::Back };
        let doors = door_openings(&vcx.read(), &w);
        let files: Vec<(ItemIx, u8)> = if w.children.is_empty() {
            let range = vcx.core.shown().view()[w.range.clone()].iter().copied();
            let files = range.filter(|&i| !vcx.core.listing().item(i).is_dir());
            files.map(|i| (i, art::class_index(class(&vcx.read(), i)) as u8)).collect()
        } else {
            Vec::new()
        };
        let style = Style::new(self.seed(&vcx.read()), files.len());
        self.room = style.lay_out(out, &doors, &files, keep);
        self.spot_names.clear();
        self.spot_names.extend(self.room.spots().iter().map(|s| vcx.core.content().name_key(s.item)));
        self.light = light(&vcx.read(), &w);
        let mut counts = [0usize; 8];
        for &(_, zone) in &files {
            counts[zone as usize] += 1;
        }
        let top = FileClass::ALL.into_iter().max_by_key(|&c| counts[art::class_index(c)]);
        let this_pc = matches!(vcx.core.place(), Some(Place::ThisPc));
        self.theme = if this_pc { art::TECH } else { art::theme_of(top.filter(|_| !files.is_empty())) };
    }

    /// Gives the spots of `room` (built for the items of `stamp`) the files' indices after a refresh renumbered
    /// them, found by name; the spot of a file that is gone is dropped.
    fn renumber_spots(&self, vcx: &mut ViewMut<'_>, room: &mut Room, stamp: IndexStamp) {
        let mut names = self.spot_names.iter();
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
        self.wing.hash(&mut h);
        h.finish()
    }

    /// The kind of door `d` of the room.
    pub(crate) fn door_kind(&self, vcx: &ViewRead<'_>, d: usize) -> DoorKind {
        match self.room.doors()[d].opening {
            Opening::Exit => DoorKind::Exit,
            Opening::Back => DoorKind::Back,
            Opening::Wing(_) => DoorKind::Wing,
            Opening::Folder(_) if matches!(vcx.core.place(), Some(Place::ThisPc)) => DoorKind::Elevator,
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

    /// What the crosshair was on in the last paint (`aim`), while the room was built for the items shown now;
    /// `None` between a change of the list and the next paint.
    pub(crate) fn aimed(&self, vcx: &ViewRead<'_>, aim: Option<Target>) -> Option<Target> {
        let current = self.built.is_some_and(|b| b.0 == vcx.core.view_stamp() && b.2 == self.wing);
        aim.filter(|_| current)
    }

    /// The list item the crosshair is on (a file, or the folder behind a door), see [`Self::aimed`].
    pub(crate) fn aimed_item(&self, vcx: &ViewRead<'_>, aim: Option<Target>) -> Option<ItemIx> {
        self.aimed(vcx, aim).and_then(|t| self.target_item(t))
    }

    /// The list item a target stands for (a file, or the folder behind a door).
    pub(crate) fn target_item(&self, t: Target) -> Option<ItemIx> {
        match t {
            Target::File(i) => Some(i),
            Target::Door(d) => match self.room.doors().get(d as usize)?.opening {
                Opening::Folder(i) => Some(i),
                _ => None,
            },
        }
    }

    /// What going through door `d` of the room leads to (`None`: a way back with nothing behind it).
    pub(crate) fn door_then(&self, vcx: &ViewRead<'_>, d: usize) -> Option<Then> {
        Some(match self.room.doors().get(d)?.opening {
            Opening::Exit => Then::Parent,
            Opening::Back => Then::Wing(self.plan.wings[self.wing as usize].parent?),
            Opening::Wing(w) => Then::Wing(w),
            Opening::Folder(i) => Then::Enter(vcx.item_place(i)?),
        })
    }

    /// "first – last": the names a wing holds, each cut to as few letters as tell it apart from the neighboring
    /// wings (like a dictionary's guide words).
    pub(crate) fn wing_range(&self, vcx: &ViewRead<'_>, wing: u16) -> String {
        let r = self.plan.wings[wing as usize].range.clone();
        if r.is_empty() {
            return String::new();
        }
        let name = |pos: usize| vcx.display_name(vcx.core.shown().view()[pos]);
        let before = (r.start > 0).then(|| name(r.start - 1));
        let after = (r.end < vcx.core.shown().view().len()).then(|| name(r.end));
        let first = model::guide_word(name(r.start), before, crate::theme::GUIDE_MAX);
        let last = model::guide_word(name(r.end - 1), after, crate::theme::GUIDE_MAX);
        filemar_i18n::tf!("fps.wing_range", first, last)
    }
}

/// The doors of a wing besides its way out: its own wings, or its folders.
fn door_openings(vcx: &ViewRead<'_>, w: &model::Wing) -> Vec<Opening> {
    if !w.children.is_empty() {
        return w.children.iter().map(|&c| Opening::Wing(c)).collect();
    }
    let dirs = vcx.core.shown().view()[w.range.clone()].iter().filter(|&&i| vcx.core.listing().item(i).is_dir());
    dirs.map(|&i| Opening::Folder(i)).collect()
}

/// How far the light reaches in a wing: further when something in it changed lately, less when all of it is old, so
/// busy folders are bright and forgotten ones dim.
fn light(vcx: &ViewRead<'_>, w: &model::Wing) -> f32 {
    let newest =
        vcx.core.shown().view()[w.range.clone()].iter().filter_map(|&i| vcx.core.listing().item(i).modified).max();
    let now = Timestamp::now();
    let ages = crate::theme::LIGHT_AGE;
    let factor = match newest.map(|m| m.age(now)) {
        Some(age) if age < ages[0].0 => ages[0].1,
        Some(age) if age < ages[1].0 => ages[1].1,
        Some(_) => ages[2].1,
        None => 1.0,
    };
    crate::theme::LIGHT_RANGE * factor
}
