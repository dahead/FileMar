//! Line icons of the settings pages in the page list, drawn with the pen like the command bar's glyphs, so they
//! follow the theme's text color.

use super::page::Page;
use crate::toolbar::glyphs::{self, Glyph};
use crate::widgets::pen::{self, Pen};
use filemar_ui_base::theme::metrics as m;
use gpui::{Hsla, IntoElement};
use std::f32::consts::TAU;

/// The icon of `page` in `color`.
pub(super) fn page_icon(page: Page, color: impl Into<Hsla>) -> impl IntoElement {
    pen::icon(m::SETTINGS_NAV_ICON, color, move |p| paint(p, page))
}

fn paint(p: &mut Pen, page: Page) {
    match page {
        Page::General => glyphs::paint(p, Glyph::Gear, false),
        Page::Appearance => {
            // A circle half filled: light and dark.
            p.circle(0.0, 0.0, 6.5);
            let half: Vec<(f32, f32)> = (0..=12)
                .map(|i| {
                    let a = -TAU / 4.0 + i as f32 * TAU / 24.0;
                    (a.cos() * 6.5, a.sin() * 6.5)
                })
                .collect();
            p.fill(&half);
        }
        Page::Files => {
            p.outline(&[(-7.0, -5.5), (-2.5, -5.5), (-0.5, -3.5), (7.0, -3.5), (7.0, 6.0), (-7.0, 6.0)]);
            p.line((-7.0, -1.0), (7.0, -1.0));
        }
        Page::View => glyphs::paint(p, Glyph::View, false),
        Page::SpecialViews => {
            // A cube: the front square and the back square's visible edges.
            p.rect(-1.5, 1.5, 10.0, 10.0);
            p.polyline(&[(-6.5, -3.5), (-3.5, -6.5), (6.5, -6.5), (6.5, 3.5), (3.5, 6.5)]);
            p.line((3.5, -3.5), (6.5, -6.5));
        }
        Page::Navigation => glyphs::paint(p, Glyph::NavPane, false),
        Page::Cloud => {
            // A cloud: a flat base and two bumps.
            p.line((-7.0, 4.0), (7.0, 4.0));
            p.circle(-3.0, 1.0, 3.0);
            p.circle(2.0, -0.5, 4.5);
        }
        Page::Windows => {
            // A window whose title bar holds a tab.
            p.rect(0.0, 0.0, 15.0, 12.0);
            p.line((-7.5, -2.5), (7.5, -2.5));
            p.fill_rect(-3.5, -4.25, 5.0, 3.5);
        }
        Page::Commands => p.outline(&[(1.5, -7.0), (-5.0, 1.0), (-0.5, 1.0), (-1.5, 7.0), (5.0, -1.0), (0.5, -1.0)]),
        Page::Shell => glyphs::paint(p, Glyph::Terminal, false),
        Page::Shortcuts => {
            p.rect(0.0, 0.0, 15.0, 10.0);
            for y in [-2.0, 0.5] {
                for x in [-4.5, -1.5, 1.5, 4.5] {
                    p.fill_rect(x, y, 1.4, 1.4);
                }
            }
            p.line((-3.0, 3.0), (3.0, 3.0));
        }
        Page::Updates => {
            // A circling arrow: a circle open at the top, its head at the left end pointing on clockwise.
            let arc: Vec<(f32, f32)> = (0..=10)
                .map(|i| {
                    let a = -TAU / 4.0 + TAU / 12.0 + i as f32 * TAU * 0.8 / 10.0;
                    (a.cos() * 6.0, a.sin() * 6.0)
                })
                .collect();
            p.polyline(&arc);
            p.polyline(&[(-3.8, -1.3), (-3.3, -5.1), (-7.2, -5.0)]);
        }
        Page::Expert => {
            // Three sliders with their knobs.
            for (y, x) in [(-5.0, 2.5), (0.0, -3.0), (5.0, 1.0)] {
                p.line((-7.0, y), (7.0, y));
                p.fill_circle(x, y, 1.8);
            }
        }
        Page::Settings => {
            // A tray with one arrow going in and one coming out.
            p.polyline(&[(-7.0, 1.0), (-7.0, 6.0), (7.0, 6.0), (7.0, 1.0)]);
            p.line((-3.0, -7.0), (-3.0, 2.5));
            p.polyline(&[(-5.5, 0.0), (-3.0, 2.5), (-0.5, 0.0)]);
            p.line((3.0, 2.5), (3.0, -7.0));
            p.polyline(&[(0.5, -4.5), (3.0, -7.0), (5.5, -4.5)]);
        }
        Page::About => {
            p.circle(0.0, 0.0, 7.0);
            p.line((0.0, -1.0), (0.0, 4.0));
            p.fill_circle(0.0, -3.5, 0.9);
        }
    }
}
