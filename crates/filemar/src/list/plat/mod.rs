//! The platformer view of the list (`ViewMode::Platformer`, levels in core `plat`): the tab's folder is a
//! side-scrolling level a small character runs and jumps through, drawn as pixel art in the style of the 8- and
//! 16-bit consoles with every text crisp on top. The items stand in the list's own sort order, so folder, sort and
//! selection are the same as in every other view and the window's commands work on them: files as the objects of
//! their class (larger for larger files, sparkling when changed today, weathered when untouched for years), folders
//! as narrow houses in a row behind the files (taller for more entries, lit windows when something in them changed
//! this week, a portal door for links, bars over the door where access is denied), signposts where a sort group of
//! the files starts, hidden items in secret alcoves. One target is highlighted at a time: the file the character
//! stands at, else the house in front; E (Interact) always means the file, ↑ (Enter) always the house. The left end leads up to the parent folder, the right end on to the
//! next part of a large folder or to the next folder beside this one. Nothing hurts: no pits, no enemies, no timer.
//!
//! [`paint`] draws a frame ([`render`] the level into a small image with [`art`] and [`pixels`], [`labels`] the
//! names and the info bubble on top, [`hud`] the bars, [`houses`] the back row), [`input`] and [`keys`] turn mouse
//! and keys into [`act`]ions and click-to-move ([`auto`]), [`backpack`] carries files and drops them into a house, [`panels`] are the warp, fast travel and backpack lists, [`map`] the world map and
//! the overview, [`live`] the watcher's changes and what a worker finds out about the subfolders.

mod act;
mod art;
mod auto;
mod backpack;
mod bubble;
mod houses;
mod hud;
mod input;
mod keys;
mod labels;
mod live;
mod map;
mod paint;
mod panels;
mod pixels;
mod render;

pub(in crate::list) use live::Found as PlatFound;

use super::FileList;
use super::geom::Rect;
use filemar_core::plat::body::Body;
use filemar_core::plat::level::{Entry, GROUND, Level, PART_ITEMS, WAY_UP_X};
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
}

impl FileList {
    pub fn is_plat(&self) -> bool {
        self.mode == ViewMode::Platformer
    }

    /// The view was switched to the platformer from `from`.
    pub(super) fn plat_entered(&mut self, from: ViewMode) {
        self.plat.back_to = Some(from);
        self.plat.built = None;
        self.plat.folder = PathBuf::new();
        self.plat.overlay = Overlay::None;
        (self.plat.held, self.plat.pressed) = (0, 0);
        self.plat.start_at = self.sel.cursor;
    }

    /// The view Esc returns to.
    fn plat_back_to(&self) -> ViewMode {
        self.plat.back_to.filter(|&m| m != ViewMode::Platformer).unwrap_or(ViewMode::Details)
    }

    /// How many parts the folder's level has.
    fn plat_parts(&self) -> usize {
        self.view.len().div_ceil(PART_ITEMS).max(1)
    }

    /// Keeps the level fitting the list (each paint): another folder starts the character anew, a change of the
    /// same folder rebuilds the level around them.
    fn plat_sync(&mut self, cx: &gpui::App) {
        let cleanup = crate::shared::Shared::get(cx).settings.plat.cleanup;
        let key = (self.load_generation, self.view_version, self.content_version, self.plat.part, cleanup);
        if self.plat.built == Some(key) {
            return;
        }
        let new_folder = self.plat.folder != self.folder;
        if new_folder {
            self.plat.folder = self.folder.clone();
            self.plat_visit();
            self.plat.part = 0;
            self.plat.live = Default::default();
            self.plat.auto = None;
            self.plat.seed = hash_of(&self.folder) as u32;
            self.plat.theme = self.plat.seed as usize % art::THEMES.len();
            self.plat.cave = hud::chain(&self.folder).len() > crate::theme::plat::UNDERGROUND;
        }
        self.plat.part = self.plat.part.min(self.plat_parts() - 1);
        let arrival = self.plat_arrival();
        if let Some(pos) = arrival {
            self.plat.part = pos / PART_ITEMS;
        }
        self.plat_build(cleanup);
        self.plat.built = Some((key.0, key.1, key.2, self.plat.part, cleanup));
        match arrival.and_then(|pos| self.plat_spot(pos)) {
            Some((x, y)) => {
                self.plat.body.place(x, y);
                self.plat.cam = None;
            }
            None if new_folder => {
                self.plat.body = Body::at(WAY_UP_X + 2.5, GROUND);
                self.plat.cam = None;
            }
            None => {
                let b = &mut self.plat.body;
                b.x = b.x.clamp(1.0, (self.plat.level.width - 1.0).max(1.0));
            }
        }
    }

    /// The list position the character arrives at, once the folder is listed: the folder it came up from, or the
    /// list's cursor when the view was switched on.
    fn plat_arrival(&mut self) -> Option<usize> {
        if self.is_loading() {
            return None;
        }
        if let Some(item) = self.plat.start_at.take() {
            return self.view.iter().position(|&i| i == item);
        }
        let from = self.plat.came_from.take()?;
        let name = from.file_name()?;
        self.view.iter().position(|&i| self.listing.os_name(i as usize) == name)
    }

    /// Lays out the shown part (`cleanup`: duplicates of a comparison are looked for).
    fn plat_build(&mut self, cleanup: bool) {
        let start = (self.plat.part * PART_ITEMS).min(self.view.len());
        let end = (start + PART_ITEMS).min(self.view.len());
        let signer = Signer::new(self.sort.key);
        let entries: Vec<Entry> = self.view[start..end]
            .iter()
            .map(|&i| {
                let it = self.listing.item(i as usize);
                Entry {
                    item: i,
                    folder: it.is_dir(),
                    hidden: it.is_hidden(),
                    key: hash_of(self.listing.os_name(i as usize)),
                    sign: signer.sign(&self.listing, i as usize),
                }
            })
            .collect();
        let file_before = self.view[..start].iter().rev().find(|&&i| !self.listing.item(i as usize).is_dir());
        let before = file_before.map(|&i| signer.sign(&self.listing, i as usize));
        self.plat.level = Level::build(&entries, start, before);
        (self.plat.at, self.plat.house) = (None, None);
        self.plat.dupes.clear();
        let marks = if cleanup { self.duplicate_marks() } else { Vec::new() };
        if marks.len() == self.listing.len() {
            let dupes = self.view[start..end].iter().copied().filter(|&i| marks[i as usize] != 0);
            self.plat.dupes.extend(dupes);
        }
    }

    /// The sort groups of the whole folder, for the progress strip (worked out again only when the view changed).
    fn plat_groups(&mut self) {
        let key = (self.load_generation, self.view_version, self.content_version);
        if self.plat.groups_for == Some(key) {
            return;
        }
        self.plat.groups_for = Some(key);
        self.plat.groups.clear();
        let signer = Signer::new(self.sort.key);
        let mut last = None;
        for (pos, &i) in self.view.iter().enumerate() {
            if self.listing.item(i as usize).is_dir() {
                continue;
            }
            let s = signer.sign(&self.listing, i as usize);
            if s != Sign::None && last != Some(s) {
                self.plat.groups.push((pos, s));
            }
            last = Some(s);
        }
    }

    fn plat_visit(&mut self) {
        let v = &mut self.plat.visited;
        if !v.contains(&self.folder) {
            v.push(self.folder.clone());
            if v.len() > crate::theme::plat::VISITED_MAX {
                v.remove(0);
            }
        }
    }

    /// Shows another part of the level with the character at its left end (`at_end`: its right end).
    fn plat_show_part(&mut self, part: usize, at_end: bool, cx: &gpui::App) {
        self.plat.part = part;
        self.plat.built = None;
        self.plat_sync(cx);
        let l = &self.plat.level;
        let x = if at_end { l.width - 1.0 } else { 1.0 };
        self.plat.body.place(x, GROUND);
        self.plat.cam = None;
    }

    /// Puts the character at list item `item` (switching to its part) and makes it the cursor.
    fn plat_warp_to(&mut self, item: u32, cx: &gpui::App) {
        let Some(pos) = self.view.iter().position(|&i| i == item) else { return };
        self.plat_warp_to_pos(pos, cx);
    }

    /// Puts the character at the item at list position `pos`.
    fn plat_warp_to_pos(&mut self, pos: usize, cx: &gpui::App) {
        let Some(&item) = self.view.get(pos) else { return };
        if pos / PART_ITEMS != self.plat.part {
            self.plat.part = pos / PART_ITEMS;
            self.plat.built = None;
        }
        self.plat_sync(cx);
        self.plat.auto = None;
        if let Some((x, y)) = self.plat_spot(pos) {
            self.plat.body.place(x, y);
            self.plat.cam = None;
        }
        self.sel.cursor = Some(item);
    }

    /// Where the character stands at the item at list position `pos` of the shown part: on its file's floor, or
    /// on the ground in front of its house.
    fn plat_spot(&self, pos: usize) -> Option<(f32, f32)> {
        let l = &self.plat.level;
        let file = l.objects.iter().find(|o| o.pos == pos).map(|o| (o.x, o.y));
        file.or_else(|| l.houses.iter().find(|h| h.pos == pos).map(|h| (h.x, GROUND)))
    }

    /// The list item the character stands at.
    fn plat_at_item(&self) -> Option<u32> {
        self.plat.at.and_then(|k| self.plat.level.objects.get(k)).map(|o| o.item)
    }

    /// The folder (list item) of the house the character stands in front of.
    fn plat_house_item(&self) -> Option<u32> {
        self.plat.house.and_then(|k| self.plat.level.houses.get(k)).map(|h| h.item)
    }

    /// The highlighted target: the file the character stands at, else the house in front.
    fn plat_focus_item(&self) -> Option<u32> {
        self.plat_at_item().or_else(|| self.plat_house_item())
    }

    /// Shows a short message over the progress strip; one frame after its time takes it away again.
    fn plat_toast(&mut self, text: String, cx: &mut gpui::Context<Self>) {
        self.plat.toast = Some((text, crate::anim::now()));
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
        let a = self.plat.area;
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
