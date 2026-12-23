//! The picture of the four seasons on the wall ([`SeasonsPicture`]). The one seen outside is marked; a click on another
//! one keeps that outside, and one on the plate below lets the date decide again.

use crate::board::{block, placed_paper};
use crate::dates::today;
use crate::desk::seen_from;
use crate::model::{Furnishing, Season, SeasonChoice};
use crate::papers::{Content, Papers, Sheets};
use crate::print::{Ink, Picture, Print, Side};
use crate::room::{Thing, vignette};
use filemar_i18n::{Choice as _, t};
use filemar_ui_base::color::hex;
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::space::Ray;
use gpui::space::glam::{Affine3A, Vec3};
use gpui::{App, Global, Rgba};
use std::rc::Rc;

/// The sides of a season's painting, and the space between two and around all of them, in meters.
const SIDE: f32 = 0.166;
const GAP: f32 = 0.006;
const MAT: f32 = 0.014;
/// The plate below them.
const PLATE_HEIGHT: f32 = 0.03;
const PAPER: V2 = v2(2.0 * (SIDE + MAT) + GAP, 2.0 * (SIDE + MAT + GAP) + PLATE_HEIGHT);
/// How far from the wall the paper is, and the wood around it.
const FRONT: f32 = 0.01;
const WOOD: f32 = 0.014;
const WOOD_FRONT: f32 = 0.018;
/// Pixels of the picture per meter.
const DENSITY: f32 = 2600.0;

/// The seasons with the column and row they are painted in.
const PLACES: [(Season, f32, f32); 4] =
    [(Season::Winter, 0.0, 0.0), (Season::Spring, 1.0, 0.0), (Season::Autumn, 0.0, 1.0), (Season::Summer, 1.0, 1.0)];

/// The painting of each season, the same in all windows, from the moment a worker has painted them.
#[derive(Clone, Debug, Default, PartialEq)]
struct Paintings(Vec<(Season, Picture)>);

impl Global for Paintings {}

impl Paintings {
    fn painted(cx: &mut App) -> Paintings {
        const PIXELS: usize = (SIDE * DENSITY) as usize;
        if let Some(paintings) = cx.try_global::<Paintings>() {
            return paintings.clone();
        }
        cx.set_global(Paintings::default());
        let paint = || {
            let painter =
                |(season, ..): (Season, f32, f32)| std::thread::spawn(move || (season, vignette(season, PIXELS)));
            let painters = PLACES.map(painter);
            painters.into_iter().filter_map(|painter| painter.join().ok()).collect::<Vec<_>>()
        };
        filemar_ui_base::worker::run_app(cx, "office-seasons", paint, |painted, cx| {
            let painted = painted.into_iter().flatten();
            cx.set_global(Paintings(painted.map(|(season, canvas)| (season, Picture::painted(&canvas))).collect()));
            cx.refresh_windows();
        });
        Paintings::default()
    }

    fn of(&self, season: Season) -> Option<&Picture> {
        self.0.iter().find(|(of, _)| *of == season).map(|(_, picture)| picture)
    }
}

/// All the look of the picture depends on.
#[derive(Clone, Debug, PartialEq)]
struct Look {
    choice: SeasonChoice,
    /// The season outside.
    season: Season,
    paintings: Paintings,
    placement: Affine3A,
    scale: f32,
}

#[derive(Default)]
pub(crate) struct SeasonsPicture {
    look: Option<Look>,
    sheets: Sheets<()>,
    papers: Papers,
}

/// Where on the paper something is chosen.
fn area_of(choice: SeasonChoice) -> Option<Rect> {
    match choice {
        SeasonChoice::Automatic => {
            let corner = v2(MAT, PAPER.y - MAT - PLATE_HEIGHT);
            Some(Rect::from_min_size(corner, v2(PAPER.x - 2.0 * MAT, PLATE_HEIGHT)))
        }
        SeasonChoice::Fixed(season) => {
            let (_, column, row) = PLACES.into_iter().find(|(of, ..)| *of == season)?;
            Some(Rect::from_min_size(v2(MAT, MAT) + v2(column, row) * (SIDE + GAP), v2(SIDE, SIDE)))
        }
    }
}

impl SeasonsPicture {
    /// The picture as it hangs at `placement` while the user has made this `choice`, on a screen with `scale` pixels per
    /// point.
    pub(crate) fn hang(&mut self, placement: Affine3A, choice: SeasonChoice, scale: f32, cx: &mut App) -> &Papers {
        let season = choice.season(today());
        let look = Look { choice, season, paintings: Paintings::painted(cx), placement, scale };
        if self.look.as_ref() != Some(&look) {
            self.papers = self.build(&look);
            self.look = Some(look);
        }
        &self.papers
    }

    fn build(&mut self, look: &Look) -> Papers {
        let mut papers = Papers { revision: self.papers.revision + 1, ..Papers::default() };
        let thing = Thing::Standing(Furnishing::SeasonsPicture);
        papers.parts.extend(wood().map(|part| (part.moved(look.placement), thing.clone())));
        if let Some(sheet) = self.sheets.of((), PAPER, DENSITY, look.scale) {
            let front = look.placement * Affine3A::from_translation(Vec3::Z * FRONT);
            papers.parts.push((placed_paper(sheet, PAPER, front), thing));
            papers.contents.push((sheet, Rc::new(Content { print: print(look), width: PAPER.x })));
        }
        papers
    }

    /// What a click along `sight` chooses on the picture that hangs at `placement`; `None` beside the paintings.
    pub(crate) fn choice_along(&self, sight: Ray, placement: Affine3A) -> Option<SeasonChoice> {
        let ray = seen_from(sight, placement);
        let at = ray.origin + ray.direction * ((FRONT - ray.origin.z) / ray.direction.z);
        let at = v2(at.x + PAPER.x / 2.0, PAPER.y / 2.0 - at.y);
        let is_there = |choice: &SeasonChoice| area_of(*choice).is_some_and(|area| area.contains(at));
        SeasonChoice::ALL.iter().copied().find(is_there)
    }
}

/// The frame around the paper.
fn wood() -> [gpui::space::Object; 4] {
    const COLOR: Rgba = hex(0x6A4428);
    const ROUGHNESS: f32 = 0.5;
    let across = Vec3::new(PAPER.x + 2.0 * WOOD, WOOD, WOOD_FRONT);
    let upright = Vec3::new(WOOD, PAPER.y, WOOD_FRONT);
    let (aside, up, out) = ((PAPER.x + WOOD) / 2.0, (PAPER.y + WOOD) / 2.0, WOOD_FRONT / 2.0);
    let part = |x: f32, y: f32, size: Vec3| block(Vec3::new(x, y, out), size, COLOR, ROUGHNESS);
    [part(0.0, up, across), part(0.0, -up, across), part(aside, 0.0, upright), part(-aside, 0.0, upright)]
}

fn print(look: &Look) -> Print {
    const WHITE: Rgba = hex(0xF7F5EF);
    const EMPTY: Rgba = hex(0xD8DEE2);
    const MARK: Rgba = hex(0xE0452B);
    const INK: Rgba = hex(0x4A4A4C);
    const EDGE: Rgba = hex(0xB9B4A6);
    /// Over the seasons that are not outside.
    const PALE: Rgba = Rgba { a: 0.35, ..WHITE };
    const MARK_WIDTH: f32 = 0.0075;
    const LETTERS: f32 = 0.016;
    let mut print = Print::default();
    print.fill(Rect::from_min_size(V2::ZERO, PAPER), WHITE);
    for choice in SeasonChoice::ALL {
        let Some(area) = area_of(*choice) else { continue };
        match choice {
            SeasonChoice::Fixed(season) => {
                match look.paintings.of(*season) {
                    Some(picture) => print.image(area, picture.clone()),
                    None => print.fill(area, EMPTY),
                }
                if *season == look.season {
                    print.frame(area, MARK_WIDTH, MARK);
                } else {
                    print.fill(area, PALE);
                }
            }
            SeasonChoice::Automatic => {
                let ink = if *choice == look.choice {
                    print.fill(area, MARK);
                    WHITE
                } else {
                    print.frame(area, 0.001, EDGE);
                    INK
                };
                let at = area.center() + v2(0.0, LETTERS * 0.35);
                print.words(t(choice.label()), at, Side::Middle, Ink::printed(LETTERS, ink), area.width());
            }
        }
    }
    print
}
