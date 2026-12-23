//! The picture frames on the desk ([`FramedPictures`]), each with the picture the user chose for it on the computer. A
//! frame is as wide and high as its picture needs.

use crate::board::{block, placed_paper};
use crate::desk::Desk;
use crate::documents::no_picture;
use crate::keeper::keeper;
use crate::model::Frame;
use crate::papers::{Content, Papers, Sheets};
use crate::print::{Picture, Print};
use crate::room::Thing;
use crate::thumbnails::pictures;
use filemar_fs::path::LocalPath;
use filemar_ui_base::color::hex;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_view::view_cx::ViewMut;
use gpui::space::Object;
use gpui::space::glam::{Affine3A, Vec3};
use gpui::{App, Rgba};
use std::rc::Rc;

/// The longer side of a picture in meters.
const LONGER: f32 = 0.15;
/// How many times a frame is as wide as high at least and at most; more of a picture is cut off.
const ASPECTS: (f32, f32) = (0.5, 2.0);
/// That of a frame without a picture.
const EMPTY_ASPECT: f32 = 1.5;
/// The white paper seen around a picture.
const MAT: f32 = 0.011;
/// The wood around that: how wide it is, how far it stands out before the picture, and how far behind it it goes.
const WOOD: f32 = 0.011;
const BEFORE: f32 = 0.006;
const BEHIND: f32 = 0.01;
/// How far (radians) a frame leans back.
const LEAN: f32 = 0.2;
/// Pixels of a picture per meter.
const DENSITY: f32 = 3600.0;

/// A frame as it stands.
#[derive(Clone, Debug, PartialEq)]
struct Standing {
    frame: Frame,
    place: Affine3A,
    picture: Option<Picture>,
}

/// All the look of the frames depends on.
#[derive(Clone, Debug, Default, PartialEq)]
struct Look {
    standing: Vec<Standing>,
    scale: f32,
}

#[derive(Default)]
pub(crate) struct FramedPictures {
    look: Look,
    sheets: Sheets<Frame>,
    papers: Papers,
}

impl FramedPictures {
    /// The frames there are where they stand on `desk`, on a screen with `scale` pixels per point.
    pub(crate) fn stand(&mut self, desk: &Desk, scale: f32, vcx: &mut ViewMut<'_>, cx: &mut App) -> &Papers {
        let frames = &keeper(cx).office(cx).frames;
        let there: Vec<Frame> = frames.count.frames().collect();
        let file = |frame: &Frame| Some((*frame, frames.picture(*frame)?.local()?.clone()));
        let files: Vec<(Frame, LocalPath)> = there.iter().filter_map(file).collect();
        let found = if files.is_empty() { Vec::new() } else { pictures(&files, vcx, cx) };
        let standing = |frame: Frame| Standing {
            frame,
            place: desk.placement(frame.furnishing()),
            picture: found.iter().find(|(of, _)| *of == frame).map(|(_, picture)| picture.clone()),
        };
        let look = Look { standing: there.into_iter().map(standing).collect(), scale };
        if self.look != look {
            self.papers = self.build(&look);
            self.look = look;
        }
        &self.papers
    }

    fn build(&mut self, look: &Look) -> Papers {
        let mut papers = Papers { revision: self.papers.revision + 1, ..Papers::default() };
        for Standing { frame, place, picture } in &look.standing {
            let aspect = picture.as_ref().map_or(EMPTY_ASPECT, |picture| picture.aspect.clamp(ASPECTS.0, ASPECTS.1));
            let picture_size = if aspect > 1.0 { v2(LONGER, LONGER / aspect) } else { v2(LONGER * aspect, LONGER) };
            let paper = picture_size + v2(MAT, MAT) * 2.0;
            let thing = Thing::Standing(frame.furnishing());
            let place = *place * Affine3A::from_rotation_y(turn(*frame));
            papers.parts.extend(wood(paper, color(*frame)).map(|part| (part.moved(place), thing.clone())));
            if let Some(sheet) = self.sheets.of(*frame, paper, DENSITY, look.scale) {
                papers.parts.push((placed_paper(sheet, paper, place * leaning(paper)), thing));
                let content = Content { print: print(paper, picture.clone()), width: paper.x };
                papers.contents.push((sheet, Rc::new(content)));
            }
        }
        self.sheets.keep(&papers.contents);
        papers
    }
}

/// How far (radians) a frame is turned towards the user where it stands in a new office.
fn turn(frame: Frame) -> f32 {
    match frame {
        Frame::First | Frame::Second => 0.24,
        Frame::Third => -0.45,
    }
}

/// The color of its wood.
fn color(frame: Frame) -> Rgba {
    match frame {
        Frame::First => hex(0x5B3A24),
        Frame::Second => hex(0xC79C66),
        Frame::Third => hex(0x2A2A2E),
    }
}

/// From the middle of the picture on a paper of `paper` meters to the frame's foot.
fn leaning(paper: V2) -> Affine3A {
    // Its lower edge behind is the lowest.
    let foot = Vec3::Y * BEHIND * LEAN.sin();
    let middle = Vec3::Y * (paper.y / 2.0 + WOOD);
    Affine3A::from_translation(foot) * Affine3A::from_rotation_x(-LEAN) * Affine3A::from_translation(middle)
}

/// The frame around `paper`, its back, and the strut it leans on.
fn wood(paper: V2, color: Rgba) -> [Object; 6] {
    const ROUGHNESS: f32 = 0.5;
    /// Between the picture and what is behind it.
    const APART: f32 = 0.001;
    const STRUT: V2 = v2(0.03, 0.003);
    /// The part of the frame's height the strut begins at, and how far behind that it stands on the desk.
    const HINGE: f32 = 0.6;
    const BACKWARDS: f32 = 0.035;
    let (deep, middle) = (BEFORE + BEHIND, (BEFORE - BEHIND) / 2.0);
    let across = Vec3::new(paper.x + 2.0 * WOOD, WOOD, deep);
    let upright = Vec3::new(WOOD, paper.y, deep);
    let (aside, up) = ((paper.x + WOOD) / 2.0, (paper.y + WOOD) / 2.0);
    let back = BEHIND - APART;
    let leaning = leaning(paper);
    let part = |at: Vec3, size: Vec3| block(at, size, color, ROUGHNESS).moved(leaning);
    let hinge = leaning.transform_point3(Vec3::new(0.0, (HINGE - 0.5) * paper.y, -BEHIND));
    let long = hinge.y.hypot(BACKWARDS);
    let strut = Affine3A::from_translation(Vec3::new(0.0, hinge.y / 2.0, hinge.z - BACKWARDS / 2.0))
        * Affine3A::from_rotation_x(BACKWARDS.atan2(hinge.y));
    [
        part(Vec3::new(0.0, up, middle), across),
        part(Vec3::new(0.0, -up, middle), across),
        part(Vec3::new(aside, 0.0, middle), upright),
        part(Vec3::new(-aside, 0.0, middle), upright),
        part(Vec3::new(0.0, 0.0, -APART - back / 2.0), Vec3::new(paper.x, paper.y, back)),
        block(Vec3::ZERO, Vec3::new(STRUT.x, long, STRUT.y), color, ROUGHNESS).moved(strut),
    ]
}

fn print(paper: V2, picture: Option<Picture>) -> Print {
    const WHITE: Rgba = hex(0xF7F5EF);
    let mut print = Print::default();
    print.fill(Rect::from_min_size(V2::ZERO, paper), WHITE);
    let area = Rect::from_min_max(v2(MAT, MAT), paper - v2(MAT, MAT));
    match picture {
        Some(picture) => print.image(area, picture),
        None => no_picture(&mut print, area),
    }
    print
}
