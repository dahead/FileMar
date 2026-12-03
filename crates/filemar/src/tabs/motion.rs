//! The tab bar's animation: every chip, tab and split handle has a slot keyed by what it stands for (`BarItemKey`),
//! whose position and width glide towards the frame's targets, so tabs slide instead of jumping. A slot without an
//! item in a frame goes, unless it belongs to a dragged tab.

use super::geometry::{BarItemKey, Item};
use filemar_ui_base::anim::Anim;
use std::collections::HashMap;

struct Slot {
    x: Anim,
    w: Anim,
    frame: u64,
}

#[derive(Default)]
pub(crate) struct Motion {
    slots: HashMap<BarItemKey, Slot>,
    frame: u64,
    /// The first frame places everything at once; later items grow from zero width.
    initialized: bool,
    /// Some slot is still moving: the window asks for another frame.
    animating: bool,
}

impl Motion {
    /// Moves every item towards its target: `items` hold the targets and get the animated values. Slots of keys
    /// without an item go, unless `keep` holds on to them.
    pub(crate) fn animate(&mut self, items: &mut [Item], now: f64, dur: f32, keep: impl Fn(BarItemKey) -> bool) {
        self.frame += 1;
        let frame = self.frame;
        let first = !self.initialized;
        self.initialized = true;
        let mut moving = false;
        for item in items {
            let slot = self.slots.entry(item.key).or_insert_with(|| Slot {
                x: Anim::new(item.x),
                w: Anim::new(if first { item.w } else { 0.0 }),
                frame,
            });
            slot.frame = frame;
            slot.x.set(item.x, now, dur);
            slot.w.set(item.w, now, dur);
            item.x = slot.x.get(now, dur);
            item.w = slot.w.get(now, dur);
            moving |= slot.x.is_moving(now, dur) || slot.w.is_moving(now, dur);
        }
        self.slots.retain(|&key, s| s.frame == frame || keep(key));
        self.animating = moving;
    }

    /// Puts slot `key` at `x` (and width `w`) at once: it follows the dragged ghost.
    pub(crate) fn snap(&mut self, key: BarItemKey, x: f32, w: Option<f32>) {
        if let Some(slot) = self.slots.get_mut(&key) {
            slot.x.snap(x);
            if let Some(w) = w {
                slot.w.snap(w);
            }
        }
    }

    pub(crate) fn animating(&self) -> bool {
        self.animating
    }
}
