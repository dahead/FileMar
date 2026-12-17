use crate::color::{Hsl, Rgb8};
use gpui::{Pixels, Point, Size, point, px, size};

/// Rings of cells around the white middle of the hexagon (6 rings: 127 cells).
const RINGS: i32 = 6;
/// Distance from a cell's middle to its corners.
const CELL_RADIUS: f32 = 10.5;
/// The grays below the hexagon between white and black.
const GRAYS: u8 = 13;
const GRAY_RADIUS: f32 = 8.0;
const END_RADIUS: f32 = 13.0;
/// Space between the hexagon and the row of grays.
const GRAY_GAP: f32 = 16.0;

/// One six-sided field of the standard page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swatch {
    /// Middle, from the top left corner of the page's drawing.
    pub center: Point<Pixels>,
    /// Distance from the middle to the corners (pointed top and bottom).
    pub radius: Pixels,
    pub color: Rgb8,
}

impl Swatch {
    /// The six corners, clockwise from the top.
    pub fn corners(&self, radius: Pixels) -> [Point<Pixels>; 6] {
        std::array::from_fn(|index| {
            let angle = (-90.0 + 60.0 * index as f32).to_radians();
            point(
                self.center.x + radius * angle.cos(),
                self.center.y + radius * angle.sin(),
            )
        })
    }
}

/// The standard page: a hexagon of colors and a row of grays from white to black below it.
pub struct Honeycomb {
    cells: Vec<Swatch>,
    size: Size<Pixels>,
}

impl Honeycomb {
    pub fn new() -> Self {
        let width = 3f32.sqrt();
        let middle = point(
            width * CELL_RADIUS * (RINGS as f32 + 0.5),
            CELL_RADIUS * (1.5 * RINGS as f32 + 1.0),
        );
        let mut cells = Vec::new();
        for row in -RINGS..=RINGS {
            for column in -RINGS..=RINGS {
                let ring = column.abs().max(row.abs()).max((column + row).abs());
                if ring > RINGS {
                    continue;
                }
                let offset = point(
                    width * CELL_RADIUS * (column as f32 + row as f32 / 2.0),
                    1.5 * CELL_RADIUS * row as f32,
                );
                cells.push(Swatch {
                    center: point(px(middle.x + offset.x), px(middle.y + offset.y)),
                    radius: px(CELL_RADIUS),
                    color: hexagon_color(ring, offset),
                });
            }
        }
        let gray_y = middle.y * 2.0 + GRAY_GAP + END_RADIUS;
        let gray_step = width * GRAY_RADIUS;
        // Half a gray's width between the grays and the white and black ends.
        let row_width = 2.0 * width * END_RADIUS + f32::from(GRAYS + 1) * gray_step;
        let start = (middle.x * 2.0 - row_width) / 2.0;
        let end = |x: f32, color| Swatch {
            center: point(px(x), px(gray_y)),
            radius: px(END_RADIUS),
            color,
        };
        cells.push(end(start + width * END_RADIUS / 2.0, Rgb8::WHITE));
        let first_gray = start + width * END_RADIUS + gray_step;
        for index in 1..=GRAYS {
            let level = 255 - (u32::from(index) * 255 / (u32::from(GRAYS) + 1)) as u8;
            let x = first_gray + gray_step * f32::from(index - 1);
            cells.push(Swatch {
                center: point(px(x), px(gray_y)),
                radius: px(GRAY_RADIUS),
                color: Rgb8::new(level, level, level),
            });
        }
        cells.push(end(
            start + row_width - width * END_RADIUS / 2.0,
            Rgb8::BLACK,
        ));
        Self {
            cells,
            size: size(px(middle.x * 2.0), px(gray_y + END_RADIUS)),
        }
    }

    pub fn cells(&self) -> &[Swatch] {
        &self.cells
    }

    /// Room the page's drawing takes.
    pub fn size(&self) -> Size<Pixels> {
        self.size
    }

    /// The cell under `position` (from the drawing's top left corner).
    pub fn cell_at(&self, position: Point<Pixels>) -> Option<&Swatch> {
        self.cells
            .iter()
            .map(|cell| {
                let delta = cell.center - position;
                let distance = (f32::from(delta.x).powi(2) + f32::from(delta.y).powi(2)).sqrt();
                (cell, distance / f32::from(cell.radius))
            })
            .filter(|(_, reach)| *reach <= 0.95)
            .min_by(|(_, left), (_, right)| left.total_cmp(right))
            .map(|(cell, _)| cell)
    }

    /// The cell showing `color`, if one does.
    pub fn cell_of(&self, color: Rgb8) -> Option<&Swatch> {
        self.cells.iter().find(|cell| cell.color == color)
    }
}

impl Default for Honeycomb {
    fn default() -> Self {
        Self::new()
    }
}

/// The color of a cell of the hexagon `ring` rings out from the white middle in the direction `offset`: the hue goes
/// around (blue at the top, red to the right, yellow at the bottom, cyan to the left), the outer rings are darker.
fn hexagon_color(ring: i32, offset: Point<f32>) -> Rgb8 {
    if ring == 0 {
        return Rgb8::WHITE;
    }
    let angle = offset.y.atan2(offset.x).to_degrees();
    let lightness = 1.0 - ring as f32 / RINGS as f32 * 0.72;
    Hsl {
        hue: (330.0 + angle).rem_euclid(360.0),
        saturation: 1.0,
        lightness,
    }
    .to_rgb()
}
