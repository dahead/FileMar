//! The timeline's spotlight: while Alt is held over a segment, every item of the same kind (the same extension, or
//! every folder) lights up across the skyline; while type-ahead collects text, every name starting with it does.
//! The rest fades towards the sky, so the matches stand out at a glance. The matches are found once per kind or
//! text and build of the towers (one pass); a frame only looks them up. The light comes and goes in a short fade
//! (none with reduced motion), and the type-ahead light goes out when type-ahead forgets its text.

use super::super::{FileList, ListEvent};
use super::Hit;
use crate::anim::Anim;
use crate::shared::Shared;
use crate::theme::mix;
use crate::theme::timeline::{self as tm, SkyColors};
use gpui::{Context, ModifiersChangedEvent, Rgba, Window};

/// What lights up.
#[derive(Clone, PartialEq, Eq)]
enum SpotKey {
    /// Items of one kind: folders, or files with this extension (lowercase).
    Kind { folder: bool, ext: String, placed: u64 },
    /// Names starting with the typed text (lowercase).
    Typed { text: String, placed: u64 },
}

#[derive(Default)]
pub(super) struct Spot {
    /// Lit, by position in the skyline's order, and what for.
    lit: Vec<bool>,
    key: Option<SpotKey>,
    light: Anim,
    /// Alt was down at the last paint, and the window was told it was used (not pressed alone for the menu bar).
    alt: bool,
    alt_used: bool,
}

/// How the spotlight changes a segment's color: its strength now (0: off).
#[derive(Clone, Copy)]
pub(super) struct Light(pub f32);

impl Light {
    /// The color of a segment that is lit (`lit`) or not, `sky` the sky behind it.
    pub fn tint(self, color: Rgba, lit: bool, c: &SkyColors, sky: Rgba) -> Rgba {
        match (self.0 > 0.0, lit) {
            (false, _) => color,
            (true, true) => mix(color, c.flash, tm::SPOT_LIGHT * self.0),
            (true, false) => mix(color, sky, tm::SPOT_DIM * self.0),
        }
    }
}

impl FileList {
    /// The spotlight before a frame: what lights up now (`alt`: Alt is held), and its strength. Returns whether it
    /// still fades (another frame is needed).
    pub(super) fn timeline_spot(&mut self, alt: bool, cx: &mut Context<Self>) -> bool {
        let now = crate::anim::now();
        let duration = crate::anim::duration(tm::SPOT_FADE, &Shared::get(cx).settings);
        let placed = self.timeline.placed;
        let hovered = match self.timeline.hovered.and_then(Hit::segment) {
            Some(pos) if alt => self.timeline.by_pos.get(pos).copied(),
            _ => None,
        };
        let key = match (hovered, self.type_ahead.active()) {
            (Some(item), _) => {
                let folder = self.listing.item(item as usize).is_dir();
                let ext = if folder { String::new() } else { self.listing.ext(item as usize).to_lowercase() };
                Some(SpotKey::Kind { folder, ext, placed })
            }
            (None, Some(text)) => Some(SpotKey::Typed { text: text.to_owned(), placed }),
            (None, None) => None,
        };
        let spot = &mut self.timeline.spot;
        spot.alt = alt;
        if !alt {
            spot.alt_used = false;
        }
        let kind = matches!(key, Some(SpotKey::Kind { .. }));
        if kind && !spot.alt_used {
            // Alt released after this is no Alt alone: the menu bar keeps out of it.
            spot.alt_used = true;
            cx.emit(ListEvent::AltUsed);
        }
        match key {
            Some(key) => {
                if self.timeline.spot.key.as_ref() != Some(&key) {
                    self.timeline_find_spot(&key);
                    self.timeline.spot.key = Some(key);
                }
                self.timeline.spot.light.set(1.0, now, duration);
            }
            None => {
                // The matches stay while the light fades out.
                self.timeline.spot.light.set(0.0, now, duration);
            }
        }
        self.timeline.spot.light.is_moving(now, duration)
    }

    /// Marks the positions the spotlight lights for `key`.
    fn timeline_find_spot(&mut self, key: &SpotKey) {
        let mut lit = std::mem::take(&mut self.timeline.spot.lit);
        lit.clear();
        let items = self.timeline.by_pos.iter().map(|&i| i as usize);
        match key {
            SpotKey::Kind { folder: true, .. } => lit.extend(items.map(|i| self.listing.item(i).is_dir())),
            SpotKey::Kind { ext, .. } => lit
                .extend(items.map(|i| !self.listing.item(i).is_dir() && self.listing.ext(i).eq_ignore_ascii_case(ext))),
            SpotKey::Typed { text, .. } => lit.extend(items.map(|i| self.listing.lower(i).starts_with(text.as_str()))),
        }
        self.timeline.spot.lit = lit;
    }

    /// The spotlight's strength at `now` (0: off).
    pub(super) fn timeline_light(&self, now: f64, duration: f32) -> Light {
        let spot = &self.timeline.spot;
        if spot.key.is_none() || spot.lit.len() != self.timeline.by_pos.len() {
            return Light(0.0);
        }
        Light(spot.light.get(now, duration))
    }

    /// Whether the spotlight lights position `pos`.
    pub(super) fn timeline_lit(&self, pos: usize) -> bool {
        self.timeline.spot.lit.get(pos).copied().unwrap_or(false)
    }

    /// Alt went down or up while the list has the focus: the spotlight follows (also over an unfocused list, by the
    /// next pointer move).
    pub(in crate::list) fn timeline_modifiers(
        &mut self,
        e: &ModifiersChangedEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.timeline_alt(e.modifiers.alt, cx);
    }

    /// Alt is held (`alt`) or not: a frame where that changes what the spotlight shows.
    pub(super) fn timeline_alt(&mut self, alt: bool, cx: &mut Context<Self>) {
        if self.is_timeline() && alt != self.timeline.spot.alt {
            self.timeline.spot.alt = alt;
            cx.notify();
        }
    }
}
