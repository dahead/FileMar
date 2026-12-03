//! The timeline before each frame: the items' times and classes when they changed, the towers when the items or
//! the unit changed, the weights when a folder scan arrived, the pitch of a running zoom, the setup of a new
//! folder or unit (with its time travel), the lit windows, the places of the towers and the cursor item followed into
//! view (gliding where it is far).

use super::Frame;
use super::Timeline;
use crate::model::{self, AxisTime};
use crate::theme as tm;
use filemar_fs::listing::ItemIx;
use filemar_fs::listing::SortKey;
use filemar_fs::time::Timestamp;
use filemar_fs::tree::FileClass;
use filemar_ui_base::geom::v2;
use filemar_view::layout::Layout;
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;

impl Timeline {
    /// The time the timeline shows for `item`: the sorted date column's, else the modified time (also where the
    /// file system records no creation time).
    pub(super) fn item_time(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<Timestamp> {
        let it = vcx.core.listing().item(item);
        let t = match self.source(vcx) {
            SortKey::Created => it.created,
            SortKey::Accessed => vcx.core.listing().accessed(item),
            SortKey::Changed => vcx.core.listing().changed(item),
            _ => it.modified,
        };
        t.or(it.modified)
    }

    /// Where `item` stands on the time axis.
    pub(super) fn time(&self, vcx: &ViewRead<'_>, item: ItemIx) -> AxisTime {
        AxisTime::of_item(self.item_time(vcx, item))
    }

    /// The class rank of `item`: folders at the bottom, then the file classes.
    fn class(&self, vcx: &ViewRead<'_>, item: ItemIx) -> u8 {
        if vcx.core.listing().item(item).is_dir() {
            return tm::FOLDER_RANK;
        }
        let class = FileClass::of(vcx.core.listing().ext(item));
        FileClass::ALL.iter().position(|&c| c == class).map_or(FileClass::ALL.len() as u8, |i| i as u8 + 1)
    }

    /// The weight of the item in row `row` (units of height), growing with the logarithm of a file's size or a
    /// folder's entry count, so a gigabyte stands clearly above a kilobyte without hiding the small ones.
    fn weight(&self, vcx: &ViewRead<'_>, row: u32) -> f32 {
        let item = vcx.core.shown().view()[row as usize];
        let it = vcx.core.listing().item(item);
        if !it.is_dir() {
            return 1.0 + (1.0 + it.size as f64 / tm::SIZE_STEP).log2() as f32;
        }
        // Not counted yet (or not countable): one unit.
        self.folder_count(vcx, item).map_or(1.0, |n| 1.0 + tm::FOLDER_UNITS * (1.0 + n as f32).log2())
    }

    /// Brings the skyline up to date before a frame (`frame` holds the geometry of this paint without the scroll
    /// and the height scale). Returns whether something keeps moving (another frame is needed).
    pub(super) fn sync(&mut self, vcx: &mut ViewMut<'_>, mut frame: Frame, cx: &mut App) -> bool {
        // The orientation decides which offset is the one along the axis; a turned view keeps its place.
        let turned = self.frame.vertical != frame.vertical && self.scale.scaled_for.is_some();
        let offset = self.offset(&vcx.read());
        self.frame = Frame { zero: self.frame.zero, unit: self.frame.unit, ..frame };
        if turned {
            vcx.core.viewport_mut().scroll_mut().offset = v2(0.0, 0.0);
            self.set_offset(vcx, offset);
        }
        self.scan(vcx);
        let shown = self.unit(&vcx.read());
        let key = (vcx.core.view_stamp(), vcx.core.content().version(), self.source(&vcx.read()));
        if self.towers.items_built != Some(key) {
            self.towers.items_built = Some(key);
            let mut times = std::mem::take(&mut self.towers.times);
            let mut classes = std::mem::take(&mut self.towers.classes);
            times.clear();
            times.extend(vcx.core.shown().view().iter().map(|&i| self.time(&vcx.read(), i)));
            classes.clear();
            classes.extend(vcx.core.shown().view().iter().map(|&i| self.class(&vcx.read(), i)));
            self.towers.sorted.clear();
            self.towers.sorted.extend_from_slice(&times);
            self.towers.sorted.sort_unstable();
            self.scale.fitting = model::fitting(&self.towers.sorted);
            let shapes = self.scale.fitting.iter().map(|&u| (u, model::shape(&self.towers.sorted, u)));
            self.scale.shapes = shapes.collect();
            self.scale.automatic = self.pick_automatic();
            (self.towers.times, self.towers.classes) = (times, classes);
            self.towers.built_unit = None;
        }
        // The folder's own unit where it fits the items (no calendar math per frame).
        let saved = super::LOOK.get(vcx.look_sections()).unit;
        let unit = saved.filter(|u| self.scale.fitting.contains(u)).unwrap_or(self.scale.automatic);
        self.scale.unit = unit;
        if self.towers.built_unit != Some(unit) {
            self.towers.built_unit = Some(unit);
            self.sky.build(&self.towers.times, &self.towers.classes, unit);
            self.towers.placed += 1;
            if let Some(order) = self.towers.order.rebuild((self.towers.placed, vcx.core.view_stamp())) {
                order.by_pos.clear();
                order.by_pos.extend(self.sky.order().iter().map(|&row| vcx.core.shown().view()[row as usize]));
                order.item_pos.clear();
                order.item_pos.resize(vcx.core.listing().len(), u32::MAX);
                for (pos, &item) in order.by_pos.iter().enumerate() {
                    order.item_pos[item] = pos as u32;
                }
            }
            self.weights.weighed = None;
            self.hover.set_hovered(None);
        }
        if self.weights.weighed != Some(self.weights.scans) {
            self.weights.weighed = Some(self.weights.scans);
            let mut sky = std::mem::take(&mut self.sky);
            sky.weigh(|row| self.weight(&vcx.read(), row));
            self.sky = sky;
        }
        self.recent(vcx);
        let travel = self.setup(vcx, unit).or_else(|| self.pending_travel()).or(turned.then_some(false));
        let moving = self.step(vcx) | self.glide_step(vcx);
        if self.scale.fitted && self.motion.zoom.is_none() {
            // Spread over the view, also when it grows or shrinks or more items stream in.
            self.scale.pitch = self.fit_pitch(unit);
        }
        self.sky.place(self.scale.pitch, self.scale.pitch * tm::JUMP_SHARE);
        frame.unit = (frame.sky / self.sky.reference().max(1.0)).min(tm::UNIT_MAX);
        let landing = self.scale.pending_anchor.map(|(_, at)| at);
        if let Some((t, at)) = self.scale.pending_anchor.take()
            && let Some(i) = self.sky.tower_near_time(t)
        {
            // The new unit lands with the anchor's tower where the anchor was.
            let u = self.sky.towers()[i].u + self.bar() / 2.0;
            let offset = frame.start() + self.lead() + u - at;
            self.set_offset(vcx, offset);
        }
        let content = self.sky.length() + 2.0 * tm::LANE_PAD;
        let area = frame.area;
        let size = if frame.vertical { v2(area.width(), content) } else { v2(content, area.height()) };
        vcx.core.viewport_mut().scroll_mut().update(size, area.size());
        let lead = self.lead();
        self.frame = Frame { zero: frame.start() + lead - self.offset(&vcx.read()), ..frame };
        let moving = self.follow(vcx, cx) | moving;
        if let Some(new_folder) = travel {
            self.travel(vcx, new_folder, landing, cx);
        }
        vcx.core.viewport_mut().set_layout(Layout::Grid { cell: v2(1.0, 1.0), cols: 1 });
        vcx.core.viewport_mut().scroll_mut().to_item = None;
        if self.unit(&vcx.read()) != shown {
            vcx.notify(); // the status bar names the unit
        }
        moving
    }

    /// Sets the view up for a new folder (or the view coming in) or a new unit. Returns the time travel to start:
    /// `Some(true)` for a new folder (with the full flash), `Some(false)` for a new unit.
    fn setup(&mut self, vcx: &mut ViewMut<'_>, unit: model::TimeUnit) -> Option<bool> {
        match &self.scale.scaled_for {
            Some((folder, u)) if *folder == vcx.core.folder() && *u == unit => None,
            Some((folder, _)) if *folder == vcx.core.folder() && vcx.is_loading() => {
                // The unit that fits changes while the items stream in: nothing to travel to.
                self.scale.scaled_for = Some((vcx.core.folder().to_path_buf(), unit));
                None
            }
            Some((folder, _)) if *folder == vcx.core.folder() => {
                self.scale.scaled_for = Some((vcx.core.folder().to_path_buf(), unit));
                (self.motion.zoom, self.motion.glide) = (None, None);
                // Reached by zooming: the skyline keeps its length; else it is spread over the view.
                match self.scale.pending_pitch.take() {
                    Some(pitch) => (self.scale.pitch, self.scale.fitted) = (pitch, false),
                    None => self.scale.fitted = true,
                }
                // Only a unit the user asked for travels; one that fits better after a change in the folder
                // comes in quietly.
                std::mem::take(&mut self.scale.unit_requested).then_some(false)
            }
            _ => {
                self.scale.scaled_for = Some((vcx.core.folder().to_path_buf(), unit));
                (self.motion.zoom, self.motion.glide) = (None, None);
                (self.scale.fitted, self.scale.pending_pitch, self.scale.unit_requested) = (true, None, false);
                self.scale.pending_anchor = None;
                self.motion.followed = None;
                // A new folder opens at its newest items unless an item is to be shown.
                if vcx.core.sel().cursor().is_none() {
                    self.set_offset(vcx, f32::MAX);
                }
                Some(true)
            }
        }
    }

    /// Moves a running zoom on: the pitch, and the offset that keeps its anchor in place.
    fn step(&mut self, vcx: &mut ViewMut<'_>) -> bool {
        let Some(z) = self.motion.zoom else { return false };
        let (pitch, done) = z.at(filemar_ui_base::anim::now());
        self.scale.pitch = pitch;
        if done {
            self.motion.zoom = None;
        }
        let start = self.frame.start();
        let lead = self.lead();
        self.set_offset(vcx, start + lead + z.anchor * pitch - z.at);
        !done
    }

    /// Scrolls the cursor item's tower into view when the cursor moved (keys, a selection made elsewhere), gliding
    /// where it is far. Returns whether a glide started (another frame is needed).
    fn follow(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App) -> bool {
        // A refresh that renumbers the items finds the followed file again by its name.
        match self.motion.followed.as_mut().map(|r| vcx.core.content_mut().resolve_named(r)) {
            // Removed: not a move of the cursor.
            Some(None) => {
                self.follows_cursor(vcx.core);
                return false;
            }
            followed if followed.flatten() == vcx.core.sel().cursor() => return false,
            _ => self.follows_cursor(vcx.core),
        }
        let Some(pos) = vcx.core.sel().cursor().and_then(|item| self.pos_of(&vcx.read(), item)) else { return false };
        let Some(i) = self.sky.tower_of(pos) else { return false };
        let glide = self.show_tower(vcx, i, cx);
        // A jump shows in this frame already.
        let (lead, offset) = (self.lead(), self.offset(&vcx.read()));
        let f = &mut self.frame;
        f.zero = f.start() + lead - offset;
        glide
    }
}
