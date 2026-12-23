//! The level rearranging itself: when the list's order, its direction or its files change, the symbols fly from where
//! they stood to their new places in a low arc, one shortly after the other, and new platforms grow out of their
//! middle. Items are told by their names, as a refresh numbers them anew. A folder just entered, another part of a
//! level and one still loading stand there at once, as everything does with reduced motion.

use crate::model::{Level, Platform, Spot};
use filemar_fs::listing::ItemIx;
use filemar_view::view_cx::ViewRead;
use std::collections::{HashMap, HashSet};

/// How long a symbol flies, how much later each next one starts and the latest at most (seconds), and how high its
/// arc rises (tiles).
const FLIGHT: f64 = 0.6;
const STAGGER: f64 = 0.004;
const STAGGER_MAX: f64 = 0.35;
const ARC: f32 = 1.6;
/// How long a platform grows (seconds).
const GROWTH: f64 = 0.35;

/// An item's name, by its hash in the listing.
type NameKey = u64;

/// A symbol's flight to the place it has now: where it comes from and when it leaves there.
#[derive(Clone, Copy)]
struct Flight {
    from: Spot,
    start: f64,
}

/// How a level comes to stand after it was laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Settling {
    /// Everything is in its place at once.
    AtOnce,
    /// The symbols fly there and new platforms grow.
    Moving,
}

/// Where everything stood in the last level, what flies and grows in this one, and the time of this frame.
#[derive(Default)]
pub(crate) struct Flights {
    stood: HashMap<NameKey, Spot>,
    /// The platforms of the last level, by their first files.
    decks: HashSet<NameKey>,
    flying: HashMap<NameKey, Flight>,
    /// When each growing platform started to.
    growing: HashMap<NameKey, f64>,
    now: f64,
}

impl Flights {
    /// Follows `level`, just laid out: what stands somewhere else than before sets out (`Settling::Moving`).
    pub(crate) fn settle(&mut self, vcx: &ViewRead<'_>, level: &Level, settling: Settling) {
        let now = filemar_ui_base::anim::now();
        let key = |item: ItemIx| vcx.core.content().name_key(item);
        let before = std::mem::take(&mut self.stood);
        let old_decks = std::mem::take(&mut self.decks);
        self.stood = level.targets().map(|t| (key(t.item), t.spot)).collect();
        self.decks = level.platforms.iter().filter(|p| p.floats()).map(|p| key(p.first)).collect();
        let was_flying = std::mem::take(&mut self.flying);
        match settling {
            Settling::AtOnce => self.growing.clear(),
            Settling::Moving => {
                for (k, t) in level.targets().enumerate() {
                    let name = key(t.item);
                    let Some(&stood) = before.get(&name) else { continue };
                    let from = was_flying.get(&name).map_or(stood, |f| f.at(stood, now));
                    if from != t.spot {
                        let start = now + (k as f64 * STAGGER).min(STAGGER_MAX);
                        self.flying.insert(name, Flight { from, start });
                    }
                }
                self.growing.retain(|name, _| self.decks.contains(name));
                let new = self.decks.difference(&old_decks);
                self.growing.extend(new.map(|&name| (name, now)));
            }
        }
        self.now = now;
    }

    /// Moves on to the frame at `now`; returns whether anything still flies or grows.
    pub(crate) fn tick(&mut self, now: f64) -> bool {
        self.now = now;
        self.flying.retain(|_, f| now - f.start < FLIGHT);
        self.growing.retain(|_, start| now - *start < GROWTH);
        !self.flying.is_empty() || !self.growing.is_empty()
    }

    /// Where the symbol of `item`, whose place is `place`, is in this frame.
    pub(crate) fn shown(&self, vcx: &ViewRead<'_>, item: ItemIx, place: Spot) -> Spot {
        self.flight(vcx, item).map_or(place, |f| f.at(place, self.now))
    }

    /// Whether the symbol of `item` is on its way.
    pub(crate) fn flies(&self, vcx: &ViewRead<'_>, item: ItemIx) -> bool {
        self.flight(vcx, item).is_some()
    }

    /// How much of `platform` has grown (0 to 1).
    pub(crate) fn grown(&self, vcx: &ViewRead<'_>, platform: &Platform) -> f32 {
        if self.growing.is_empty() {
            return 1.0;
        }
        let start = self.growing.get(&vcx.core.content().name_key(platform.first));
        // Fast at first, slowing down.
        start.map_or(1.0, |start| 1.0 - (1.0 - ((self.now - start) / GROWTH).clamp(0.0, 1.0) as f32).powi(3))
    }

    fn flight(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<Flight> {
        // Most of the time nothing flies: no name is hashed then.
        if self.flying.is_empty() {
            return None;
        }
        self.flying.get(&vcx.core.content().name_key(item)).copied()
    }
}

impl Flight {
    /// Where it is at `now` on its way to `to`.
    fn at(self, to: Spot, now: f64) -> Spot {
        let k = ((now - self.start) / FLIGHT).clamp(0.0, 1.0) as f32;
        let on_line = self.from.towards(to, k * k * (3.0 - 2.0 * k));
        Spot { y: on_line.y - (k * std::f32::consts::PI).sin() * ARC, ..on_line }
    }
}
