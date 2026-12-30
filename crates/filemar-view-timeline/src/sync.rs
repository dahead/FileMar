//! The timeline before each frame: the items' times and classes when they changed, the towers when the items or
//! the unit changed, the weights when a folder scan arrived, the pitch of a running zoom, the setup of a new
//! folder or unit (with its time travel), the lit windows, the places of the towers and the cursor item followed into
//! view (gliding where it is far).

use super::Frame;
use super::Timeline;
use super::fx::Travel;
use crate::model::{self, Room, StackClass, When};
use crate::theme as tm;
use crate::{Anchor, ItemsKey, ScaledFor};
use filemar_fs::listing::{ItemIx, Row};
use filemar_fs::time::Timestamp;
use filemar_fs::tree::FileClass;
use filemar_ui_base::geom::v2;
use filemar_view::layout::Layout;
use filemar_view::view_cx::{ViewMut, ViewRead};

impl Timeline {
    /// The time the timeline shows for `item`: the sorted date column's, else the modified time (also where the
    /// file system records no creation time).
    pub(super) fn item_time(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<Timestamp> {
        let listing = vcx.core.listing();
        self.source(vcx).of(listing, item).or(listing.item(item).modified)
    }

    /// Where `item` stands on the time axis: at its time, or with the items without a date.
    pub(super) fn time(&self, vcx: &ViewRead<'_>, item: ItemIx) -> When {
        When::of(self.item_time(vcx, item))
    }

    /// The class `item` is stacked by: folders at the bottom, then the file classes.
    fn class(&self, vcx: &ViewRead<'_>, item: ItemIx) -> StackClass {
        if vcx.core.listing().item(item).is_dir() {
            return StackClass::Folder;
        }
        StackClass::File(FileClass::of(vcx.core.listing().ext(item)))
    }

    /// The weight of the item in row `row` (units of height), growing with the logarithm of a file's size or a
    /// folder's entry count, so a gigabyte stands clearly above a kilobyte without hiding the small ones.
    fn weight(&self, vcx: &ViewRead<'_>, row: Row) -> f32 {
        let item = vcx.core.shown().view()[row];
        let it = vcx.core.listing().item(item);
        if !it.is_dir() {
            return 1.0 + (1.0 + it.size as f64 / tm::SIZE_STEP).log2() as f32;
        }
        // Not counted yet (or not countable): one unit.
        self.folder_count(vcx, item).map_or(1.0, |n| 1.0 + tm::FOLDER_UNITS * (1.0 + n as f32).log2())
    }

    /// Brings the skyline up to date before a frame (`frame` holds the geometry of this paint without the scroll
    /// and the height scale). Returns whether something keeps moving (another frame is needed).
    pub(super) fn sync(&mut self, vcx: &mut ViewMut<'_>, mut frame: Frame) -> bool {
        // The orientation decides which offset is the one along the axis; a turned view keeps its place.
        let turned = self.frame.orientation != frame.orientation && self.scale.scaled_for.is_some();
        let offset = self.offset(&vcx.read());
        self.frame = Frame { zero: self.frame.zero, unit: self.frame.unit, ..frame };
        if turned {
            vcx.core.viewport_mut().scroll_mut().offset = v2(0.0, 0.0);
            self.set_offset(vcx, offset);
        }
        self.scan(vcx);
        let shown = self.unit(&vcx.read());
        let key = ItemsKey {
            view: vcx.core.view_stamp(),
            content: vcx.core.content().version(),
            date: self.source(&vcx.read()),
        };
        if self.towers.items_built != Some(key) {
            self.towers.items_built = Some(key);
            let mut times = std::mem::take(&mut self.towers.times);
            let mut classes = std::mem::take(&mut self.towers.classes);
            times.clear();
            times.extend(vcx.core.shown().view().iter().map(|&i| self.time(&vcx.read(), i)));
            classes.clear();
            classes.extend(vcx.core.shown().view().iter().map(|&i| self.class(&vcx.read(), i)));
            self.towers.sorted.clear();
            self.towers.sorted.extend(times.iter().filter_map(|t| t.time()));
            self.towers.sorted.sort_unstable();
            let undated = self.towers.sorted.len() < times.len();
            self.scale.fitting = model::fitting(&self.towers.sorted);
            let shapes = self.scale.fitting.iter().map(|&u| (u, model::shape(&self.towers.sorted, undated, u)));
            self.scale.shapes = shapes.collect();
            self.scale.automatic = self.pick_automatic();
            (self.towers.times, self.towers.classes) = (times, classes);
            self.towers.built_unit = None;
        }
        // The folder's own unit where it fits the items (no calendar math per frame).
        let saved = super::LOOK.get(vcx.status().look).unit;
        let unit = saved.filter(|u| self.scale.fitting.contains(u)).unwrap_or(self.scale.automatic);
        self.scale.unit = unit;
        if self.towers.built_unit != Some(unit) {
            self.towers.built_unit = Some(unit);
            self.sky.build(&self.towers.times, &self.towers.classes, unit);
            self.towers.placed = self.towers.placed.next();
            if let Some(order) = self.towers.order.rebuild((self.towers.placed, vcx.core.view_stamp())) {
                order.by_pos.set(self.sky.rows().iter().map(|&row| vcx.core.shown().view()[row]));
                order.item_pos.clear();
                order.item_pos.resize(vcx.core.listing().len(), None);
                for (pos, &item) in order.by_pos.iter() {
                    order.item_pos[item] = Some(pos);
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
        let travel = self.setup(vcx, unit).or_else(|| self.pending_travel()).or(turned.then_some(Travel::NewUnit));
        let moving = self.step(vcx) | self.glide_step(vcx);
        if self.scale.fitted && self.motion.zoom.is_none() {
            // Spread over the view, also when it grows or shrinks or more items stream in.
            self.scale.pitch = self.fit_pitch(unit);
        }
        self.sky.place(self.scale.pitch);
        let picture = tm::DETAIL_THUMB_SIZES[tm::DETAIL_THUMB_SIZES.len() - 1] + 2.0 * tm::DETAIL_PAD;
        let room = Room { bar: self.sky.bar(), sky: frame.sky, shape: frame.segment_shape(), picture };
        frame.unit = self.sky.fit(room);
        let landing = self.scale.pending_anchor.map(|anchor| anchor.at);
        if let Some(Anchor { when, at }) = self.scale.pending_anchor.take()
            && let Some(i) = self.sky.tower_near_time(when)
        {
            // The new unit lands with the anchor's tower where the anchor was.
            let u = self.sky[i].u + self.sky.bar() / 2.0;
            let offset = frame.start() + self.lead() + u - at;
            self.set_offset(vcx, offset);
        }
        let content = self.sky.length() + 2.0 * tm::LANE_PAD;
        let area = frame.area;
        let mut size = area.size();
        frame.lane().set(&mut size, content);
        vcx.core.viewport_mut().scroll_mut().update(size, area.size());
        let lead = self.lead();
        self.frame = Frame { zero: frame.start() + lead - self.offset(&vcx.read()), ..frame };
        let moving = self.follow(vcx) | moving;
        if let Some(travel) = travel {
            self.travel(vcx, travel, landing);
        }
        vcx.core.viewport_mut().set_layout(Layout::plain_grid(v2(1.0, 1.0), 1));
        vcx.core.viewport_mut().scroll_mut().to_item = None;
        if self.unit(&vcx.read()) != shown {
            vcx.notify(); // the status bar names the unit
        }
        moving
    }

    /// Sets the view up for a new folder (or the view coming in) or a new unit. Returns the time travel to start.
    fn setup(&mut self, vcx: &mut ViewMut<'_>, unit: model::TimeUnit) -> Option<Travel> {
        match &self.scale.scaled_for {
            Some(s) if s.folder == vcx.core.folder() && s.unit == unit => None,
            Some(s) if s.folder == vcx.core.folder() && vcx.is_loading() => {
                // The unit that fits changes while the items stream in: nothing to travel to.
                self.scale.scaled_for = Some(ScaledFor { folder: vcx.core.folder().to_path_buf(), unit });
                None
            }
            Some(s) if s.folder == vcx.core.folder() => {
                self.scale.scaled_for = Some(ScaledFor { folder: vcx.core.folder().to_path_buf(), unit });
                (self.motion.zoom, self.motion.glide) = (None, None);
                // Reached by zooming: the skyline keeps its length; else it is spread over the view.
                match self.scale.pending_pitch.take() {
                    Some(pitch) => (self.scale.pitch, self.scale.fitted) = (pitch, false),
                    None => self.scale.fitted = true,
                }
                // Only a unit the user asked for travels; one that fits better after a change in the folder
                // comes in quietly.
                std::mem::take(&mut self.scale.unit_requested).then_some(Travel::NewUnit)
            }
            _ => {
                self.scale.scaled_for = Some(ScaledFor { folder: vcx.core.folder().to_path_buf(), unit });
                (self.motion.zoom, self.motion.glide) = (None, None);
                (self.scale.fitted, self.scale.pending_pitch, self.scale.unit_requested) = (true, None, false);
                self.scale.pending_anchor = None;
                self.motion.followed = None;
                // A new folder opens at its newest items unless an item is to be shown.
                if vcx.core.sel().cursor().is_none() {
                    self.set_offset(vcx, f32::MAX);
                }
                Some(Travel::NewFolder)
            }
        }
    }

    /// Moves a running zoom on: the pitch, and the offset that keeps its anchor in place.
    fn step(&mut self, vcx: &mut ViewMut<'_>) -> bool {
        let Some(z) = self.motion.zoom else { return false };
        let (pitch, done) = z.at(filemar_ui_base::anim::now());
        self.scale.pitch = pitch;
        self.sky.place(pitch);
        if done {
            self.motion.zoom = None;
        }
        let start = self.frame.start();
        let lead = self.lead();
        self.set_offset(vcx, start + lead + self.sky.lane_of(z.anchor) - z.at);
        !done
    }

    /// Scrolls the cursor item's column into view when the cursor moved (keys, a selection made elsewhere), gliding
    /// where it is far. Returns whether a glide started (another frame is needed).
    fn follow(&mut self, vcx: &mut ViewMut<'_>) -> bool {
        // A refresh that renumbers the items finds the followed file again by its name.
        match self.motion.followed.as_mut().map(|r| vcx.core.resolve_named(r)) {
            // Removed: not a move of the cursor.
            Some(None) => {
                self.follows_cursor(vcx.core);
                return false;
            }
            followed if followed.flatten() == vcx.core.sel().cursor() => return false,
            _ => self.follows_cursor(vcx.core),
        }
        let Some(pos) = vcx.core.sel().cursor().and_then(|item| self.pos_of(&vcx.read(), item)) else { return false };
        let glide = self.show_segment(vcx, pos);
        // A jump shows in this frame already.
        let (lead, offset) = (self.lead(), self.offset(&vcx.read()));
        let f = &mut self.frame;
        f.zero = f.start() + lead - offset;
        glide
    }
}
