//! The timeline's spotlight: while Alt is held over a segment, every item of the same kind (the same extension, or
//! every folder) lights up across the skyline; while type-ahead collects text, every name starting with it does.
//! The rest fades towards the sky, so the matches stand out at a glance. The matches are found once per kind or
//! text and build of the towers (one pass); a frame only looks them up. The light comes and goes in a short fade
//! (none with reduced motion), and the type-ahead light goes out when type-ahead forgets its text.

use super::Hit;
use super::Timeline;
use super::TowersBuild;
use crate::model::{PosVec, SkyPos};
use crate::theme::{self as tm, SkyColors};
use filemar_fs::listing::FileType;
use filemar_ui_base::anim::Anim;
use filemar_ui_base::theme::mix;
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ViewMut, ViewRead};
use gpui::App;
use gpui::Rgba;

/// What lights up.
#[derive(Clone, PartialEq, Eq)]
enum SpotKey {
    /// Items of one type: folders, or files with one extension (or none).
    Kind { ty: FileType, placed: TowersBuild },
    /// Names starting with the typed text (lowercase).
    Typed { text: String, placed: TowersBuild },
}

#[derive(Default)]
pub(super) struct Spot {
    /// Lit, by position in the skyline's order, and what for.
    lit: PosVec<bool>,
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
    pub(super) fn spot(&mut self, vcx: &mut ViewMut<'_>, alt: bool, cx: &mut App) -> bool {
        let now = filemar_ui_base::anim::now();
        let duration = filemar_ui_base::anim::duration(tm::SPOT_FADE, vcx.host().settings(cx));
        let placed = self.towers.placed;
        let hovered = match self.hover.hovered().and_then(Hit::segment) {
            Some(pos) if alt => self.order(&vcx.read()).and_then(|o| o.by_pos.get(pos).copied()),
            _ => None,
        };
        let key = match (hovered, vcx.status().type_ahead) {
            (Some(item), _) => Some(SpotKey::Kind { ty: vcx.core.listing().file_type(item), placed }),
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
            vcx.emit(ViewEvent::AltUsed);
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
        let mut lit = self.spot.lit.take();
        lit.clear();
        let by_pos = self.order(&vcx.read()).map_or(&[][..], |o| o.by_pos.as_slice());
        let items = by_pos.iter().copied();
        match key {
            SpotKey::Kind { ty: FileType::Folder, .. } => {
                lit.extend(items.map(|i| vcx.core.listing().item(i).is_dir()))
            }
            SpotKey::Kind { ty: FileType::File(ext), .. } => lit.extend(items.map(|i| {
                let l = vcx.core.listing();
                !l.item(i).is_dir() && l.ext(i) == ext.as_ref()
            })),
            SpotKey::Typed { text, .. } => {
                lit.extend(items.map(|i| vcx.core.listing().lower(i).starts_with(text.as_str())))
            }
        }
        self.spot.lit = PosVec::from_vec(lit);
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
    pub(super) fn lit(&self, pos: SkyPos) -> bool {
        self.spot.lit.get(pos).copied().unwrap_or(false)
    }

    /// Alt is held (`alt`) or not: a frame where that changes what the spotlight shows.
    pub(super) fn alt(&mut self, vcx: &mut ViewMut<'_>, alt: bool) {
        if (vcx.core.mode() == crate::MODE) && alt != self.spot.alt {
            self.spot.alt = alt;
            vcx.notify();
        }
    }
}
