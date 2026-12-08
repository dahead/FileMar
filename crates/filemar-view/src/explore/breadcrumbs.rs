//! The shown folder's path as breadcrumbs in a view's status bar: every folder from the top down, a click goes
//! there.

use super::plate::Plate;
use crate::view_cx::ViewRead;
use crate::view_parts::place_name;
use filemar_fs::path::Place;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};

/// What stands between two breadcrumbs.
pub const SEPARATOR: &str = " › ";
/// The most folders of a path that are shown.
const MAX_DEPTH: usize = 64;

/// The breadcrumbs as last painted: where each one is and the folder it stands for.
#[derive(Default)]
pub struct Breadcrumbs {
    crumbs: Vec<(Rect, Place)>,
}

impl Breadcrumbs {
    /// The places from the top down to `place`.
    pub fn chain(place: &Place) -> Vec<Place> {
        let mut out = vec![place.clone()];
        while out.len() < MAX_DEPTH {
            let Some(parent) = out.last().and_then(|p| p.parent(true)) else { break };
            out.push(parent);
        }
        out.reverse();
        out
    }

    /// How many folders lie above `place`.
    pub fn depth(place: &Place) -> usize {
        Self::chain(place).len().saturating_sub(1)
    }

    /// Paints the shown folder's path into `bar` from the left with `pad` before it, in the text colors of `look`;
    /// the front folders are dropped when the path does not fit before `right`. Returns where the path ends.
    pub fn paint(&mut self, vcx: &ViewRead<'_>, pt: &mut Painter, bar: Rect, right: f32, pad: f32, look: Plate) -> f32 {
        let y = bar.center().y;
        let chain = vcx.core.place().map(Self::chain).unwrap_or_default();
        let names: Vec<String> = chain.iter().map(|p| place_name(p, vcx.host(), pt.cx).into_owned()).collect();
        let sep_w = f32::from(pt.shape(SEPARATOR, Size::Body, look.dim).width());
        let widths: Vec<f32> = names.iter().map(|n| f32::from(pt.shape(n, Size::Body, look.text).width())).collect();
        let room = right - bar.left() - 2.0 * pad;
        let mut first = 0;
        while first + 1 < names.len()
            && widths[first..].iter().sum::<f32>() + sep_w * (names.len() - first) as f32 > room
        {
            first += 1;
        }
        self.crumbs.clear();
        let mut x = bar.left() + pad;
        if first > 0 {
            x += pt.text(v2(x, y), Align::Left, "…", Size::Body, look.dim);
        }
        for (k, (name, place)) in names.iter().zip(chain).enumerate().skip(first) {
            if k > first || first > 0 {
                x += pt.text(v2(x, y), Align::Left, SEPARATOR, Size::Body, look.dim);
            }
            let w = pt.text(v2(x, y), Align::Left, name, Size::Body, look.text);
            let hit = Rect::from_min_max(v2(x, bar.top()), v2(x + w, bar.bottom()));
            self.crumbs.push((hit, place));
            x += w;
        }
        x
    }

    /// The folder of the breadcrumb at `p`.
    pub fn hit(&self, p: V2) -> Option<&Place> {
        self.crumbs.iter().find(|(r, _)| r.contains(p)).map(|(_, place)| place)
    }
}
