//! The timeline's spotlight: while Alt is held over a segment, every item of the same kind (the same extension, or
//! every folder) lights up across the skyline; while type-ahead collects text, every name starting with it does.
//! The rest fades towards the sky, so the matches stand out at a glance. The matches are found once per kind or
//! text and build of the towers (one pass); a frame only looks them up. The light comes and goes in a short fade
//! (none with reduced motion), and the type-ahead light goes out when type-ahead forgets its text.

use super::super::{FileList, ListEvent};
use super::Hit;
use super::Timeline;
use crate::anim::Anim;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use crate::theme::mix;
use crate::theme::timeline::{self as tm, SkyColors};
use filemar_core::settings::ViewMode;
use gpui::{Context, Rgba};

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
pub(super) struct Light(pub(crate) f32);

impl Light {
    /// The color of a segment that is lit (`lit`) or not, `sky` the sky behind it.
    pub(super) fn tint(self, color: Rgba, lit: bool, c: &SkyColors, sky: Rgba) -> Rgba {
        match (self.0 > 0.0, lit) {
            (false, _) => color,
            (true, true) => mix(color, c.flash, tm::SPOT_LIGHT * self.0),
            (true, false) => mix(color, sky, tm::SPOT_DIM * self.0),
        }
    }
}

impl Timeline {
    /// The spotlight before a frame: what lights up now (`alt`: Alt is held), and its strength. Returns whether it
    /// still fades (another frame is needed).
    pub(super) fn spot(&mut self, vcx: &mut ViewMut<'_>, alt: bool, cx: &mut Context<FileList>) -> bool {
        let now = crate::anim::now();
        let duration = crate::anim::duration(tm::SPOT_FADE, Shared::get(cx).settings());
        let placed = self.towers.placed;
        let hovered = match self.hover.hovered().and_then(Hit::segment) {
            Some(pos) if alt => self.order(&vcx.read()).and_then(|o| o.by_pos.get(pos).copied()),
            _ => None,
        };
        let key = match (hovered, vcx.type_ahead()) {
            (Some(item), _) => {
                let folder = vcx.core.listing().item(item).is_dir();
                let ext = if folder { String::new() } else { vcx.core.listing().ext(item).to_lowercase() };
                Some(SpotKey::Kind { folder, ext, placed })
            }
            (None, Some(text)) => Some(SpotKey::Typed { text: text.to_owned(), placed }),
            (None, None) => None,
        };
        let spot = &mut self.spot;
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
                if self.spot.key.as_ref() != Some(&key) {
                    self.find_spot(vcx, &key);
                    self.spot.key = Some(key);
                }
                self.spot.light.set(1.0, now, duration);
            }
            None => {
                // The matches stay while the light fades out.
                self.spot.light.set(0.0, now, duration);
            }
        }
        self.spot.light.is_moving(now, duration)
    }

    /// Marks the positions the spotlight lights for `key`.
    fn find_spot(&mut self, vcx: &mut ViewMut<'_>, key: &SpotKey) {
        let mut lit = std::mem::take(&mut self.spot.lit);
        lit.clear();
        let by_pos = self.order(&vcx.read()).map_or(&[][..], |o| &o.by_pos[..]);
        let items = by_pos.iter().copied();
        match key {
            SpotKey::Kind { folder: true, .. } => lit.extend(items.map(|i| vcx.core.listing().item(i).is_dir())),
            SpotKey::Kind { ext, .. } => {
                lit.extend(items.map(|i| {
                    !vcx.core.listing().item(i).is_dir() && vcx.core.listing().ext(i).eq_ignore_ascii_case(ext)
                }))
            }
            SpotKey::Typed { text, .. } => {
                lit.extend(items.map(|i| vcx.core.listing().lower(i).starts_with(text.as_str())))
            }
        }
        self.spot.lit = lit;
    }

    /// The spotlight's strength at `now` (0: off).
    pub(super) fn light(&self, vcx: &ViewRead<'_>, now: f64, duration: f32) -> Light {
        let spot = &self.spot;
        if spot.key.is_none() || self.order(vcx).is_none_or(|o| spot.lit.len() != o.by_pos.len()) {
            return Light(0.0);
        }
        Light(spot.light.get(now, duration))
    }

    /// Whether the spotlight lights position `pos`.
    pub(super) fn lit(&self, pos: usize) -> bool {
        self.spot.lit.get(pos).copied().unwrap_or(false)
    }

    /// Alt is held (`alt`) or not: a frame where that changes what the spotlight shows.
    pub(super) fn alt(&mut self, vcx: &mut ViewMut<'_>, alt: bool, cx: &mut Context<FileList>) {
        if (vcx.core.mode() == ViewMode::Timeline) && alt != self.spot.alt {
            self.spot.alt = alt;
            cx.notify();
        }
    }
}
