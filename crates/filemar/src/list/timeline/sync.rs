//! The timeline before each frame: the items' times and classes when they changed, the towers when the items or
//! the unit changed, the weights when a folder scan arrived, the pitch of a running zoom, the setup of a new
//! folder or unit (with its time travel), the lit windows, the places of the towers and the cursor item followed into
//! view (gliding where it is far).

use super::super::FileList;
use super::super::geom::v2;
use super::super::layout::Layout;
use super::Frame;
use crate::theme::timeline as tm;
use filemar_core::listing::sort::SortKey;
use filemar_core::scape::class::FileClass;
use filemar_core::timeline;
use gpui::Context;

impl FileList {
    /// The time the timeline shows for `item`: the sorted date column's, else the modified time (also where the
    /// file system records no creation time).
    pub(super) fn timeline_time(&self, item: usize) -> i64 {
        let it = self.core.listing.item(item);
        let t = match self.timeline_source() {
            SortKey::Created => it.created,
            SortKey::Accessed => self.core.listing.accessed(item),
            SortKey::Changed => self.core.listing.changed(item),
            _ => it.modified,
        };
        if t > 0 { t } else { it.modified }
    }

    /// The class rank of `item`: folders at the bottom, then the file classes.
    fn timeline_class(&self, item: usize) -> u8 {
        if self.core.listing.item(item).is_dir() {
            return tm::FOLDER_RANK;
        }
        let class = FileClass::of(self.core.listing.ext(item));
        FileClass::ALL.iter().position(|&c| c == class).map_or(FileClass::ALL.len() as u8, |i| i as u8 + 1)
    }

    /// The weight of the item in row `row` (units of height), growing with the logarithm of a file's size or a
    /// folder's entry count, so a gigabyte stands clearly above a kilobyte without hiding the small ones.
    fn timeline_weight(&self, row: u32) -> f32 {
        let item = self.core.view[row as usize];
        let it = self.core.listing.item(item as usize);
        if !it.is_dir() {
            return 1.0 + (1.0 + it.size as f64 / tm::SIZE_STEP).log2() as f32;
        }
        // Not counted yet (or not countable): one unit.
        self.timeline_folder_count(item).map_or(1.0, |n| 1.0 + tm::FOLDER_UNITS * (1.0 + n as f32).log2())
    }

    /// Brings the skyline up to date before a frame (`frame` holds the geometry of this paint without the scroll
    /// and the height scale). Returns whether something keeps moving (another frame is needed).
    pub(super) fn timeline_sync(&mut self, mut frame: Frame, cx: &mut Context<Self>) -> bool {
        // The orientation decides which offset is the one along the axis; a turned view keeps its place.
        let turned = self.views.timeline.frame.vertical != frame.vertical && self.views.timeline.scaled_for.is_some();
        let offset = self.timeline_offset();
        self.views.timeline.frame =
            Frame { zero: self.views.timeline.frame.zero, unit: self.views.timeline.frame.unit, ..frame };
        if turned {
            self.core.scroll.offset = v2(0.0, 0.0);
            self.set_timeline_offset(offset);
        }
        self.timeline_scan();
        let shown = self.timeline_unit();
        let key =
            (self.core.view_version, self.core.load_generation, self.core.content_version, self.timeline_source());
        if self.views.timeline.items_built != Some(key) {
            self.views.timeline.items_built = Some(key);
            let mut times = std::mem::take(&mut self.views.timeline.times);
            let mut classes = std::mem::take(&mut self.views.timeline.classes);
            times.clear();
            times.extend(self.core.view.iter().map(|&i| self.timeline_time(i as usize)));
            classes.clear();
            classes.extend(self.core.view.iter().map(|&i| self.timeline_class(i as usize)));
            let tl = &mut *self.views.timeline;
            tl.sorted.clear();
            tl.sorted.extend_from_slice(&times);
            tl.sorted.sort_unstable();
            tl.span = (tl.sorted.first().copied().unwrap_or(0), tl.sorted.last().copied().unwrap_or(0));
            tl.fitting = timeline::fitting(tl.span.0, tl.span.1);
            let shapes = tl.fitting.iter().map(|&u| (u, timeline::shape(&tl.sorted, u)));
            tl.shapes = shapes.collect();
            tl.automatic = tl.pick_automatic();
            (tl.times, tl.classes) = (times, classes);
            tl.built_unit = None;
        }
        // The folder's own unit where it fits the items (no calendar math per frame).
        let tl = &*self.views.timeline;
        let unit = self.look.timeline_unit.filter(|u| tl.fitting.contains(u)).unwrap_or(tl.automatic);
        self.views.timeline.unit = unit;
        if self.views.timeline.built_unit != Some(unit) {
            let tl = &mut *self.views.timeline;
            tl.built_unit = Some(unit);
            tl.sky.build(&tl.times, &tl.classes, unit);
            tl.by_pos.clear();
            tl.by_pos.extend(tl.sky.order.iter().map(|&row| self.core.view[row as usize]));
            tl.item_pos.clear();
            tl.item_pos.resize(self.core.listing.len(), u32::MAX);
            for (pos, &item) in tl.by_pos.iter().enumerate() {
                tl.item_pos[item as usize] = pos as u32;
            }
            tl.weighed = None;
            tl.placed += 1;
            tl.hovered = None;
        }
        if self.views.timeline.weighed != Some(self.views.timeline.scans) {
            self.views.timeline.weighed = Some(self.views.timeline.scans);
            let mut sky = std::mem::take(&mut self.views.timeline.sky);
            sky.weigh(|row| self.timeline_weight(row));
            self.views.timeline.sky = sky;
        }
        self.timeline_recent();
        let travel = self.timeline_setup(unit).or_else(|| self.timeline_pending_travel()).or(turned.then_some(false));
        let moving = self.timeline_step() | self.timeline_glide_step();
        let tl = &mut *self.views.timeline;
        if tl.fitted && tl.zoom.is_none() {
            // Spread over the view, also when it grows or shrinks or more items stream in.
            tl.pitch = tl.fit_pitch(unit);
        }
        tl.sky.place(tl.pitch, tl.pitch * tm::JUMP_SHARE);
        frame.unit = (frame.sky / tl.sky.reference.max(1.0)).min(tm::UNIT_MAX);
        let landing = tl.pending_anchor.map(|(_, at)| at);
        if let Some((t, at)) = tl.pending_anchor.take()
            && let Some(i) = tl.sky.tower_near_time(t)
        {
            // The new unit lands with the anchor's tower where the anchor was.
            let u = tl.sky.towers[i].u + tl.bar() / 2.0;
            let offset = frame.start() + tl.lead() + u - at;
            self.set_timeline_offset(offset);
        }
        let content = self.views.timeline.sky.length() + 2.0 * tm::LANE_PAD;
        let area = frame.area;
        let size = if frame.vertical { v2(area.width(), content) } else { v2(content, area.height()) };
        self.core.scroll.update(size, area.size());
        let lead = self.views.timeline.lead();
        self.views.timeline.frame = Frame { zero: frame.start() + lead - self.timeline_offset(), ..frame };
        let moving = self.timeline_follow(cx) | moving;
        if let Some(new_folder) = travel {
            self.timeline_travel(new_folder, landing, cx);
        }
        self.core.layout = Layout::Grid { cell: v2(1.0, 1.0), cols: 1 };
        self.core.scroll.to_item = None;
        if self.timeline_unit() != shown {
            cx.notify(); // the status bar names the unit
        }
        moving
    }

    /// Sets the view up for a new folder (or the view coming in) or a new unit. Returns the time travel to start:
    /// `Some(true)` for a new folder (with the full flash), `Some(false)` for a new unit.
    fn timeline_setup(&mut self, unit: timeline::TimeUnit) -> Option<bool> {
        match &self.views.timeline.scaled_for {
            Some((folder, u)) if *folder == self.core.folder && *u == unit => None,
            Some((folder, _)) if *folder == self.core.folder && self.is_loading() => {
                // The unit that fits changes while the items stream in: nothing to travel to.
                self.views.timeline.scaled_for = Some((self.core.folder.clone(), unit));
                None
            }
            Some((folder, _)) if *folder == self.core.folder => {
                let tl = &mut *self.views.timeline;
                tl.scaled_for = Some((self.core.folder.clone(), unit));
                (tl.zoom, tl.glide) = (None, None);
                // Reached by zooming: the skyline keeps its length; else it is spread over the view.
                match tl.pending_pitch.take() {
                    Some(pitch) => (tl.pitch, tl.fitted) = (pitch, false),
                    None => tl.fitted = true,
                }
                // Only a unit the user asked for travels; one that fits better after a change in the folder
                // comes in quietly.
                std::mem::take(&mut tl.unit_requested).then_some(false)
            }
            _ => {
                let tl = &mut *self.views.timeline;
                tl.scaled_for = Some((self.core.folder.clone(), unit));
                (tl.zoom, tl.glide) = (None, None);
                (tl.fitted, tl.pending_pitch, tl.unit_requested) = (true, None, false);
                tl.pending_anchor = None;
                tl.followed = None;
                // A new folder opens at its newest items unless an item is to be shown.
                if self.core.sel.cursor.is_none() {
                    self.set_timeline_offset(f32::MAX);
                }
                Some(true)
            }
        }
    }

    /// Moves a running zoom on: the pitch, and the offset that keeps its anchor in place.
    fn timeline_step(&mut self) -> bool {
        let Some(z) = self.views.timeline.zoom else { return false };
        let (pitch, done) = z.at(crate::anim::now());
        self.views.timeline.pitch = pitch;
        if done {
            self.views.timeline.zoom = None;
        }
        let start = self.views.timeline.frame.start();
        let lead = self.views.timeline.lead();
        self.set_timeline_offset(start + lead + z.anchor * pitch - z.at);
        !done
    }

    /// Scrolls the cursor item's tower into view when the cursor moved (keys, a selection made elsewhere), gliding
    /// where it is far. Returns whether a glide started (another frame is needed).
    fn timeline_follow(&mut self, cx: &gpui::App) -> bool {
        if self.core.sel.cursor == self.views.timeline.followed {
            return false;
        }
        self.views.timeline.followed = self.core.sel.cursor;
        let Some(pos) = self.core.sel.cursor.and_then(|item| self.timeline_pos_of(item)) else { return false };
        let Some(i) = self.views.timeline.sky.tower_of(pos) else { return false };
        let glide = self.timeline_show_tower(i, cx);
        // A jump shows in this frame already.
        let (lead, offset) = (self.views.timeline.lead(), self.timeline_offset());
        let f = &mut self.views.timeline.frame;
        f.zero = f.start() + lead - offset;
        glide
    }
}
