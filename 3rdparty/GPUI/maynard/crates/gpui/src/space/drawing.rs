//! maynard: what every renderer needs to draw spaces, whichever graphics interface it uses: the
//! values its shaders read, the sizes of pictures, and whether the picture of a space or of a sheet
//! is up to date.

use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{Affine2, Mat3, Mat4, Vec2, Vec3, Vec4};

use super::{
    Body, Camera, LaidSheet, Lighting, Material, Object, Pace, PaintSpace, Picture, SheetId, Space,
    Texture, TextureMap,
};
use crate::{Bounds, ScaledPixels};

/// How many samples per pixel a space's surfaces are drawn with.
pub const SURFACE_SAMPLES: u32 = 4;
/// How many texels along the surface are read at most where it is seen at a flat angle.
pub const SURFACE_ANISOTROPY: u16 = 8;
/// The side of the sun's view of a space in pixels, if the GPU can have textures that large.
const SHADOW_MAP_SIZE: u32 = 4096;

/// How often the sun's view is read for one pixel.
struct ShadowSamples {
    /// To find what covers the sun.
    blockers: u8,
    /// For the shadow's soft edge.
    edge: u8,
}

impl ShadowSamples {
    /// A moving picture gets by with fewer: its shadows are a little grainier at their edges.
    fn at(pace: Pace) -> Self {
        match pace {
            Pace::Still => Self {
                blockers: 16,
                edge: 20,
            },
            Pace::Moving => Self {
                blockers: 8,
                edge: 8,
            },
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PanelValues {
    center: Vec4,
    half_width: Vec4,
    half_height: Vec4,
    light: Vec4,
}

/// `Frame` in the renderers' shaders: camera and light.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct FrameValues {
    picture: Mat4,
    view: Mat4,
    sun_view: Mat4,
    eye: Vec4,
    lens: Vec4,
    sun: Vec4,
    sun_light: Vec4,
    sun_size: Vec4,
    above: Vec4,
    around: Vec4,
    below: Vec4,
    limits: Vec4,
    panels: [PanelValues; Lighting::MAX_PANELS],
}

impl FrameValues {
    /// The values for a picture of `space` seen through `camera` at `pace`. `shadow_map_size` is
    /// the side of the sun's view in pixels.
    pub fn new(
        space: &Space,
        camera: Camera,
        pace: Pace,
        size: PictureSize,
        shadow_map_size: u32,
    ) -> Self {
        let samples = ShadowSamples::at(pace);
        let lighting = space.lighting();
        let aspect = size.width as f32 / size.height as f32;
        let half = camera.half_size(aspect);
        let sun = lighting.sun().zip(space.shadow_extent());
        let (sun_view, sun_size) = sun.map_or((Mat4::IDENTITY, Vec3::ONE), |(sun, extent)| {
            sun.view_of(extent)
        });
        let mut panels = [PanelValues::zeroed(); Lighting::MAX_PANELS];
        for (uniform, panel) in panels.iter_mut().zip(lighting.panels()) {
            *uniform = PanelValues {
                center: panel.center.extend(0.),
                half_width: panel.half_width.extend(0.),
                half_height: panel.half_height.extend(0.),
                light: panel.light.to_vec3().extend(0.),
            };
        }
        let surroundings = lighting.surroundings();
        Self {
            picture: camera.projection(aspect) * camera.view(),
            view: camera.view(),
            sun_view,
            eye: camera.eye().extend(camera.exposure()),
            lens: Vec4::new(half.x, half.y, size.width as f32, size.height as f32),
            sun: sun.map_or(Vec4::new(0., 1., 0., -1.), |(sun, _)| {
                sun.towards().extend(sun.radius().tan())
            }),
            sun_light: sun.map_or(Vec4::ZERO, |(sun, _)| sun.light().to_vec3().extend(0.)),
            sun_size: sun_size.extend(shadow_map_size as f32),
            above: surroundings.above.to_vec3().extend(0.),
            around: surroundings.around.to_vec3().extend(0.),
            below: surroundings.below.to_vec3().extend(0.),
            limits: Vec4::new(
                Camera::NEAR,
                lighting.panels().len() as f32,
                f32::from(samples.blockers),
                f32::from(samples.edge),
            ),
            panels,
        }
    }
}

/// `Object` in the renderers' shaders: where an object is and what it is made of.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ObjectValues {
    placement: Mat4,
    facing: [Vec4; 3],
    picture_axes: Vec4,
    relief_axes: Vec4,
    texture_offsets: Vec4,
    color: Vec4,
    surface: Vec4,
    glow: Vec4,
    body: Vec4,
}

impl From<&Object> for ObjectValues {
    fn from(object: &Object) -> Self {
        let material = &object.material;
        let placement_of =
            |map: Option<&TextureMap>| map.map_or(Affine2::IDENTITY, |map| map.placement);
        let axes = |placement: Affine2| {
            let matrix = placement.matrix2;
            Vec4::new(
                matrix.x_axis.x,
                matrix.x_axis.y,
                matrix.y_axis.x,
                matrix.y_axis.y,
            )
        };
        let offset = |placement: Affine2| -> Vec2 { placement.translation };
        let picture = placement_of(material.picture.as_ref().and_then(Picture::texture));
        let relief = placement_of(material.relief.as_ref().map(|relief| &relief.map));
        let facing = Mat3::from(object.placement.matrix3).inverse().transpose();
        Self {
            placement: Mat4::from(object.placement),
            facing: [
                facing.x_axis.extend(0.),
                facing.y_axis.extend(0.),
                facing.z_axis.extend(0.),
            ],
            picture_axes: axes(picture),
            relief_axes: axes(relief),
            texture_offsets: Vec4::new(
                offset(picture).x,
                offset(picture).y,
                offset(relief).x,
                offset(relief).y,
            ),
            color: material
                .color
                .to_vec3()
                .extend(material.relief.as_ref().map_or(0., |relief| relief.depth)),
            surface: Vec4::new(
                material.roughness,
                material.metalness,
                material.coat.map_or(0., |coat| coat.strength),
                material.coat.map_or(0., |coat| coat.roughness),
            ),
            glow: material.glow.to_vec3().extend(match material.picture {
                Some(Picture::Sheet(_)) => 1.,
                Some(Picture::Texture(_)) | None => 0.,
            }),
            body: match material.body {
                Body::Solid => Vec4::new(1., 0., 0., 0.),
                Body::Glass(opacity) => Vec4::new(opacity.share(), 1., 0., 0.),
                Body::Haze(opacity) => Vec4::new(opacity.share(), 2., 0., 0.),
            },
        }
    }
}

/// The size of a picture in pixels, which is never empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureSize {
    width: u32,
    height: u32,
}

impl PictureSize {
    /// The size of `bounds` in pixels, each side at most `max`; there is none for bounds without
    /// area.
    pub fn of(bounds: Bounds<ScaledPixels>, max: u32) -> Option<Self> {
        let side = |length: ScaledPixels| (length.0.round() as u32).min(max);
        let (width, height) = (side(bounds.size.width), side(bounds.size.height));
        (width > 0 && height > 0).then_some(Self { width, height })
    }

    /// The size a picture of this size is drawn in at `pace`; it is stretched afterwards.
    pub fn at(self, pace: Pace) -> Self {
        /// The most pixels of a moving picture: what the graphics unit of a processor draws 120
        /// times a second.
        const MOVING_PIXELS: f32 = 1920. * 1080.;
        let pixels = self.width as f32 * self.height as f32;
        match pace {
            Pace::Moving if pixels > MOVING_PIXELS => {
                let scale = (MOVING_PIXELS / pixels).sqrt();
                let side = |length: u32| ((length as f32 * scale).round() as u32).max(1);
                Self {
                    width: side(self.width),
                    height: side(self.height),
                }
            }
            Pace::Still | Pace::Moving => self,
        }
    }

    /// The size of a sheet's picture; there is none for one with a side longer than `max`.
    pub fn of_sheet(sheet: &LaidSheet, max: u32) -> Option<Self> {
        let resolution = sheet.resolution();
        let (width, height) = (resolution.width.0 as u32, resolution.height.0 as u32);
        (width.max(height) <= max).then_some(Self { width, height })
    }

    /// The size of the sun's view on a GPU whose textures have sides of at most `max`.
    pub fn of_shadow_map(max: u32) -> Self {
        let side = SHADOW_MAP_SIZE.min(max);
        Self {
            width: side,
            height: side,
        }
    }

    /// Half as wide and high.
    pub fn half(self) -> Self {
        Self {
            width: self.width.div_ceil(2),
            height: self.height.div_ceil(2),
        }
    }

    /// The width.
    pub fn width(self) -> u32 {
        self.width
    }

    /// The height.
    pub fn height(self) -> u32 {
        self.height
    }
}

/// How the solid objects of a space and those that can be seen through are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layers {
    /// All into one picture.
    Together,
    /// Each into a picture of its own, the see-through ones in front. That takes a little longer,
    /// but later only the front has to be drawn anew when nothing else changes, as with steam.
    Apart,
}

/// What of the picture of a space has to be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Redraw {
    /// The picture is up to date.
    Nothing,
    /// Only the layer of what can be seen through; the other one stays.
    SeeThrough,
    /// Everything, in these layers.
    All(Layers),
}

/// The versions of the pictures on the sheets of a space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetVersions {
    solid: Vec<u64>,
    /// Of sheets that are only on objects that can be seen through.
    see_through: Vec<u64>,
}

impl SheetVersions {
    /// Sorts the `versions` of sheets by the objects of `space` they are on.
    pub fn new(space: &Space, versions: impl IntoIterator<Item = (SheetId, u64)>) -> Self {
        let is_on_solid = |id: SheetId| {
            space.objects().iter().any(|object| {
                !object.material.body.is_see_through()
                    && object.sheet().is_some_and(|sheet| sheet.id() == id)
            })
        };
        let mut sorted = Self {
            solid: Vec::new(),
            see_through: Vec::new(),
        };
        for (id, version) in versions {
            if is_on_solid(id) {
                sorted.solid.push(version);
            } else {
                sorted.see_through.push(version);
            }
        }
        sorted
    }
}

/// What the picture of a space shows, as long as the space stays the same.
#[derive(Debug, Default)]
pub struct DrawnSpace(Option<(Camera, Pace, SheetVersions, Layers)>);

impl DrawnSpace {
    /// The space changed, so the picture has to be drawn anew.
    pub fn forget(&mut self) {
        self.0 = None;
    }

    /// What has to be drawn for a picture of `space` seen through `camera` at `pace`, and notes that
    /// it is.
    pub fn redraw(
        &mut self,
        space: &Space,
        camera: Camera,
        pace: Pace,
        versions: SheetVersions,
    ) -> Redraw {
        let redraw = match &self.0 {
            // It came to rest, and its shadows were drawn for a moving picture.
            Some((_, Pace::Moving, ..)) if pace == Pace::Still => {
                Redraw::All(Layers::for_pace(space, pace))
            }
            Some((drawn, _, sheets, layers))
                if *drawn == camera && sheets.solid == versions.solid =>
            {
                match layers {
                    _ if sheets.see_through == versions.see_through => Redraw::Nothing,
                    Layers::Apart => Redraw::SeeThrough,
                    Layers::Together => Redraw::All(Layers::for_pace(space, pace)),
                }
            }
            _ => Redraw::All(Layers::for_pace(space, pace)),
        };
        match redraw {
            Redraw::Nothing => {}
            Redraw::SeeThrough => self.0 = Some((camera, pace, versions, Layers::Apart)),
            Redraw::All(layers) => self.0 = Some((camera, pace, versions, layers)),
        }
        redraw
    }
}

impl Layers {
    fn for_pace(space: &Space, pace: Pace) -> Self {
        let mut objects = space.objects().iter();
        match pace {
            Pace::Still if objects.any(|object| object.material.body.is_see_through()) => {
                Self::Apart
            }
            Pace::Still | Pace::Moving => Self::Together,
        }
    }
}

/// Whether the picture of a sheet shows what is painted on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetState {
    /// It does.
    UpToDate,
    /// It has to be drawn.
    Outdated,
    /// It has more pixels than the GPU's textures can have, and stays black.
    TooLarge,
}

/// Which state of a sheet its picture shows.
#[derive(Debug, Default)]
pub struct DrawnSheet {
    /// The sheet as it was drawn, and which state of its scene that was.
    drawn: Option<(Rc<LaidSheet>, u64)>,
    version: u64,
}

impl DrawnSheet {
    /// Whether the picture shows what is painted on `sheet` now. `tiles_changed` tells that the
    /// atlas got new tiles since the last frame, which may have taken the place of others.
    pub fn state(&mut self, sheet: &Rc<LaidSheet>, tiles_changed: bool) -> SheetState {
        if self.shows(sheet, tiles_changed) {
            SheetState::UpToDate
        } else {
            SheetState::Outdated
        }
    }

    fn shows(&mut self, sheet: &Rc<LaidSheet>, tiles_changed: bool) -> bool {
        let Some((drawn, revision)) = &mut self.drawn else {
            return false;
        };
        if tiles_changed || drawn.revision() != Some(*revision) {
            // The scene as it was drawn is gone, or shows other tiles now.
            return false;
        }
        if !Rc::ptr_eq(drawn, sheet) {
            let is_alike = sheet.scene().is_painted_like(&drawn.scene());
            let Some(new_revision) = sheet.revision().filter(|_| is_alike) else {
                return false;
            };
            (*drawn, *revision) = (Rc::clone(sheet), new_revision);
        }
        true
    }

    /// Notes that the picture was drawn from `sheet`.
    pub fn set_drawn(&mut self, sheet: &Rc<LaidSheet>) {
        self.drawn = sheet
            .revision()
            .map(|revision| (Rc::clone(sheet), revision));
        self.version += 1;
    }

    /// Differs whenever the picture was drawn anew.
    pub fn version(&self) -> u64 {
        self.version
    }
}

impl Material {
    /// The textures that stay the same, unlike the picture of a sheet.
    pub fn still_textures(&self) -> impl Iterator<Item = &Texture> {
        let picture = self.picture.as_ref().and_then(Picture::texture);
        let relief = self.relief.as_ref().map(|relief| &relief.map);
        picture.into_iter().chain(relief).map(|map| &map.texture)
    }
}

impl PaintSpace {
    /// Whether one of its sheets is `id`.
    pub fn has_sheet(&self, id: SheetId) -> bool {
        self.sheets.iter().any(|sheet| sheet.sheet().id() == id)
    }
}

#[cfg(test)]
mod tests {
    use glam::Affine3A;

    use super::*;
    use crate::{
        px, size,
        space::{LinearRgb, Mesh, Opacity, Sheet, Surroundings},
    };

    #[test]
    fn a_large_picture_has_fewer_pixels_while_it_moves() {
        let large = PictureSize {
            width: 3840,
            height: 2160,
        };
        assert_eq!(large.at(Pace::Still), large);
        let moving = large.at(Pace::Moving);
        assert_eq!((moving.width, moving.height), (1920, 1080));
        assert_eq!(moving.at(Pace::Moving), moving);
    }

    #[test]
    fn steam_alone_leaves_what_is_solid_as_it_is() {
        let sheet = || Sheet::new(size(px(10.), px(10.))).unwrap();
        let (screen, steam) = (sheet(), sheet());
        let object = |sheet, body| Object {
            mesh: Mesh::rectangle(1., 1.).unwrap(),
            material: Material {
                picture: Some(Picture::Sheet(sheet)),
                body,
                ..Material::matte(LinearRgb::WHITE)
            },
            placement: Affine3A::IDENTITY,
        };
        let light = LinearRgb::WHITE;
        let surroundings = Surroundings {
            above: light,
            around: light,
            below: light,
        };
        let space = Space::new(
            vec![
                object(screen, Body::Solid),
                object(steam, Body::Haze(Opacity::FULL)),
            ],
            Lighting::new(None, surroundings, vec![]).unwrap(),
        );
        let camera = Camera::new(Vec3::Z, Vec3::ZERO, 1.).unwrap();
        let mut drawn = DrawnSpace::default();
        let mut redraw = |pace, on_screen, on_steam| {
            let versions = [(screen.id(), on_screen), (steam.id(), on_steam)];
            drawn.redraw(&space, camera, pace, SheetVersions::new(&space, versions))
        };
        let together = Redraw::All(Layers::Together);
        let apart = Redraw::All(Layers::Apart);
        assert_eq!(redraw(Pace::Moving, 1, 1), together);
        assert_eq!(redraw(Pace::Moving, 1, 1), Redraw::Nothing);
        assert_eq!(redraw(Pace::Still, 1, 1), apart);
        assert_eq!(redraw(Pace::Still, 1, 1), Redraw::Nothing);
        assert_eq!(redraw(Pace::Still, 1, 3), Redraw::SeeThrough);
        assert_eq!(redraw(Pace::Still, 2, 3), apart);
    }
}
