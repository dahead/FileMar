//! Line icons of the command bar, drawn with [`Pen`] so they follow the theme's text color and stay sharp at every
//! scale. Every glyph fits a 16 × 16 point box around its center.

use crate::widgets::pen::{self, Pen};
use filemar_ui_base::theme::look::{ArrowForm, DropMark};
use gpui::{Hsla, IntoElement};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Glyph {
    New,
    Cut,
    Copy,
    Paste,
    Rename,
    Delete,
    Sort,
    /// Two group headers, each with its rows (Group by).
    Group,
    View,
    /// A plus and a minus (a zoom step in and out), and a square between them (back to the standard size).
    ZoomIn,
    ZoomOut,
    ZoomReset,
    /// A magnifier with a plus over a minus in its lens (the collapsed zoom group).
    Zoom,
    Filter,
    Star,
    /// A floppy disk (save the folder's view); `SaveChanged` adds a dot for a saved view the list no longer shows.
    Save,
    SaveChanged,
    Eye,
    Terminal,
    Gear,
    /// A window with the navigation pane (left column) marked.
    NavPane,
    /// A window with the preview pane (right column) marked.
    PreviewPane,
    /// A window with the command bar (top row) marked.
    CommandBar,
    /// The small arrow of a drop-down button.
    Chevron,
    /// Two small triangles, up and down (a drop-down in the Aqua look).
    UpDown,
    /// One small triangle (a drop-down in the Windows 8 look).
    DownTriangle,
    /// Two small triangles of whole pixels (a pop-up button in the Mac OS 8 look).
    UpDownTriangles,
    /// Arrows up and down (previous / next difference).
    ArrowUp,
    ArrowDown,
    /// Arrows right and left (copy the differences to the other list).
    ArrowRight,
    ArrowLeft,
    /// An open tray holding two sheets (the shelf).
    Shelf,
    /// A pushpin (pin the shelf as a panel; `filled` while pinned).
    Pin,
    /// A picture with a second frame behind it (thumbnails made ahead; `filled`: the picture's sun, while on).
    ThumbnailsAhead,
}

impl From<ArrowForm> for Glyph {
    fn from(form: ArrowForm) -> Glyph {
        match form {
            ArrowForm::Lines => Glyph::Chevron,
            ArrowForm::Solid => Glyph::DownTriangle,
        }
    }
}

/// The glyph as a 16 × 16 element (`filled`: the "on" state of star and eye).
impl From<DropMark> for Glyph {
    fn from(mark: DropMark) -> Glyph {
        match mark {
            DropMark::Down => Glyph::Chevron,
            DropMark::UpAndDown => Glyph::UpDown,
            DropMark::Triangle => Glyph::DownTriangle,
            DropMark::Triangles => Glyph::UpDownTriangles,
        }
    }
}

pub(crate) fn icon(glyph: Glyph, color: impl Into<Hsla>, filled: bool) -> impl IntoElement {
    pen::icon(16.0, color, move |p| paint(p, glyph, filled))
}

pub(crate) fn paint(p: &mut Pen, glyph: Glyph, filled: bool) {
    match glyph {
        Glyph::New => {
            // A sheet with a folded corner, open at the lower right where the plus sits.
            let (l, t, r, b) = (-6.5, -7.0, 3.5, 6.0);
            p.polyline(&[(r, b - 5.0), (r, t + 3.0), (r - 3.0, t), (l, t), (l, b), (r - 5.0, b)]);
            p.line((1.5, 4.5), (7.5, 4.5));
            p.line((4.5, 1.5), (4.5, 7.5));
        }
        Glyph::Cut => {
            p.circle(-3.5, 4.5, 2.3);
            p.circle(3.5, 4.5, 2.3);
            p.line((-2.2, 2.6), (3.5, -6.5));
            p.line((2.2, 2.6), (-3.5, -6.5));
        }
        Glyph::Copy => {
            p.rect(2.0, -0.75, 9.0, 10.5);
            p.polyline(&[(-3.0, -3.5), (-6.0, -3.5), (-6.0, 6.5), (3.5, 6.5), (3.5, 4.5)]);
        }
        Glyph::Paste => {
            p.rect(0.0, 1.0, 11.0, 12.0);
            p.fill_rect(0.0, -5.0, 5.0, 3.0);
            p.line((-2.5, 1.5), (2.5, 1.5));
            p.line((-2.5, 4.0), (2.5, 4.0));
        }
        Glyph::Rename => {
            p.rect(-1.5, 0.0, 11.0, 8.0);
            p.line((5.5, -6.5), (5.5, 6.5));
            p.line((3.5, -6.5), (7.5, -6.5));
            p.line((3.5, 6.5), (7.5, 6.5));
            p.line((-4.5, 0.0), (1.5, 0.0));
        }
        Glyph::Delete => {
            p.line((-6.0, -4.0), (6.0, -4.0));
            p.polyline(&[(-2.0, -4.0), (-2.0, -6.5), (2.0, -6.5), (2.0, -4.0)]);
            p.polyline(&[(-4.5, -4.0), (-3.7, 6.5), (3.7, 6.5), (4.5, -4.0)]);
            p.line((-1.2, -1.5), (-1.0, 4.0));
            p.line((1.2, -1.5), (1.0, 4.0));
        }
        Glyph::Sort => {
            p.center_on_pixel();
            for (x, up) in [(-3.0, true), (3.0, false)] {
                let (from, to) = if up { (6.0, -6.0) } else { (-6.0, 6.0) };
                p.line((x, from), (x, to));
                let d = if up { 3.0 } else { -3.0 };
                p.line((x, to), (x - 3.0, to + d));
                p.line((x, to), (x + 3.0, to + d));
            }
        }
        Glyph::Group => {
            for top in [-6.0, 1.0] {
                p.fill_rect(-4.5, top, 4.0, 2.0);
                p.line((-1.0, top), (7.0, top));
                p.line((-2.5, top + 3.5), (7.0, top + 3.5));
            }
        }
        Glyph::View => {
            for (dx, dy) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] {
                p.rect(dx, dy, 5.0, 5.0);
            }
        }
        Glyph::ZoomIn => {
            p.line((-5.5, 0.0), (5.5, 0.0));
            p.line((0.0, -5.5), (0.0, 5.5));
        }
        Glyph::ZoomOut => p.line((-5.5, 0.0), (5.5, 0.0)),
        Glyph::ZoomReset => p.rect(0.0, 0.0, 9.0, 9.0),
        Glyph::Zoom => {
            p.circle(-1.5, -1.5, 5.5);
            p.thick_line((2.6, 2.6), (7.0, 7.0), 2.2);
            p.line((-3.5, -3.0), (0.5, -3.0));
            p.line((-1.5, -5.0), (-1.5, -1.0));
            p.line((-3.5, 1.0), (0.5, 1.0));
        }
        Glyph::Filter => p.outline(&[(-6.5, -5.5), (6.5, -5.5), (1.5, 0.5), (1.5, 5.5), (-1.5, 6.5), (-1.5, 0.5)]),
        Glyph::Star => {
            let points: Vec<(f32, f32)> = (0..10)
                .map(|i| {
                    let r = if i % 2 == 0 { 7.0 } else { 3.0 };
                    let a = -TAU / 4.0 + i as f32 * TAU / 10.0;
                    (a.cos() * r, a.sin() * r + 0.5)
                })
                .collect();
            if filled {
                p.fill(&points);
            }
            p.outline(&points);
        }
        Glyph::Save | Glyph::SaveChanged => {
            p.outline(&[(-6.5, -6.5), (3.5, -6.5), (6.5, -3.5), (6.5, 6.5), (-6.5, 6.5)]);
            p.rect(-0.5, -4.25, 6.0, 4.5);
            if filled {
                p.fill_rect(0.0, 3.25, 9.0, 4.5);
            } else {
                p.rect(0.0, 3.25, 9.0, 4.5);
            }
            if glyph == Glyph::SaveChanged {
                p.fill_circle(5.5, -5.5, 2.5);
            }
        }
        Glyph::Eye => {
            let upper: Vec<(f32, f32)> = (0..=12)
                .map(|i| {
                    let t = i as f32 / 12.0;
                    (-7.0 + 14.0 * t, -(t * PI).sin() * 4.5)
                })
                .collect();
            let lower: Vec<(f32, f32)> = upper.iter().map(|&(x, y)| (x, -y)).collect();
            p.polyline(&upper);
            p.polyline(&lower);
            if filled {
                p.fill_circle(0.0, 0.0, 2.4);
            } else {
                p.circle(0.0, 0.0, 2.2);
            }
        }
        Glyph::NavPane | Glyph::PreviewPane | Glyph::CommandBar => {
            // The window, its marked part filled when the pane is shown.
            p.rect(0.0, 0.0, 15.0, 12.0);
            let (line, part) = match glyph {
                Glyph::NavPane => (((-2.5, -6.0), (-2.5, 6.0)), (-5.0, 0.0, 5.0, 12.0)),
                Glyph::PreviewPane => (((2.5, -6.0), (2.5, 6.0)), (5.0, 0.0, 5.0, 12.0)),
                _ => (((-7.5, -2.5), (7.5, -2.5)), (0.0, -4.25, 15.0, 3.5)),
            };
            p.line(line.0, line.1);
            if filled {
                p.fill_rect(part.0, part.1, part.2, part.3);
            }
        }
        Glyph::Terminal => {
            p.rect(0.0, 0.0, 15.0, 12.0);
            p.polyline(&[(-4.5, -2.5), (-1.5, 0.0), (-4.5, 2.5)]);
            p.line((0.5, 3.0), (4.5, 3.0));
        }
        Glyph::Gear => {
            p.circle(0.0, 0.0, 4.6);
            p.circle(0.0, 0.0, 1.8);
            for i in 0..8 {
                let a = i as f32 * TAU / 8.0;
                let (dx, dy) = (a.cos(), a.sin());
                p.thick_line((dx * 4.6, dy * 4.6), (dx * 7.0, dy * 7.0), 2.2);
            }
        }
        Glyph::Chevron => p.polyline(&[(-3.5, -1.75), (0.0, 1.75), (3.5, -1.75)]),
        // Rows of whole pixels, each two narrower: sharp at any place.
        Glyph::DownTriangle => {
            p.center_on_pixel();
            for row in 0..4u8 {
                let row = f32::from(row);
                p.fill_rect(0.0, row - 1.0, 7.0 - 2.0 * row, 1.0);
            }
        }
        Glyph::UpDownTriangles => {
            p.center_on_pixel();
            for row in 0..4u8 {
                let row = f32::from(row);
                p.fill_rect(0.0, -5.0 + row, 1.0 + 2.0 * row, 1.0);
                p.fill_rect(0.0, 5.0 - row, 1.0 + 2.0 * row, 1.0);
            }
        }
        Glyph::UpDown => {
            p.fill(&[(-3.5, -1.5), (0.0, -5.5), (3.5, -1.5)]);
            p.fill(&[(-3.5, 1.5), (0.0, 5.5), (3.5, 1.5)]);
        }
        Glyph::ArrowUp => {
            p.center_on_pixel();
            p.line((0.0, -6.0), (0.0, 6.0));
            p.polyline(&[(-4.5, -1.5), (0.0, -6.0), (4.5, -1.5)]);
        }
        Glyph::ArrowDown => {
            p.center_on_pixel();
            p.line((0.0, -6.0), (0.0, 6.0));
            p.polyline(&[(-4.5, 1.5), (0.0, 6.0), (4.5, 1.5)]);
        }
        Glyph::ArrowRight => {
            p.line((-6.0, 0.0), (6.0, 0.0));
            p.polyline(&[(1.5, -4.5), (6.0, 0.0), (1.5, 4.5)]);
        }
        Glyph::ArrowLeft => {
            p.line((-6.0, 0.0), (6.0, 0.0));
            p.polyline(&[(-1.5, -4.5), (-6.0, 0.0), (-1.5, 4.5)]);
        }
        Glyph::Shelf => {
            // Two sheets standing in a tray with a lip on each side.
            p.polyline(&[(-4.0, 1.0), (-4.0, -6.5), (1.0, -6.5)]);
            p.polyline(&[(-1.0, 1.0), (-1.0, -4.0), (4.0, -4.0), (4.0, 1.0)]);
            p.polyline(&[(-7.5, 0.5), (-6.5, 6.5), (6.5, 6.5), (7.5, 0.5)]);
            p.line((-7.5, 0.5), (-3.0, 0.5));
            p.line((3.0, 0.5), (7.5, 0.5));
            p.polyline(&[(-3.0, 0.5), (-2.0, 3.0), (2.0, 3.0), (3.0, 0.5)]);
        }
        Glyph::Pin => {
            // Head, body with its collar, and the needle, leaning to the lower left.
            let head = [(1.0, -7.0), (7.0, -1.0), (5.5, 0.5), (-0.5, -5.5)];
            if filled {
                p.fill(&head);
            }
            p.outline(&head);
            p.outline(&[(1.8, -3.8), (3.8, -1.8), (0.5, 2.5), (-2.5, 2.5), (-2.5, -0.5)]);
            p.line((-1.5, 1.5), (-6.5, 6.5));
        }
        Glyph::ThumbnailsAhead => {
            // The picture in front, lower left; of the frame behind it only what looks out at the upper right.
            p.rect(-1.5, 1.5, 10.0, 8.0);
            p.polyline(&[(-3.5, -2.5), (-3.5, -5.5), (6.5, -5.5), (6.5, 2.5), (3.5, 2.5)]);
            p.polyline(&[(-5.5, 4.5), (-1.5, 1.0), (1.0, 3.5), (3.0, 2.0)]);
            if filled {
                p.fill_circle(-4.0, -0.3, 1.2);
            } else {
                p.circle(-4.0, -0.3, 1.0);
            }
        }
    }
}
