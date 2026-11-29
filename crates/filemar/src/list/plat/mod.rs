//! The platformer view of the list (`ViewMode::Platformer`, levels in core `plat`): the tab's folder is a
//! side-scrolling level a small character runs and jumps through, drawn as pixel art in the style of the 8- and
//! 16-bit consoles with every text crisp on top. The items stand in the list's own sort order, so folder, sort and
//! selection are the same as in every other view and the window's commands work on them: files as the objects of
//! their kind (a painting showing an image's thumbnail, a television, a speaker, a chest, a scroll, a terminal, a
//! crate) on pedestals as high as their size class, related files as stacks, sparkling when changed today,
//! weathered when untouched for years; folders as narrow houses in a row behind the files (taller for more
//! entries, lit windows when something in them changed this week, a portal door for links, bars over the door
//! where access is denied); signposts where a sort group of the files starts; hidden items in secret alcoves. One
//! target is highlighted at a time: the file the character stands at, else the house in front; E (Interact) always
//! means the file, ↑ (Enter) always the house. The left end leads up to the parent folder, the right end on to the
//! next part of a large folder or to the next folder beside this one. Nothing hurts: no pits, no enemies, no timer.
//!
//! [`paint`] draws a frame ([`render`] the level into a small image with [`backdrop`], [`ground`], [`houses`],
//! [`sprites`], [`bells`] and [`art`], [`thumbs`] the paintings' pictures, [`labels`] and [`bubble`] the text on top, [`hud`] the bars),
//! [`stacks`] builds the level, [`kind`] picks its theme, [`input`] and [`keys`] turn mouse and keys into [`act`]ions and click-to-move
//! ([`auto`]), [`backpack`] carries files and drops them into a house, [`trash`] throws files away, [`panels`] are the warp, fast travel and
//! backpack lists, [`map`] the world map and the overview, [`live`] the watcher's changes and what a worker finds
//! out about the subfolders.

mod act;
mod art;
mod auto;
mod backdrop;
mod backpack;
mod bells;
mod bubble;
mod ground;
mod houses;
mod hud;
mod input;
mod keys;
mod kind;
mod labels;
mod list_view;
mod live;
mod map;
mod paint;
mod panels;
mod pixels;
mod render;
mod sprites;
mod stacks;
mod thumbs;
mod trash;

pub(in crate::list) use live::Found as PlatFound;
pub(in crate::list) use trash::Checked as PlatTrashChecked;

use super::FileList;
use super::built::{Built, ViewStamp};
use super::core::{IndexStamp, ItemRef};
use super::geom::Rect;
use crate::list::view_cx::{ViewMut, ViewRead};
use filemar_core::settings::ViewMode;
use filemar_fs::listing::ItemIx;
use filemar_scenes::plat::Body;
use filemar_scenes::plat::{GROUND, Level, PART_ITEMS, WAY_UP_X};
use filemar_scenes::plat::{Sign, Signer};
use gpui::RenderImage;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What happens when a door's transition has closed.
#[derive(Clone, Debug)]
enum Then {
    Enter(PathBuf),
    Parent,
}

/// What lies over the level.
#[derive(Default)]
enum Overlay {
    #[default]
    None,
    Map,
    Overview,
    Backpack,
    List(panels::Finder),
}

/// What the level was built for: load generation, view version, content version, part, cleanup mode.
type BuiltFor = (ViewStamp, u64, usize, bool);

/// The level and what it was built for: the level, the part shown, what it was built for, the folder it shows
/// (another one starts the character at the left end), the folder just left upwards (the character arrives at its
/// door once it is in the level), the item the character starts at when the view is switched on (the list's cursor),
/// the seed and whether it is a cave, and the object the character stands at and the house it stands in front of.
#[derive(Default)]
struct Course {
    level: Level,
    part: usize,
    built: Option<BuiltFor>,
    folder: PathBuf,
    came_from: Option<PathBuf>,
    start_at: Option<ItemRef>,
    seed: u32,
    cave: bool,
    at: Option<usize>,
    house: Option<usize>,
}

/// The character and how it is steered: its body, the bits of the held actions and of the ones pressed since the
/// last step (jump, drop), whether it runs, when the last frame moved something (`None`: standing still), the
/// click-to-move goal and the item it reached that is to be opened or entered now, the interact or tag pose (start
/// time, blinking), and type-ahead (the letters typed and when the last came).
#[derive(Default)]
struct PlayerControl {
    body: Body,
    held: u32,
    pressed: u32,
    run: bool,
    last: Option<f64>,
    auto: Option<auto::Goal>,
    pending_use: Option<ItemIx>,
    pose: Option<(f64, bool)>,
    typed: (String, f64),
}

/// The camera: the level pixel at the image's top left (`None`: jump to the character), when it last moved (`None`:
/// it has settled; its own clock, as the player's `last` is already this frame's time when the camera follows), a
/// door's closing circle (start time, what follows) and the opening one after it (start time).
#[derive(Default)]
struct PlatCamera {
    cam: Option<(f32, f32)>,
    cam_at: Option<f64>,
    transition: Option<(f64, Then)>,
    opened: Option<f64>,
}

/// The carried files (references, not copies), whether some come from a folder they cannot be moved out of (an
/// archive: they are only copied), and the worker checking files to throw away.
#[derive(Default)]
struct Backpack {
    carried: Vec<PathBuf>,
    from_read_only: bool,
    discarding: Option<filemar_fs::control::Control>,
}

/// What the shown items are drawn as besides their kind: the paintings' pictures by item and the load and index epoch
/// they are for, the stacks and duplicates of the shown part (for the shown items they were found in) and the stack
/// fanned out (its front file).
#[derive(Default)]
struct Exhibits {
    thumbs: std::collections::HashMap<ItemIx, Vec<u32>>,
    thumbs_for: Option<IndexStamp>,
    stacks: Built<ViewStamp, stacks::Stacks>,
    fanned: Option<ItemRef>,
}

/// What lies over the level: the HUD's hit areas, the toast, the overlay, the folders walked through (for the world
/// map), the bell rung last (its item) and when, and whether the character moved once (the controls hint is gone).
#[derive(Default)]
struct PlatHud {
    hits: hud::Hits,
    toast: Option<(String, f64)>,
    overlay: Overlay,
    visited: Vec<PathBuf>,
    rang: Option<(ItemRef, f64)>,
    moved_once: bool,
}

/// What a frame is drawn with: the canvas, the level image of the last frame (dropped from the atlas when the next
/// one replaces it), the view's area, window pixels per image pixel, the objects and houses drawn, the theme and the
/// load and content it was picked for.
#[derive(Default)]
struct PlatCanvas {
    canvas: render::Canvas,
    image: Option<Arc<RenderImage>>,
    area: Rect,
    px: f32,
    draws: Vec<render::ObjDraw>,
    house_draws: Vec<houses::HouseDraw>,
    theme: usize,
    theme_for: Option<(u64, u64)>,
}

/// The folder's changes and its subfolder scan, and the sort groups of the whole folder (list position, group) for
/// the progress strip with what they are for.
#[derive(Default)]
struct FolderWatch {
    live: live::Live,
    scan: live::Scan,
    groups: Vec<(usize, Sign)>,
    groups_for: Option<(u64, u64, u64)>,
}

#[derive(Default)]
pub(super) struct Plat {
    /// The view Esc goes back to.
    back_to: Option<ViewMode>,
    course: Course,
    player: PlayerControl,
    camera: PlatCamera,
    pack: Backpack,
    exhibits: Exhibits,
    screen: PlatHud,
    paint: PlatCanvas,
    watch: FolderWatch,
}

impl Plat {
    /// The view was switched to the platformer from `from`.
    pub(super) fn entered(&mut self, vcx: &mut ViewMut<'_>, from: ViewMode) {
        self.back_to = Some(from);
        self.course.built = None;
        self.course.folder = PathBuf::new();
        self.screen.overlay = Overlay::None;
        (self.player.held, self.player.pressed) = (0, 0);
        self.course.start_at = vcx.core.sel().cursor().map(|c| vcx.core.content().item_ref(c));
    }

    /// The view Esc returns to.
    fn back_to(&self) -> ViewMode {
        self.back_to.filter(|&m| m != ViewMode::Platformer).unwrap_or(ViewMode::Details)
    }

    /// How many parts the folder's level has.
    fn parts(&self, vcx: &ViewRead<'_>) -> usize {
        vcx.core.shown().view().len().div_ceil(PART_ITEMS).max(1)
    }

    /// Keeps the level fitting the list (each paint): another folder starts the character anew, a change of the
    /// same folder rebuilds the level around them.
    fn sync(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App) {
        let cleanup = crate::shared::Shared::get(cx).settings().plat.cleanup;
        let key = (vcx.core.view_stamp(), vcx.core.content().version(), self.course.part, cleanup);
        if self.course.built == Some(key) {
            return;
        }
        let new_folder = self.course.folder != vcx.core.folder();
        if new_folder {
            self.course.folder = vcx.core.folder().to_path_buf();
            self.visit(vcx);
            self.course.part = 0;
            self.watch.live = Default::default();
            self.player.auto = None;
            self.exhibits.fanned = None;
            self.course.seed = hash_of(vcx.core.folder()) as u32;
            self.paint.theme_for = None;
            self.course.cave = hud::chain(vcx.core.folder()).len() > crate::theme::plat::UNDERGROUND;
        }
        self.course.part = self.course.part.min(self.parts(&vcx.read()) - 1);
        let arrival = self.arrival(vcx);
        if let Some(pos) = arrival {
            self.course.part = pos / PART_ITEMS;
        }
        let anchor = if new_folder { None } else { self.anchor() };
        self.build(vcx, cleanup);
        self.course.built = Some((key.0, key.1, self.course.part, cleanup));
        match arrival.and_then(|pos| self.spot(&vcx.read(), pos)) {
            Some(x) => {
                self.player.body.place_on(&self.course.level, x);
                self.camera.cam = None;
            }
            None if new_folder => {
                self.player.body = Body::at(WAY_UP_X + 2.5, GROUND);
                self.camera.cam = None;
            }
            None => self.keep_place(vcx, anchor),
        }
    }

    /// Where the character stands relative to the files and houses: the list position of the nearest one at or
    /// left of it and how far right of that one's middle (a rebuilt level puts it there again).
    fn anchor(&self) -> Option<(usize, f32)> {
        let (l, x) = (&self.course.level, self.player.body.x());
        let file = l.objects.iter().rev().find(|o| o.x <= x).map(|o| (o.pos, o.x));
        let house = l.houses.iter().rev().find(|h| h.x <= x).map(|h| (h.pos, h.x));
        let (pos, at) = match (file, house) {
            (Some(f), Some(h)) => {
                if f.1 >= h.1 {
                    f
                } else {
                    h
                }
            }
            (f, h) => f.or(h)?,
        };
        Some((pos, x - at))
    }

    /// Puts the character back where `anchor` says after the level was rebuilt (the camera moves along), else
    /// keeps it inside the level.
    fn keep_place(&mut self, vcx: &mut ViewMut<'_>, anchor: Option<(usize, f32)>) {
        let old = self.player.body.x();
        let x = anchor.and_then(|(pos, dx)| self.spot(&vcx.read(), pos).map(|x| x + dx)).unwrap_or(old);
        let l = &self.course.level;
        let x = x.clamp(1.0, (l.width - 1.0).max(1.0));
        if self.player.body.grounded() {
            self.player.body.place_on(l, x);
        } else {
            self.player.body.set_x(x);
        }
        if let Some(cam) = &mut self.camera.cam {
            cam.0 += (x - old) * filemar_scenes::plat::TILE_PX as f32;
        }
    }

    /// The list position the character arrives at, once the folder is listed: the folder it came up from, or the
    /// list's cursor when the view was switched on.
    fn arrival(&mut self, vcx: &mut ViewMut<'_>) -> Option<usize> {
        if vcx.is_loading() {
            return None;
        }
        if let Some(r) = self.course.start_at.take() {
            let item = vcx.core.content().resolve(r)?;
            return vcx.core.shown().view().iter().position(|&i| i == item);
        }
        let from = self.course.came_from.take()?;
        let name = from.file_name()?;
        vcx.core.shown().view().iter().position(|&i| vcx.core.listing().os_name(i) == name)
    }

    /// The sort groups of the whole folder, for the progress strip (worked out again only when the view changed).
    fn groups(&mut self, vcx: &mut ViewMut<'_>) {
        let key = (vcx.core.content().load_generation(), vcx.core.shown().version(), vcx.core.content().version());
        if self.watch.groups_for == Some(key) {
            return;
        }
        self.watch.groups_for = Some(key);
        self.watch.groups.clear();
        let signer = Signer::new(vcx.core.shown().sort().key);
        let mut last = None;
        for (pos, &i) in vcx.core.shown().view().iter().enumerate() {
            if vcx.core.listing().item(i).is_dir() {
                continue;
            }
            let s = signer.sign(vcx.core.listing(), i);
            if s != Sign::None && last != Some(s) {
                self.watch.groups.push((pos, s));
            }
            last = Some(s);
        }
    }

    fn visit(&mut self, vcx: &mut ViewMut<'_>) {
        let v = &mut self.screen.visited;
        if !v.iter().any(|p| p == vcx.core.folder()) {
            v.push(vcx.core.folder().to_path_buf());
            if v.len() > crate::theme::plat::VISITED_MAX {
                v.remove(0);
            }
        }
    }

    /// Shows another part of the level with the character at its left end (`at_end`: its right end).
    fn show_part(&mut self, vcx: &mut ViewMut<'_>, part: usize, at_end: bool, cx: &gpui::App) {
        self.course.part = part;
        self.course.built = None;
        self.sync(vcx, cx);
        let x = if at_end { self.course.level.width - 1.0 } else { 1.0 };
        self.player.body.place_on(&self.course.level, x);
        self.camera.cam = None;
    }

    /// Puts the character at list item `item` (switching to its part) and makes it the cursor.
    fn warp_to(&mut self, vcx: &mut ViewMut<'_>, item: ItemIx, cx: &gpui::App) {
        let Some(pos) = vcx.core.shown().view().iter().position(|&i| i == item) else { return };
        self.warp_to_pos(vcx, pos, cx);
    }

    /// Puts the character at the item at list position `pos`.
    fn warp_to_pos(&mut self, vcx: &mut ViewMut<'_>, pos: usize, cx: &gpui::App) {
        let Some(&item) = vcx.core.shown().view().get(pos) else { return };
        if pos / PART_ITEMS != self.course.part {
            self.course.part = pos / PART_ITEMS;
            self.course.built = None;
        }
        self.sync(vcx, cx);
        self.player.auto = None;
        if let Some(x) = self.spot(&vcx.read(), pos) {
            self.player.body.place_on(&self.course.level, x);
            self.camera.cam = None;
        }
        vcx.core.sel_mut().set_cursor(Some(item));
    }

    /// The x where the character stands at the item at list position `pos` of the shown part: its file's (or its
    /// stack's) middle, or its house's.
    fn spot(&self, vcx: &ViewRead<'_>, pos: usize) -> Option<f32> {
        let l = self.level_items(vcx)?;
        let item = *vcx.core.shown().view().get(pos)?;
        let front = self.stacks_now(vcx).and_then(|s| s.stack_of.get(&item)).copied().unwrap_or(item);
        let file = l.objects.iter().find(|o| o.pos == pos || o.item == front).map(|o| o.x);
        file.or_else(|| l.houses.iter().find(|h| h.pos == pos).map(|h| h.x))
    }

    /// The level for what reads its files' and houses' list items: only while it was built for the items shown
    /// now, `None` between a change of the list and the next paint (its geometry stays usable).
    fn level_items(&self, vcx: &ViewRead<'_>) -> Option<&Level> {
        self.course.built.is_some_and(|b| b.0 == vcx.core.view_stamp()).then_some(&self.course.level)
    }

    /// The stacks and duplicates of the shown part, while they were found for the items shown now.
    fn stacks_now(&self, vcx: &ViewRead<'_>) -> Option<&stacks::Stacks> {
        self.exhibits.stacks.get(vcx.core.view_stamp())
    }

    /// The list item the character stands at.
    fn at_item(&self, vcx: &ViewRead<'_>) -> Option<ItemIx> {
        self.course.at.and_then(|k| self.level_items(vcx)?.objects.get(k)).map(|o| o.item)
    }

    /// The folder (list item) of the house the character stands in front of.
    fn house_item(&self, vcx: &ViewRead<'_>) -> Option<ItemIx> {
        self.course.house.and_then(|k| self.level_items(vcx)?.houses.get(k)).map(|h| h.item)
    }

    /// The highlighted target: the file the character stands at, else the house in front.
    fn focus_item(&self, vcx: &ViewRead<'_>) -> Option<ItemIx> {
        self.at_item(vcx).or_else(|| self.house_item(vcx))
    }

    /// Shows a short message over the progress strip; one frame after its time takes it away again.
    fn toast(&mut self, text: String, cx: &mut gpui::Context<FileList>) {
        self.screen.toast = Some((text, crate::anim::now()));
        let wait = std::time::Duration::from_secs_f64(crate::theme::plat::TOAST);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// The name a folder path shows (a drive's label in "This PC").
    fn folder_name<'a>(&self, path: &'a Path) -> std::borrow::Cow<'a, str> {
        if crate::archive::kind_of(path).is_this_pc() {
            return std::borrow::Cow::Borrowed(filemar_i18n::t("common.this_pc"));
        }
        path.file_name().map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy())
    }

    /// Where the rename field shows: over the object the character stands at.
    pub(in crate::list) fn rename_rect(&self, height: f32) -> Rect {
        let a = self.paint.area;
        let w = crate::theme::plat::BUBBLE_W.min(a.width() - 32.0);
        let top = a.top() + crate::theme::plat::HUD_HEIGHT + 12.0;
        Rect::from_min_size(super::geom::v2(a.center().x - w / 2.0, top), super::geom::v2(w, height))
    }

    /// Where a context menu opened with the keyboard appears: at the character.
    pub(in crate::list) fn menu_anchor(&self) -> gpui::Point<gpui::Pixels> {
        self.player_screen().to_point()
    }
}

/// A number that stays the same for the same value.
fn hash_of(v: &(impl Hash + ?Sized)) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}
