//! Breadcrumbs of the address bar: one button per folder of the path and a chevron behind each that opens the
//! picker with its subfolders. When the path does not fit, the leading folders move into a "…" menu. The crumbs of
//! a folder are built once (labels measured once) and kept until the folder changes.

use filemar_fs::path::Place;
use filemar_fs::search::SavedSearch;
use filemar_ui_base::place_label::PlaceLabel as _;
use filemar_ui_base::theme::metrics as m;

pub(crate) const CRUMB_PAD: f32 = 6.0;
pub(crate) const OVERFLOW_WIDTH: f32 = 26.0;

pub(crate) struct Crumb {
    pub(crate) place: Place,
    pub(crate) label: String,
    /// Label width (points).
    pub(crate) width: f32,
}

impl Crumb {
    /// Width of the crumb with its padding and chevron.
    pub(crate) fn full_width(&self) -> f32 {
        self.width + 2.0 * CRUMB_PAD + m::CRUMB_CHEVRON
    }

    /// A file drag can drop into the crumb's folder (not into a virtual place or an archive).
    pub(crate) fn takes_drops(&self) -> bool {
        self.place.takes_items()
    }
}

#[derive(Default)]
pub(crate) struct Crumbs {
    of: Option<Place>,
    list: Vec<Crumb>,
    /// How many leading crumbs the path before had too: they stay while the others come into view.
    kept: usize,
    /// The crumbs of the path before that this one does not have.
    gone: Vec<Crumb>,
}

impl Crumbs {
    /// The crumbs, the root first.
    pub(crate) fn list(&self) -> &[Crumb] {
        &self.list
    }

    /// Whether crumb `index` came with the last change of the path.
    pub(crate) fn is_new(&self, index: usize) -> bool {
        index >= self.kept
    }

    /// The crumbs the last change of the path took away, which stood behind those that stayed.
    pub(crate) fn gone(&self) -> &[Crumb] {
        &self.gone
    }

    /// Builds the crumbs of `place` (unless they are built already; a saved search's name from `saved`); `measure`
    /// gives a label's width. Like Explorer, a folder's path starts at "This PC" (its chevron lists the drives), a
    /// share at its server's share list, a server's folder at the server; the virtual places stand alone.
    pub(crate) fn rebuild(&mut self, place: &Place, saved: &[SavedSearch], measure: &mut dyn FnMut(&str) -> f32) {
        // A saved search keeps its place when it is renamed: its crumb follows the name.
        let same_label = || self.list.last().is_some_and(|c| c.label == place.label(saved));
        if self.of.as_ref() == Some(place) && same_label() {
            return;
        }
        self.of = Some(place.clone());
        let mut chain: Vec<Place> = std::iter::successors(Some(place.clone()), |p| p.parent(true)).collect();
        chain.reverse();
        let list: Vec<Crumb> = chain
            .into_iter()
            .map(|place| {
                let label = place.label(saved).into_owned();
                Crumb { width: measure(&label), label, place }
            })
            .collect();
        let stays = |(old, new): &(&Crumb, &Crumb)| old.place == new.place && old.label == new.label;
        self.kept = self.list.iter().zip(&list).take_while(stays).count();
        self.gone = std::mem::replace(&mut self.list, list).split_off(self.kept);
    }

    /// Index of the first crumb shown in `width`: the ones before it go into the overflow menu; the last crumb is
    /// always shown.
    pub(crate) fn first_shown(&self, width: f32) -> usize {
        let mut used = 0.0;
        let mut first = self.list.len();
        while first > 0 {
            let w = self.list[first - 1].full_width();
            let room = width - if first > 1 { OVERFLOW_WIDTH } else { 0.0 };
            if used + w > room && first < self.list.len() {
                break;
            }
            used += w;
            first -= 1;
        }
        first
    }
}
