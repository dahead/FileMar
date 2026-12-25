//! The palettes a look has made from the themes' colors. Palettes are handed out as `&'static`, so each combination of
//! colors and look is made once and kept; there are few of them.

use super::Look;
use crate::theme::Palette;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;

/// By the theme's colors and the look with its settings.
pub(super) struct Made<L>(RefCell<HashMap<(usize, L), &'static Palette>>);

impl<L: Look + Copy + Eq + Hash + 'static> Made<L> {
    pub(super) fn new() -> Self {
        Made(RefCell::new(HashMap::new()))
    }

    /// `colors` drawn in `look`, toned by `tone` when they are made.
    pub(super) fn palette(
        &self,
        look: L,
        colors: &'static Palette,
        tone: impl FnOnce(&Palette) -> Palette,
    ) -> &'static Palette {
        let key = (std::ptr::from_ref(colors).addr(), look);
        self.0.borrow_mut().entry(key).or_insert_with(|| {
            let look: &'static L = Box::leak(Box::new(look));
            Box::leak(Box::new(Palette { look, ..tone(colors) }))
        })
    }
}
