//! Line icons of the command bar, drawn with the painter (like the navigation buttons) so they follow the theme's
//! text color and stay sharp at every scale. Every glyph fits a 16 × 16 point box around its center.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glyph {
    New,
    Cut,
    Copy,
    Paste,
    Rename,
    Delete,
    Sort,
    View,
    Filter,
    Star,
    Eye,
    Terminal,
    Gear,
    /// The small arrow of a drop-down button.
    Chevron,
}

const W: f32 = 1.3;

pub fn paint(painter: &Painter, c: Pos2, glyph: Glyph, color: Color32, filled: bool) {
    let stroke = Stroke::new(W, color);
    let line = |a: Pos2, b: Pos2| {
        painter.line_segment([a, b], stroke);
    };
    let rect = |r: Rect, radius: f32| {
        painter.rect_stroke(r, radius, stroke, egui::StrokeKind::Middle);
    };
    match glyph {
        Glyph::New => {
            // A sheet with a folded corner, open at the lower right where the plus sits.
            let r = Rect::from_center_size(c + vec2(-1.5, -0.5), vec2(10.0, 13.0));
            painter.add(Shape::line(
                vec![
                    r.right_bottom() - vec2(0.0, 5.0),
                    r.right_top() + vec2(0.0, 3.0),
                    r.right_top() - vec2(3.0, 0.0),
                    r.left_top(),
                    r.left_bottom(),
                    r.right_bottom() - vec2(5.0, 0.0),
                ],
                stroke,
            ));
            let p = c + vec2(4.5, 4.5);
            line(p + vec2(-3.0, 0.0), p + vec2(3.0, 0.0));
            line(p + vec2(0.0, -3.0), p + vec2(0.0, 3.0));
        }
        Glyph::Cut => {
            painter.circle_stroke(c + vec2(-3.5, 4.5), 2.3, stroke);
            painter.circle_stroke(c + vec2(3.5, 4.5), 2.3, stroke);
            line(c + vec2(-2.2, 2.6), c + vec2(3.5, -6.5));
            line(c + vec2(2.2, 2.6), c + vec2(-3.5, -6.5));
        }
        Glyph::Copy => {
            rect(Rect::from_min_size(c + vec2(-2.5, -6.0), vec2(9.0, 10.5)), 1.5);
            painter.add(Shape::line(
                vec![
                    c + vec2(-3.0, -3.5),
                    c + vec2(-6.0, -3.5),
                    c + vec2(-6.0, 6.5),
                    c + vec2(3.5, 6.5),
                    c + vec2(3.5, 4.5),
                ],
                stroke,
            ));
        }
        Glyph::Paste => {
            rect(Rect::from_center_size(c + vec2(0.0, 1.0), vec2(11.0, 12.0)), 1.5);
            painter.rect_filled(Rect::from_center_size(c + vec2(0.0, -5.0), vec2(5.0, 3.0)), 1.0, color);
            line(c + vec2(-2.5, 1.5), c + vec2(2.5, 1.5));
            line(c + vec2(-2.5, 4.0), c + vec2(2.5, 4.0));
        }
        Glyph::Rename => {
            rect(Rect::from_center_size(c + vec2(-1.5, 0.0), vec2(11.0, 8.0)), 1.5);
            line(c + vec2(5.5, -6.5), c + vec2(5.5, 6.5));
            line(c + vec2(3.5, -6.5), c + vec2(7.5, -6.5));
            line(c + vec2(3.5, 6.5), c + vec2(7.5, 6.5));
            line(c + vec2(-4.5, 0.0), c + vec2(1.5, 0.0));
        }
        Glyph::Delete => {
            line(c + vec2(-6.0, -4.0), c + vec2(6.0, -4.0));
            painter.add(Shape::line(
                vec![c + vec2(-2.0, -4.0), c + vec2(-2.0, -6.5), c + vec2(2.0, -6.5), c + vec2(2.0, -4.0)],
                stroke,
            ));
            painter.add(Shape::line(
                vec![c + vec2(-4.5, -4.0), c + vec2(-3.7, 6.5), c + vec2(3.7, 6.5), c + vec2(4.5, -4.0)],
                stroke,
            ));
            line(c + vec2(-1.2, -1.5), c + vec2(-1.0, 4.0));
            line(c + vec2(1.2, -1.5), c + vec2(1.0, 4.0));
        }
        Glyph::Sort => {
            for (x, up) in [(-3.0, true), (3.0, false)] {
                let (from, to) = if up { (6.0, -6.0) } else { (-6.0, 6.0) };
                line(c + vec2(x, from), c + vec2(x, to));
                let d = if up { 3.0 } else { -3.0 };
                line(c + vec2(x, to), c + vec2(x - 3.0, to + d));
                line(c + vec2(x, to), c + vec2(x + 3.0, to + d));
            }
        }
        Glyph::View => {
            for (dx, dy) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] {
                rect(Rect::from_center_size(c + vec2(dx, dy), vec2(5.0, 5.0)), 1.0);
            }
        }
        Glyph::Filter => {
            let points = vec![
                c + vec2(-6.5, -5.5),
                c + vec2(6.5, -5.5),
                c + vec2(1.5, 0.5),
                c + vec2(1.5, 5.5),
                c + vec2(-1.5, 6.5),
                c + vec2(-1.5, 0.5),
            ];
            painter.add(Shape::closed_line(points, stroke));
        }
        Glyph::Star => {
            let points: Vec<Pos2> = (0..10)
                .map(|i| {
                    let r = if i % 2 == 0 { 7.0 } else { 3.0 };
                    let a = -TAU / 4.0 + i as f32 * TAU / 10.0;
                    c + vec2(a.cos() * r, a.sin() * r + 0.5)
                })
                .collect();
            if filled {
                painter.add(Shape::convex_polygon(points.clone(), color, Stroke::NONE));
                // The star is concave: fill the center as well.
                painter.circle_filled(c + vec2(0.0, 0.5), 3.2, color);
            }
            painter.add(Shape::closed_line(points, stroke));
        }
        Glyph::Eye => {
            let upper: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let t = i as f32 / 12.0;
                    pos2(c.x - 7.0 + 14.0 * t, c.y - (t * std::f32::consts::PI).sin() * 4.5)
                })
                .collect();
            let lower: Vec<Pos2> = upper.iter().map(|p| pos2(p.x, 2.0 * c.y - p.y)).collect();
            painter.add(Shape::line(upper, stroke));
            painter.add(Shape::line(lower, stroke));
            if filled {
                painter.circle_filled(c, 2.4, color);
            } else {
                painter.circle_stroke(c, 2.2, stroke);
            }
        }
        Glyph::Terminal => {
            rect(Rect::from_center_size(c, vec2(15.0, 12.0)), 2.0);
            painter.add(Shape::line(vec![c + vec2(-4.5, -2.5), c + vec2(-1.5, 0.0), c + vec2(-4.5, 2.5)], stroke));
            line(c + vec2(0.5, 3.0), c + vec2(4.5, 3.0));
        }
        Glyph::Gear => {
            painter.circle_stroke(c, 4.6, stroke);
            painter.circle_stroke(c, 1.8, stroke);
            for i in 0..8 {
                let a = i as f32 * TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                painter.line_segment([c + d * 4.6, c + d * 7.0], Stroke::new(2.2, color));
            }
        }
        Glyph::Chevron => {
            line(c + vec2(-3.0, -1.5), c + vec2(0.0, 1.5));
            line(c + vec2(0.0, 1.5), c + vec2(3.0, -1.5));
        }
    }
}
