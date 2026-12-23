//! The papers in the room ([`Papers`]) with what is printed on each ([`Content`]), and the pictures they are painted
//! into, which are kept while the same papers are there ([`Sheets`]).

use crate::print::Print;
use crate::room::Thing;
use filemar_ui_base::geom::V2;
use gpui::space::{Object, Sheet};
use gpui::{px, size};
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

/// A paper's picture.
pub(crate) struct Content {
    pub(crate) print: Print,
    /// The width of the paper in meters.
    pub(crate) width: f32,
}

/// Papers as they are placed in the room.
#[derive(Default)]
pub(crate) struct Papers {
    /// Another one for every change.
    pub(crate) revision: u64,
    pub(crate) parts: Vec<(Object, Thing)>,
    pub(crate) contents: Vec<(Sheet, Rc<Content>)>,
}

pub(crate) struct Sheets<K>(HashMap<K, Sheet>);

impl<K> Default for Sheets<K> {
    fn default() -> Sheets<K> {
        Sheets(HashMap::new())
    }
}

impl<K: Eq + Hash> Sheets<K> {
    /// The picture of the paper `key` of `area` meters, with `density` pixels per meter on a screen with `scale` pixels
    /// per point. The same one while its size stays.
    pub(crate) fn of(&mut self, key: K, area: V2, density: f32, scale: f32) -> Option<Sheet> {
        let wanted = area * (density / scale);
        let wanted = size(px(wanted.x), px(wanted.y));
        if let Some(kept) = self.0.get(&key).filter(|sheet| sheet.size() == wanted) {
            return Some(*kept);
        }
        let sheet = Sheet::new(wanted).ok()?;
        self.0.insert(key, sheet);
        Some(sheet)
    }

    /// Lets go of the pictures that are not among `contents`.
    pub(crate) fn keep(&mut self, contents: &[(Sheet, Rc<Content>)]) {
        self.0.retain(|_, sheet| contents.iter().any(|(used, _)| used.id() == sheet.id()));
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}
