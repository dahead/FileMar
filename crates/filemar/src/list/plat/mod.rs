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
pub(in crate::list) use list_view::PlatView;

pub(in crate::list) use live::Found as PlatFound;
pub(in crate::list) use trash::Checked as PlatTrashChecked;

use super::FileList;
use super::geom::Rect;
use filemar_core::plat::body::Body;
use filemar_core::plat::level::{GROUND, Level, PART_ITEMS, WAY_UP_X};
use filemar_core::plat::sign::{Sign, Signer};
use filemar_core::settings::ViewMode;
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
type BuiltFor = (u64, u64, u64, usize, bool);

#[derive(Default)]
pub(super) struct Plat {
    /// The view Esc goes back to.
    back_to: Option<ViewMode>,
    level: Level,
    part: usize,
    built: Option<BuiltFor>,
    /// The folder the level shows: another one starts the character at the left end.
    folder: PathBuf,
    /// The folder just left upwards: the character arrives at its door once it is in the level.
    came_from: Option<PathBuf>,
    /// The item the character starts at when the view is switched on (the list's cursor).
    start_at: Option<u32>,
    body: Body,
    /// The level pixel at the image's top left (`None`: jump to the character).
    cam: Option<(f32, f32)>,
    /// When the camera last moved (`None`: it has settled); its own clock, as `last` is already this frame's time
    /// when the camera follows.
    cam_at: Option<f64>,
    /// Bits of the held actions, and of the ones pressed since the last step (jump, drop).
    held: u32,
    pressed: u32,
    run: bool,
    /// When the last frame moved something (`None`: standing still).
    last: Option<f64>,
    auto: Option<auto::Goal>,
    /// An item click-to-move reached that is to be opened or entered now.
    pending_use: Option<u32>,
    canvas: render::Canvas,
    /// The level image of the last frame (dropped from the atlas when the next one replaces it).
    image: Option<Arc<RenderImage>>,
    area: Rect,
    /// Window pixels per image pixel.
    px: f32,
    draws: Vec<render::ObjDraw>,
    house_draws: Vec<houses::HouseDraw>,
    theme: usize,
    cave: bool,
    seed: u32,
    /// The object the character stands at, and the house it stands in front of.
    at: Option<usize>,
    house: Option<usize>,
    overlay: Overlay,
    /// The carried files (references, not copies).
    backpack: Vec<PathBuf>,
    /// Some carried files come from a folder they cannot be moved out of (an archive): they are only copied.
    from_read_only: bool,
    /// Folders walked through, for the world map.
    visited: Vec<PathBuf>,
    toast: Option<(String, f64)>,
    /// The interact or tag pose (start time, blinking).
    pose: Option<(f64, bool)>,
    /// A door's closing circle (start time, what follows) and the opening one after it (start time).
    transition: Option<(f64, Then)>,
    opened: Option<f64>,
    live: live::Live,
    scan: live::Scan,
    hud: hud::Hits,
    /// The character moved once: the controls hint is gone.
    moved_once: bool,
    /// Type-ahead: the letters typed and when the last came.
    typed: (String, f64),
    /// The sort groups of the whole folder (list position, group) for the progress strip, and what they are for.
    groups: Vec<(usize, Sign)>,
    groups_for: Option<(u64, u64, u64)>,
    /// The items of the shown part that are duplicates in a comparison (critters in the cleanup mode).
    dupes: std::collections::HashSet<u32>,
    /// The stacks of related files of the shown part: their files by the front one (which comes first), and the
    /// front file by each of them; the stack fanned out (its front file).
    stacks: std::collections::HashMap<u32, Vec<u32>>,
    stack_of: std::collections::HashMap<u32, u32>,
    /// The first file of each stack in the list's order (by front file), and each stacked file's list position.
    stack_first: std::collections::HashMap<u32, u32>,
    stack_pos: std::collections::HashMap<u32, usize>,
    fanned: Option<u32>,
    /// The paintings' pictures by item, and the load and index epoch they are for.
    thumbs: std::collections::HashMap<u32, Vec<u32>>,
    thumbs_for: Option<(u64, u64)>,
    /// The load and index epoch the item indices held over frames (walk goal, use, fanned stack, bell) are for.
    items_for: Option<(u64, u64)>,
    /// The load and content the theme was picked for.
    theme_for: Option<(u64, u64)>,
    /// The worker checking files to throw away.
    discarding: Option<filemar_core::control::Control>,
    /// The bell rung last (its item) and when.
    rang: Option<(u32, f64)>,
}

impl FileList {
    pub fn is_plat(&self) -> bool {
        self.core.mode() == ViewMode::Platformer
    }

    /// The view was switched to the platformer from `from`.
    pub(super) fn plat_entered(&mut self, from: ViewMode) {
        self.views.plat.back_to = Some(from);
        self.views.plat.built = None;
        self.views.plat.folder = PathBuf::new();
        self.views.plat.overlay = Overlay::None;
        (self.views.plat.held, self.views.plat.pressed) = (0, 0);
        self.views.plat.start_at = self.core.sel.cursor;
    }

    /// The view Esc returns to.
    fn plat_back_to(&self) -> ViewMode {
        self.views.plat.back_to.filter(|&m| m != ViewMode::Platformer).unwrap_or(ViewMode::Details)
    }

    /// How many parts the folder's level has.
    fn plat_parts(&self) -> usize {
        self.core.view.len().div_ceil(PART_ITEMS).max(1)
    }

    /// Keeps the level fitting the list (each paint): another folder starts the character anew, a change of the
    /// same folder rebuilds the level around them.
    fn plat_sync(&mut self, cx: &gpui::App) {
        let cleanup = crate::shared::Shared::get(cx).settings.plat.cleanup;
        // A reload (same folder, other items) moves the item indices: what was held for one is let go.
        let stamp = self.core.index_stamp();
        if self.views.plat.items_for != Some(stamp) {
            self.views.plat.items_for = Some(stamp);
            (self.views.plat.auto, self.views.plat.pending_use, self.views.plat.fanned, self.views.plat.rang) =
                (None, None, None, None);
        }
        let key = (
            self.core.load_generation,
            self.core.view_version,
            self.core.content_version,
            self.views.plat.part,
            cleanup,
        );
        if self.views.plat.built == Some(key) {
            return;
        }
        let new_folder = self.views.plat.folder != self.core.folder;
        if new_folder {
            self.views.plat.folder = self.core.folder.clone();
            self.plat_visit();
            self.views.plat.part = 0;
            self.views.plat.live = Default::default();
            self.views.plat.auto = None;
            self.views.plat.fanned = None;
            self.views.plat.seed = hash_of(&self.core.folder) as u32;
            self.views.plat.theme_for = None;
            self.views.plat.cave = hud::chain(&self.core.folder).len() > crate::theme::plat::UNDERGROUND;
        }
        self.views.plat.part = self.views.plat.part.min(self.plat_parts() - 1);
        let arrival = self.plat_arrival();
        if let Some(pos) = arrival {
            self.views.plat.part = pos / PART_ITEMS;
        }
        let anchor = if new_folder { None } else { self.plat_anchor() };
        self.plat_build(cleanup);
        self.views.plat.built = Some((key.0, key.1, key.2, self.views.plat.part, cleanup));
        match arrival.and_then(|pos| self.plat_spot(pos)) {
            Some(x) => {
                let plat = &mut *self.views.plat;
                plat.body.place_on(&plat.level, x);
                self.views.plat.cam = None;
            }
            None if new_folder => {
                self.views.plat.body = Body::at(WAY_UP_X + 2.5, GROUND);
                self.views.plat.cam = None;
            }
            None => self.plat_keep_place(anchor),
        }
    }

    /// Where the character stands relative to the files and houses: the list position of the nearest one at or
    /// left of it and how far right of that one's middle (a rebuilt level puts it there again).
    fn plat_anchor(&self) -> Option<(usize, f32)> {
        let (l, x) = (&self.views.plat.level, self.views.plat.body.x);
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
    fn plat_keep_place(&mut self, anchor: Option<(usize, f32)>) {
        let old = self.views.plat.body.x;
        let x = anchor.and_then(|(pos, dx)| self.plat_spot(pos).map(|x| x + dx)).unwrap_or(old);
        let plat = &mut *self.views.plat;
        let l = &plat.level;
        let x = x.clamp(1.0, (l.width - 1.0).max(1.0));
        if plat.body.grounded {
            plat.body.place_on(l, x);
        } else {
            plat.body.x = x;
        }
        if let Some(cam) = &mut self.views.plat.cam {
            cam.0 += (x - old) * filemar_core::plat::level::TILE_PX as f32;
        }
    }

    /// The list position the character arrives at, once the folder is listed: the folder it came up from, or the
    /// list's cursor when the view was switched on.
    fn plat_arrival(&mut self) -> Option<usize> {
        if self.is_loading() {
            return None;
        }
        if let Some(item) = self.views.plat.start_at.take() {
            return self.core.view.iter().position(|&i| i == item);
        }
        let from = self.views.plat.came_from.take()?;
        let name = from.file_name()?;
        self.core.view.iter().position(|&i| self.core.listing.os_name(i as usize) == name)
    }

    /// The sort groups of the whole folder, for the progress strip (worked out again only when the view changed).
    fn plat_groups(&mut self) {
        let key = (self.core.load_generation, self.core.view_version, self.core.content_version);
        if self.views.plat.groups_for == Some(key) {
            return;
        }
        self.views.plat.groups_for = Some(key);
        self.views.plat.groups.clear();
        let signer = Signer::new(self.core.sort.key);
        let mut last = None;
        for (pos, &i) in self.core.view.iter().enumerate() {
            if self.core.listing.item(i as usize).is_dir() {
                continue;
            }
            let s = signer.sign(&self.core.listing, i as usize);
            if s != Sign::None && last != Some(s) {
                self.views.plat.groups.push((pos, s));
            }
            last = Some(s);
        }
    }

    fn plat_visit(&mut self) {
        let v = &mut self.views.plat.visited;
        if !v.contains(&self.core.folder) {
            v.push(self.core.folder.clone());
            if v.len() > crate::theme::plat::VISITED_MAX {
                v.remove(0);
            }
        }
    }

    /// Shows another part of the level with the character at its left end (`at_end`: its right end).
    fn plat_show_part(&mut self, part: usize, at_end: bool, cx: &gpui::App) {
        self.views.plat.part = part;
        self.views.plat.built = None;
        self.plat_sync(cx);
        let plat = &mut *self.views.plat;
        let x = if at_end { plat.level.width - 1.0 } else { 1.0 };
        plat.body.place_on(&plat.level, x);
        self.views.plat.cam = None;
    }

    /// Puts the character at list item `item` (switching to its part) and makes it the cursor.
    fn plat_warp_to(&mut self, item: u32, cx: &gpui::App) {
        let Some(pos) = self.core.view.iter().position(|&i| i == item) else { return };
        self.plat_warp_to_pos(pos, cx);
    }

    /// Puts the character at the item at list position `pos`.
    fn plat_warp_to_pos(&mut self, pos: usize, cx: &gpui::App) {
        let Some(&item) = self.core.view.get(pos) else { return };
        if pos / PART_ITEMS != self.views.plat.part {
            self.views.plat.part = pos / PART_ITEMS;
            self.views.plat.built = None;
        }
        self.plat_sync(cx);
        self.views.plat.auto = None;
        if let Some(x) = self.plat_spot(pos) {
            let plat = &mut *self.views.plat;
            plat.body.place_on(&plat.level, x);
            self.views.plat.cam = None;
        }
        self.core.sel.cursor = Some(item);
    }

    /// The x where the character stands at the item at list position `pos` of the shown part: its file's (or its
    /// stack's) middle, or its house's.
    fn plat_spot(&self, pos: usize) -> Option<f32> {
        let l = &self.views.plat.level;
        let item = *self.core.view.get(pos)?;
        let front = self.views.plat.stack_of.get(&item).copied().unwrap_or(item);
        let file = l.objects.iter().find(|o| o.pos == pos || o.item == front).map(|o| o.x);
        file.or_else(|| l.houses.iter().find(|h| h.pos == pos).map(|h| h.x))
    }

    /// The list item the character stands at.
    fn plat_at_item(&self) -> Option<u32> {
        self.views.plat.at.and_then(|k| self.views.plat.level.objects.get(k)).map(|o| o.item)
    }

    /// The folder (list item) of the house the character stands in front of.
    fn plat_house_item(&self) -> Option<u32> {
        self.views.plat.house.and_then(|k| self.views.plat.level.houses.get(k)).map(|h| h.item)
    }

    /// The highlighted target: the file the character stands at, else the house in front.
    fn plat_focus_item(&self) -> Option<u32> {
        self.plat_at_item().or_else(|| self.plat_house_item())
    }

    /// Shows a short message over the progress strip; one frame after its time takes it away again.
    fn plat_toast(&mut self, text: String, cx: &mut gpui::Context<Self>) {
        self.views.plat.toast = Some((text, crate::anim::now()));
        let wait = std::time::Duration::from_secs_f64(crate::theme::plat::TOAST);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// The name a folder path shows (a drive's label in "This PC").
    fn plat_folder_name(&self, path: &Path) -> String {
        if filemar_core::virtual_folder::is_this_pc(path) {
            return filemar_core::i18n::t("common.this_pc").to_owned();
        }
        path.file_name().map_or_else(|| path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
    }

    /// Where the rename field shows: over the object the character stands at.
    pub(in crate::list) fn plat_rename_rect(&self, height: f32) -> Rect {
        let a = self.views.plat.area;
        let w = crate::theme::plat::BUBBLE_W.min(a.width() - 32.0);
        let top = a.top() + crate::theme::plat::HUD_HEIGHT + 12.0;
        Rect::from_min_size(super::geom::v2(a.center().x - w / 2.0, top), super::geom::v2(w, height))
    }

    /// Where a context menu opened with the keyboard appears: at the character.
    pub(in crate::list) fn plat_context_anchor(&self) -> gpui::Point<gpui::Pixels> {
        self.plat_player_screen().to_point()
    }
}

/// A number that stays the same for the same value.
fn hash_of(v: &(impl Hash + ?Sized)) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}
