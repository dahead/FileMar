//! The desk pad of the project on the desk ([`DeskPad`]): its edge has the project's color, and on the front edge stands
//! the name. Files let go over the desk are clipped to that project.

use crate::badge::Badge;
use crate::board::{block, placed_paper};
use crate::desk::TABLE;
use crate::papers::{Content, Papers, Sheets};
use crate::print::{Ink, Print, Side};
use crate::room::Thing;
use filemar_ui_base::color::RgbaExt as _;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::space::glam::{Affine3A, Quat, Vec3};
use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;

/// Where the pad's model lies on the table: its middle, and how wide and deep it is.
const MIDDLE: V2 = v2(0.02, 0.7);
const SIZE: V2 = v2(0.8, 0.36);
/// How far the edge stands out on the sides and at the back, and at the front, where the name stands.
const EDGE: f32 = 0.012;
const FRONT: f32 = 0.036;
/// The cardboard whose edge is seen around the pad.
const BOARD: V2 = v2(SIZE.x + 2.0 * EDGE, SIZE.y + EDGE + FRONT);
/// How thick it is, and how far its printed side lies over it: together clearly lower than the pad, which lies on it.
const THICK: f32 = 0.002;
const APART: f32 = 0.0004;
/// Pixels of its picture per meter.
const DENSITY: f32 = 1800.0;

/// All the look of the pad depends on.
#[derive(Clone, Debug, PartialEq)]
struct Look {
    badge: Badge,
    scale: f32,
}

#[derive(Default)]
pub(crate) struct DeskPad {
    look: Option<Look>,
    sheets: Sheets<()>,
    papers: Papers,
}

impl DeskPad {
    /// The edge of the pad for what is known by `badge`, on a screen with `scale` pixels per point.
    pub(crate) fn lay(&mut self, badge: Badge, scale: f32) -> &Papers {
        let look = Look { badge, scale };
        if self.look.as_ref() != Some(&look) {
            self.papers = self.edge(&look);
            self.look = Some(look);
        }
        &self.papers
    }

    fn edge(&mut self, look: &Look) -> Papers {
        const ROUGHNESS: f32 = 0.8;
        let mut papers = Papers { revision: self.papers.revision + 1, ..Papers::default() };
        let middle = Vec3::new(MIDDLE.x, TABLE, MIDDLE.y + (FRONT - EDGE) / 2.0);
        let size = Vec3::new(BOARD.x, THICK, BOARD.y);
        papers.parts.push((block(middle + Vec3::Y * THICK / 2.0, size, look.badge.color, ROUGHNESS), Thing::Table));
        if let Some(sheet) = self.sheets.of((), BOARD, DENSITY, look.scale) {
            let turn = Quat::from_rotation_x(-FRAC_PI_2);
            let lying = Affine3A::from_rotation_translation(turn, middle + Vec3::Y * (THICK + APART));
            papers.parts.push((placed_paper(sheet, BOARD, lying), Thing::Table));
            papers.contents.push((sheet, Rc::new(Content { print: print(&look.badge), width: BOARD.x })));
        }
        papers
    }
}

/// The color of the project, with its name on the front edge.
fn print(badge: &Badge) -> Print {
    let mut print = Print::default();
    print.fill(Rect::from_min_size(V2::ZERO, BOARD), badge.color);
    let ink = Ink::strong(FRONT * 0.66, badge.color.text_on());
    let at = v2(BOARD.x / 2.0, BOARD.y - FRONT * 0.28);
    print.words(badge.name.clone(), at, Side::Middle, ink, SIZE.x);
    print
}
