//! maynard: a three-dimensional space painted inside a window: objects made of triangle meshes and
//! physically based materials, lit by a sun with shadows, by the light of the surroundings and by
//! glowing panels, and seen through a camera.
//!
//! This module only describes what is to be seen, in meters, right-handed with y pointing up. The
//! platform's renderer draws it. A [`Space`] never changes: something that moves is a new space
//! built from the same meshes and textures, which stay on the GPU. So the renderer draws a space
//! again only when the space, the camera or the size differs from the last frame, its shadows only
//! when the sun or an object that throws one differs, and nothing but what can be seen through when
//! only the elements on that differ.
//!
//! Elements can lie on objects too: a [`Sheet`] is the picture of an object's material, and
//! [`SpaceView::sheet`] gives it its content. The elements belong to the window like all others,
//! with focus, key bindings and text input; only mouse positions are turned into places on the sheet.

mod drawing;
mod laid_sheet;
mod space_view;

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use glam::{Affine2, Affine3A, Mat4, Vec2, Vec3, Vec4};
use thiserror::Error;

use crate::{Bounds, ContentMask, DrawOrder, Pixels, ScaledPixels, Size};
use std::rc::Rc;

pub use drawing::{
    DrawnSheet, DrawnSpace, FrameValues, Layers, ObjectValues, PictureSize, Redraw,
    SURFACE_ANISOTROPY, SURFACE_SAMPLES, SheetState, SheetVersions,
};
pub use glam;
pub use laid_sheet::LaidSheet;
pub(crate) use laid_sheet::{SheetInput, Sight};
pub use space_view::{SpaceView, space_view};

/// A color or an amount of light as linear red, green and blue. Light may exceed 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinearRgb(Vec3);

impl LinearRgb {
    /// No light.
    pub const BLACK: Self = Self(Vec3::ZERO);
    /// A surface that gives back all light, or light of strength 1.
    pub const WHITE: Self = Self(Vec3::ONE);

    /// Takes linear components; negative ones become 0.
    pub fn new(red: f32, green: f32, blue: f32) -> Self {
        Self(Vec3::new(red, green, blue).max(Vec3::ZERO))
    }

    /// The same color with its light multiplied by `strength`.
    pub fn times(self, strength: f32) -> Self {
        Self(self.0 * strength.max(0.))
    }

    /// The components as a vector.
    pub fn to_vec3(self) -> Vec3 {
        self.0
    }
}

/// A corner of a mesh's triangles.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Vertex {
    /// Where the corner lies, in meters.
    pub position: [f32; 3],
    /// The direction the surface faces there, of length 1.
    pub normal: [f32; 3],
    /// Where the corner lies on the material's textures; 1 is the texture's full width or height.
    pub uv: [f32; 2],
}

/// Why vertices and indices do not make a [`Mesh`].
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum MeshError {
    /// There is no triangle.
    #[error("the mesh has no triangles")]
    Empty,
    /// The number of indices is no multiple of three.
    #[error("{0} indices do not make whole triangles")]
    IncompleteTriangle(usize),
    /// An index points past the vertices.
    #[error("index {index} points past the mesh's {vertices} vertices")]
    IndexOutOfRange {
        /// The index.
        index: u32,
        /// How many vertices there are.
        vertices: usize,
    },
    /// A position is infinite or not a number.
    #[error("the mesh has a vertex without a finite position")]
    NotFinite,
}

/// Identifies a mesh for as long as the program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshId(u64);

/// Identifies a texture for as long as the program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureId(u64);

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The shape of an object: triangles, counter-clockwise when seen from their front. Cloning shares it.
#[derive(Clone, Debug)]
pub struct Mesh(Arc<Triangles>);

#[derive(Debug)]
struct Triangles {
    id: MeshId,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    extent: Extent,
}

impl Mesh {
    /// Makes a mesh of `vertices`, three `indices` per triangle.
    pub fn new(vertices: Vec<Vertex>, indices: Vec<u32>) -> Result<Self, MeshError> {
        if !indices.len().is_multiple_of(3) {
            return Err(MeshError::IncompleteTriangle(indices.len()));
        }
        if let Some(&index) = indices
            .iter()
            .find(|&&index| index as usize >= vertices.len())
        {
            return Err(MeshError::IndexOutOfRange {
                index,
                vertices: vertices.len(),
            });
        }
        let positions = vertices.iter().map(|vertex| Vec3::from(vertex.position));
        if !positions.clone().all(Vec3::is_finite) {
            return Err(MeshError::NotFinite);
        }
        let extent = match Extent::around(positions) {
            Some(extent) if !indices.is_empty() => extent,
            _ => return Err(MeshError::Empty),
        };
        Ok(Self(Arc::new(Triangles {
            id: MeshId(next_id()),
            vertices,
            indices,
            extent,
        })))
    }

    /// The mesh's identity, which its clones share.
    pub fn id(&self) -> MeshId {
        self.0.id
    }

    /// The corners.
    pub fn vertices(&self) -> &[Vertex] {
        &self.0.vertices
    }

    /// Three indices into the vertices per triangle.
    pub fn indices(&self) -> &[u32] {
        &self.0.indices
    }

    /// A flat rectangle around the origin that faces z, with the texture coordinates from 0 to 1.
    pub fn rectangle(width: f32, height: f32) -> Result<Self, MeshError> {
        let corner = |u: f32, v: f32| Vertex {
            position: [(u - 0.5) * width, (0.5 - v) * height, 0.],
            normal: [0., 0., 1.],
            uv: [u, v],
        };
        Self::new(
            vec![
                corner(0., 1.),
                corner(1., 1.),
                corner(1., 0.),
                corner(0., 0.),
            ],
            vec![0, 1, 2, 0, 2, 3],
        )
    }

    fn triangles(&self) -> impl Iterator<Item = [&Vertex; 3]> {
        self.indices()
            .chunks_exact(3)
            .map(|corners| [0, 1, 2].map(|corner| &self.vertices()[corners[corner] as usize]))
    }
}

/// The smallest box along the axes that holds some points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    min: Vec3,
    max: Vec3,
}

impl Extent {
    /// The box around `points`; there is none without points.
    pub fn around(points: impl IntoIterator<Item = Vec3>) -> Option<Self> {
        points
            .into_iter()
            .map(|point| Self {
                min: point,
                max: point,
            })
            .reduce(Self::union)
    }

    fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// The corner with the smallest coordinates.
    pub fn min(self) -> Vec3 {
        self.min
    }

    /// The corner with the largest coordinates.
    pub fn max(self) -> Vec3 {
        self.max
    }

    fn corners(self) -> [Vec3; 8] {
        std::array::from_fn(|corner| {
            Vec3::select(
                glam::BVec3::new(corner & 1 != 0, corner & 2 != 0, corner & 4 != 0),
                self.max,
                self.min,
            )
        })
    }

    /// The box around this one once `placement` moved it.
    fn placed(self, placement: Affine3A) -> Self {
        let corners = self
            .corners()
            .map(|corner| placement.transform_point3(corner));
        corners[1..].iter().fold(
            Self {
                min: corners[0],
                max: corners[0],
            },
            |extent, &corner| {
                extent.union(Self {
                    min: corner,
                    max: corner,
                })
            },
        )
    }
}

/// What the pixels of a [`Texture`] stand for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Texels {
    /// Colors as seen on a screen (sRGB).
    Colors,
    /// The directions of a normal map.
    Normals,
}

/// Why pixels do not make a [`Texture`].
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[error("{bytes} bytes are not an RGBA picture of {width} x {height} pixels")]
pub struct TextureError {
    width: u32,
    height: u32,
    bytes: usize,
}

/// A picture laid on objects. Cloning shares it.
#[derive(Clone, Debug)]
pub struct Texture(Arc<Raster>);

#[derive(Debug)]
struct Raster {
    id: TextureId,
    texels: Texels,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Texture {
    /// Makes a texture of `rgba`, four bytes per pixel, row by row from the top.
    pub fn new(
        texels: Texels,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    ) -> Result<Self, TextureError> {
        let expected = u64::from(width) * u64::from(height) * 4;
        if expected == 0 || expected != rgba.len() as u64 {
            return Err(TextureError {
                width,
                height,
                bytes: rgba.len(),
            });
        }
        Ok(Self(Arc::new(Raster {
            id: TextureId(next_id()),
            texels,
            width,
            height,
            rgba,
        })))
    }

    /// The texture's identity, which its clones share.
    pub fn id(&self) -> TextureId {
        self.0.id
    }

    /// What the pixels stand for.
    pub fn texels(&self) -> Texels {
        self.0.texels
    }

    /// The width in pixels.
    pub fn width(&self) -> u32 {
        self.0.width
    }

    /// The height in pixels.
    pub fn height(&self) -> u32 {
        self.0.height
    }

    /// The pixels, four bytes each, row by row from the top.
    pub fn rgba(&self) -> &[u8] {
        &self.0.rgba
    }
}

/// A texture and how it lies on a surface. It repeats in both directions.
#[derive(Clone, Debug)]
pub struct TextureMap {
    /// The texture.
    pub texture: Texture,
    /// Turns the mesh's texture coordinates into the texture's.
    pub placement: Affine2,
}

/// Identifies a sheet for as long as the program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SheetId(u64);

/// A sheet was to have no area.
#[derive(Clone, Copy, Debug, Error, PartialEq)]
#[error("a sheet of {0:?} has no area")]
pub struct EmptySheet(Size<Pixels>);

/// Elements laid on an object, such as a monitor's screen or a written note. As the picture of a
/// material it fills the texture coordinates from 0 to 1, starting at its upper left corner.
/// [`SpaceView::sheet`] gives it its content; without one it is black. On glass and haze,
/// things behind are seen where nothing is drawn on it.
///
/// It is meant for flat surfaces, and for one object of a space.
#[derive(Clone, Copy, Debug)]
pub struct Sheet {
    id: SheetId,
    size: Size<Pixels>,
}

impl Sheet {
    /// A sheet whose elements are laid out in `size`. The size also decides how sharp it is when
    /// seen from nearby; how large it is in the space depends only on the object.
    pub fn new(size: Size<Pixels>) -> Result<Self, EmptySheet> {
        let has_area = |length: Pixels| length > Pixels::ZERO && f32::from(length).is_finite();
        if !has_area(size.width) || !has_area(size.height) {
            return Err(EmptySheet(size));
        }
        Ok(Self {
            id: SheetId(next_id()),
            size,
        })
    }

    /// The sheet's identity, which its copies share.
    pub fn id(self) -> SheetId {
        self.id
    }

    /// The size its elements are laid out in.
    pub fn size(self) -> Size<Pixels> {
        self.size
    }
}

/// What is to be seen on a surface.
#[derive(Clone, Debug)]
pub enum Picture {
    /// A picture that stays the same.
    Texture(TextureMap),
    /// Elements of the user interface.
    Sheet(Sheet),
}

impl Picture {
    /// The sheet, if elements are to be seen.
    pub fn sheet(&self) -> Option<Sheet> {
        match self {
            Self::Texture(_) => None,
            Self::Sheet(sheet) => Some(*sheet),
        }
    }

    /// The texture and how it lies, if the picture stays the same.
    pub fn texture(&self) -> Option<&TextureMap> {
        match self {
            Self::Texture(map) => Some(map),
            Self::Sheet(_) => None,
        }
    }
}

/// Small bumps of a surface, given as the directions it faces.
#[derive(Clone, Debug)]
pub struct Relief {
    /// The normal map.
    pub map: TextureMap,
    /// How deep the bumps look; 1 is as in the map.
    pub depth: f32,
}

/// A clear layer over a surface, like the glaze of a cup or varnish.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coat {
    /// How much of the surface it covers, 0 to 1.
    pub strength: f32,
    /// How dull it is, 0 (mirror) to 1.
    pub roughness: f32,
}

/// Which side of a mesh's triangles is visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sides {
    /// Only the front, as for closed bodies.
    Front,
    /// Front and back, as for paper and leaves.
    Both,
}

/// How much of what lies behind a surface it covers, from 0 (nothing) to 1 (everything).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opacity(f32);

impl Opacity {
    /// Everything behind is covered.
    pub const FULL: Self = Self(1.);

    /// Takes the share that is covered; beyond 0 and 1 the nearer of the two.
    pub fn new(share: f32) -> Self {
        Self(if share.is_nan() {
            1.
        } else {
            share.clamp(0., 1.)
        })
    }

    /// The share that is covered.
    pub fn share(self) -> f32 {
        self.0
    }
}

/// What light does with an object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Body {
    /// Nothing behind it is visible.
    Solid,
    /// What lies behind is visible through it, without being bent, and its surface mirrors like
    /// any other: glass, water, clear plastic. Where the picture is transparent, there is nothing.
    Glass(Opacity),
    /// Something soft in the air without a surface, such as steam: it mirrors nothing, takes light
    /// from all sides alike, and no [`Ray`] is stopped by it. The picture's transparency shapes it.
    Haze(Opacity),
}

impl Body {
    /// Whether what lies behind is visible.
    pub fn is_see_through(self) -> bool {
        match self {
            Self::Solid => false,
            Self::Glass(_) | Self::Haze(_) => true,
        }
    }

    fn stops_rays(self) -> bool {
        match self {
            Self::Solid | Self::Glass(_) => true,
            Self::Haze(_) => false,
        }
    }
}

/// What a surface is made of.
#[derive(Clone, Debug)]
pub struct Material {
    /// Whether something can be seen through it.
    pub body: Body,
    /// The color, multiplied with the picture if there is one.
    pub color: LinearRgb,
    /// A picture on the surface.
    pub picture: Option<Picture>,
    /// The light the surface gives off by itself, multiplied with the picture if there is one, as
    /// a screen does. It does not light other objects; a [`Panel`] does.
    pub glow: LinearRgb,
    /// Bumps too small for the mesh.
    pub relief: Option<Relief>,
    /// 0 for wood, paper, glaze and the like, 1 for bare metal.
    pub metalness: f32,
    /// How dull the surface is, 0 (mirror) to 1.
    pub roughness: f32,
    /// A clear layer on top.
    pub coat: Option<Coat>,
    /// Which sides are visible.
    pub sides: Sides,
    /// Whether it keeps the sun from what lies behind it. A sky seen through a window does not, and
    /// it may be as large as it likes without making the other objects' shadows coarser.
    pub throws_shadow: bool,
}

impl Material {
    /// A material of one color that does not shine.
    pub fn matte(color: LinearRgb) -> Self {
        Self {
            body: Body::Solid,
            color,
            picture: None,
            glow: LinearRgb::BLACK,
            relief: None,
            metalness: 0.,
            roughness: 1.,
            coat: None,
            sides: Sides::Front,
            throws_shadow: true,
        }
    }
}

/// A mesh of a material at a place.
#[derive(Clone, Debug)]
pub struct Object {
    /// The shape.
    pub mesh: Mesh,
    /// What it is made of.
    pub material: Material,
    /// Where it is, and how it is turned and scaled.
    pub placement: Affine3A,
}

impl Object {
    /// The object after `movement`.
    pub fn moved(&self, movement: Affine3A) -> Self {
        Self {
            placement: movement * self.placement,
            ..self.clone()
        }
    }

    /// Which sides are visible where the object is: mirroring it turns front into back.
    pub fn visible_sides(&self) -> Sides {
        if self.placement.matrix3.determinant() < 0. {
            Sides::Both
        } else {
            self.material.sides
        }
    }

    fn sheet(&self) -> Option<Sheet> {
        self.material.picture.as_ref().and_then(Picture::sheet)
    }

    /// The distance at which `ray` comes into the box around the mesh, if it does.
    fn nearest_possible(&self, ray: Ray) -> Option<f32> {
        self.seen_from_mesh(ray)?.enters(self.mesh.0.extent)
    }

    /// `ray` as the mesh sees it; there is none if the object is squeezed flat. Distances stay the
    /// same, since the ray's direction is scaled along.
    fn seen_from_mesh(&self, ray: Ray) -> Option<Ray> {
        (self.placement.matrix3.determinant() != 0.).then(|| ray.moved(self.placement.inverse()))
    }

    /// The distance to where `ray` first meets the object, and the texture coordinates there.
    fn meet(&self, ray: Ray) -> Option<(f32, Vec2)> {
        let ray = self.seen_from_mesh(ray)?;
        let sides = self.visible_sides();
        self.mesh
            .triangles()
            .filter_map(|triangle| {
                let corners = triangle.map(|vertex| Vec3::from(vertex.position));
                let (distance, shares) = ray.meet_triangle(corners, sides)?;
                let [a, b, c] = triangle.map(|vertex| Vec2::from(vertex.uv));
                Some((distance, a + (b - a) * shares.x + (c - a) * shares.y))
            })
            .min_by(|(one, _), (other, _)| one.total_cmp(other))
    }
}

/// Where a flat picture lies in a space.
#[derive(Clone, Copy, Debug)]
struct Face {
    /// The picture's upper left corner.
    corner: Vec3,
    /// Its upper edge, from left to right.
    across: Vec3,
    /// Its left edge, from top to bottom.
    down: Vec3,
}

impl Face {
    /// Takes the place of the picture from the object's largest triangle on its texture. There is
    /// none if the texture coordinates have no area or the object is squeezed flat.
    fn of(object: &Object) -> Option<Self> {
        let area = |[a, b, c]: [&Vertex; 3]| {
            (Vec2::from(b.uv) - Vec2::from(a.uv)).perp_dot(Vec2::from(c.uv) - Vec2::from(a.uv))
        };
        let [a, b, c] = object
            .mesh
            .triangles()
            .max_by(|one, other| area(*one).abs().total_cmp(&area(*other).abs()))?;
        let doubled_area = area([a, b, c]);
        if doubled_area.abs() < 1e-12 {
            return None;
        }
        let place = |vertex: &Vertex| object.placement.transform_point3(vertex.position.into());
        let (to_b, to_c) = (place(b) - place(a), place(c) - place(a));
        let (uv_b, uv_c) = (
            Vec2::from(b.uv) - Vec2::from(a.uv),
            Vec2::from(c.uv) - Vec2::from(a.uv),
        );
        let across = (to_b * uv_c.y - to_c * uv_b.y) / doubled_area;
        let down = (to_c * uv_b.x - to_b * uv_c.x) / doubled_area;
        let has_area = across.cross(down).length_squared() > 0.;
        has_area.then(|| Self {
            corner: place(a) - across * a.uv[0] - down * a.uv[1],
            across,
            down,
        })
    }

    /// The place of a point of the picture.
    fn place(self, uv: Vec2) -> Vec3 {
        self.corner + self.across * uv.x + self.down * uv.y
    }

    /// The point where `ray` meets the picture's plane, also beyond the picture's edges.
    fn meet(self, ray: Ray) -> Vec2 {
        // Far enough beyond any edge, and still exact as a position in pixels.
        const FAR: f32 = 100.;
        let normal = self.across.cross(self.down);
        let towards = ray.direction.dot(normal);
        let distance = (self.corner - ray.origin).dot(normal) / towards;
        let far = Vec2::splat(FAR);
        let on_plane = |offset: Vec3| {
            let scale = normal.length_squared();
            Vec2::new(
                offset.cross(self.down).dot(normal) / scale,
                self.across.cross(offset).dot(normal) / scale,
            )
        };
        if distance > 0. && distance.is_finite() {
            on_plane(ray.origin + ray.direction * distance - self.corner).clamp(-far, far)
        } else {
            // The ray runs along the plane or away from it: what counts is only in which direction.
            on_plane(ray.direction).normalize_or_zero() * FAR
        }
    }
}

/// A straight line from a place into a direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    /// Where it starts.
    pub origin: Vec3,
    /// Where it goes; distances along it are multiples of its length.
    pub direction: Vec3,
}

impl Ray {
    fn moved(self, movement: Affine3A) -> Self {
        Self {
            origin: movement.transform_point3(self.origin),
            direction: movement.transform_vector3(self.direction),
        }
    }

    /// The distance at which it comes into `extent`, 0 if it starts there.
    fn enters(self, extent: Extent) -> Option<f32> {
        let to_min = (extent.min - self.origin) / self.direction;
        let to_max = (extent.max - self.origin) / self.direction;
        // `min` and `max` drop the NaN of a ray that runs inside one of the box's sides.
        let nearest = to_min.min(to_max).max_element().max(0.);
        let farthest = to_min.max(to_max).min_element();
        if farthest.is_nan() || nearest.is_nan() {
            return Some(0.);
        }
        (nearest <= farthest).then_some(nearest)
    }

    /// The distance to a triangle and the shares of its second and third corner in the place met.
    fn meet_triangle(self, corners: [Vec3; 3], sides: Sides) -> Option<(f32, Vec2)> {
        let [a, b, c] = corners;
        let (to_b, to_c) = (b - a, c - a);
        let across = self.direction.cross(to_c);
        // Positive if the ray comes from the front.
        let volume = to_b.dot(across);
        let visible = match sides {
            Sides::Front => volume > 0.,
            Sides::Both => volume != 0.,
        };
        if !visible {
            return None;
        }
        let from_a = self.origin - a;
        let share_b = from_a.dot(across) / volume;
        let turned = from_a.cross(to_b);
        let share_c = self.direction.dot(turned) / volume;
        let distance = to_c.dot(turned) / volume;
        (share_b >= 0. && share_c >= 0. && share_b + share_c <= 1. && distance > 0.)
            .then_some((distance, Vec2::new(share_b, share_c)))
    }
}

/// The nearest thing a [`Ray`] meets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Which of [`Space::objects`] it is.
    pub object: usize,
    /// The distance, as a multiple of the length of the ray's direction.
    pub distance: f32,
    /// The mesh's texture coordinates there.
    pub uv: Vec2,
}

/// Parallel light from far away that throws shadows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    towards: Vec3,
    light: LinearRgb,
    radius: f32,
}

impl Sun {
    /// The angle from the middle of the real sun to its rim, in radians.
    pub const REAL_RADIUS: f32 = 0.00465;

    /// A sun that stands in the direction `towards`; there is none without a direction. `light` is
    /// what a white surface facing it gives back, `radius` the angle in radians from its middle to
    /// its rim: the larger, the softer the shadows get with distance.
    pub fn new(towards: Vec3, light: LinearRgb, radius: f32) -> Option<Self> {
        Some(Self {
            towards: towards.try_normalize()?,
            light,
            radius: radius.clamp(0., 0.2),
        })
    }

    /// The direction to the sun, of length 1.
    pub fn towards(self) -> Vec3 {
        self.towards
    }

    /// Its light.
    pub fn light(self) -> LinearRgb {
        self.light
    }

    /// The angle from its middle to its rim, in radians.
    pub fn radius(self) -> f32 {
        self.radius
    }

    /// Turns points of `extent` into the sun's view of them, x and y from -1 to 1 and the depth
    /// from 0 (nearest to the sun) to 1. The second value is the width, height and depth of that
    /// view in meters.
    pub fn view_of(self, extent: Extent) -> (Mat4, Vec3) {
        let up = if self.towards.y.abs() > 0.99 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        let right = up.cross(self.towards).normalize();
        let up = self.towards.cross(right);
        let turn = Mat4::from_cols(
            right.extend(0.),
            up.extend(0.),
            self.towards.extend(0.),
            Vec4::W,
        )
        .transpose();
        let seen = extent.placed(Affine3A::from_mat4(turn));
        // A little more than the objects, so none lies on the rim.
        let margin = Vec3::splat(0.01);
        let (min, max) = (seen.min - margin, seen.max + margin);
        let size = max - min;
        let middle = (min + max) / 2.;
        let fit = Mat4::from_cols(
            Vec4::new(2. / size.x, 0., 0., 0.),
            Vec4::new(0., 2. / size.y, 0., 0.),
            Vec4::new(0., 0., -1. / size.z, 0.),
            Vec4::new(
                -2. * middle.x / size.x,
                -2. * middle.y / size.y,
                max.z / size.z,
                1.,
            ),
        );
        (fit * turn, size)
    }
}

/// Light that comes from everywhere, as from the sky or the walls, ceiling and floor of a room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surroundings {
    /// From above.
    pub above: LinearRgb,
    /// From the sides.
    pub around: LinearRgb,
    /// From below.
    pub below: LinearRgb,
}

/// A glowing rectangle, like a window by day or a lamp's shade. It lights and is mirrored by
/// surfaces in front of it and throws no shadows; it is not visible itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    /// Its middle.
    pub center: Vec3,
    /// From the middle to the middle of its right edge.
    pub half_width: Vec3,
    /// From the middle to the middle of its upper edge. The panel shines to where `half_width` ×
    /// `half_height` points.
    pub half_height: Vec3,
    /// The light it gives off.
    pub light: LinearRgb,
}

/// All light in a space.
#[derive(Clone, Debug)]
pub struct Lighting {
    sun: Option<Sun>,
    surroundings: Surroundings,
    panels: Vec<Panel>,
}

/// More panels were given than a space can have.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[error("{0} panels are more than the {max} a space can have", max = Lighting::MAX_PANELS)]
pub struct TooManyPanels(usize);

impl Lighting {
    /// How many panels a space can have.
    pub const MAX_PANELS: usize = 4;

    /// Puts the light of a space together.
    pub fn new(
        sun: Option<Sun>,
        surroundings: Surroundings,
        panels: Vec<Panel>,
    ) -> Result<Self, TooManyPanels> {
        if panels.len() > Self::MAX_PANELS {
            return Err(TooManyPanels(panels.len()));
        }
        Ok(Self {
            sun,
            surroundings,
            panels,
        })
    }

    /// The sun.
    pub fn sun(&self) -> Option<Sun> {
        self.sun
    }

    /// The light from everywhere.
    pub fn surroundings(&self) -> Surroundings {
        self.surroundings
    }

    /// The glowing panels, at most [`Self::MAX_PANELS`].
    pub fn panels(&self) -> &[Panel] {
        &self.panels
    }
}

/// Objects and the light they stand in.
#[derive(Debug)]
pub struct Space {
    objects: Vec<Object>,
    lighting: Lighting,
}

impl Space {
    /// Makes a space.
    pub fn new(objects: Vec<Object>, lighting: Lighting) -> Self {
        Self { objects, lighting }
    }

    /// The objects.
    pub fn objects(&self) -> &[Object] {
        &self.objects
    }

    /// The light.
    pub fn lighting(&self) -> &Lighting {
        &self.lighting
    }

    /// Which of the objects can be seen through, the one farthest from `eye` first: each has to be
    /// drawn over what is visible through it.
    pub fn see_through_from(&self, eye: Vec3) -> Vec<usize> {
        let mut found: Vec<(usize, f32)> = self
            .objects
            .iter()
            .enumerate()
            .filter(|(_, object)| object.material.body.is_see_through())
            .map(|(index, object)| {
                let extent = object.mesh.0.extent.placed(object.placement);
                let middle = (extent.min + extent.max) / 2.;
                (index, middle.distance_squared(eye))
            })
            .collect();
        found.sort_by(|(_, one), (_, other)| other.total_cmp(one));
        found.into_iter().map(|(index, _)| index).collect()
    }

    /// The nearest visible surface `ray` meets.
    pub fn hit(&self, ray: Ray) -> Option<Hit> {
        let mut near: Vec<(f32, usize)> = self
            .objects
            .iter()
            .enumerate()
            .filter(|(_, object)| object.material.body.stops_rays())
            .filter_map(|(index, object)| Some((object.nearest_possible(ray)?, index)))
            .collect();
        near.sort_by(|(one, _), (other, _)| one.total_cmp(other));
        let mut found: Option<Hit> = None;
        for (nearest, object) in near {
            // Nothing in this box or a later one is nearer than what was met already.
            if found.is_some_and(|hit| hit.distance < nearest) {
                break;
            }
            if let Some((distance, uv)) = self.objects[object].meet(ray)
                && found.is_none_or(|hit| (distance, object) < (hit.distance, hit.object))
            {
                found = Some(Hit {
                    object,
                    distance,
                    uv,
                });
            }
        }
        found
    }

    /// Whether its shadows are the same as those of `other`.
    pub fn throws_shadows_like(&self, other: &Self) -> bool {
        fn throwing(space: &Space) -> impl Iterator<Item = (MeshId, Affine3A)> + '_ {
            space
                .objects
                .iter()
                .filter(|object| object.material.throws_shadow)
                .map(|object| (object.mesh.id(), object.placement))
        }
        let towards = |space: &Self| space.lighting.sun.map(Sun::towards);
        towards(self) == towards(other) && throwing(self).eq(throwing(other))
    }

    /// The box around the objects that throw shadows; there is none without such an object.
    pub fn shadow_extent(&self) -> Option<Extent> {
        self.objects
            .iter()
            .filter(|object| object.material.throws_shadow)
            .map(|object| object.mesh.0.extent.placed(object.placement))
            .reduce(Extent::union)
    }
}

/// From where and how a space is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    eye: Vec3,
    /// Turns places in the space into places as seen: x right, y up, looking along -z.
    view: Mat4,
    half_height: f32,
    exposure: f32,
}

impl Camera {
    /// Nothing closer to the eye than this is visible, in meters.
    pub const NEAR: f32 = 0.05;

    /// A camera at `eye` that looks at `target` and sees `field_of_view` radians from the bottom to
    /// the top of its picture. There is none if `target` lies at the eye or straight above or below.
    pub fn new(eye: Vec3, target: Vec3, field_of_view: f32) -> Option<Self> {
        let back = (eye - target).try_normalize()?;
        let right = Vec3::Y.cross(back).try_normalize()?;
        let up = back.cross(right);
        let view = Mat4::from_cols(right.extend(0.), up.extend(0.), back.extend(0.), Vec4::W)
            .transpose()
            * Mat4::from_translation(-eye);
        Some(Self {
            eye,
            view,
            half_height: (field_of_view.clamp(0.01, 3.) / 2.).tan(),
            exposure: 1.,
        })
    }

    /// The same camera with its picture's brightness multiplied by `exposure`.
    pub fn with_exposure(self, exposure: f32) -> Self {
        Self {
            exposure: exposure.max(0.),
            ..self
        }
    }

    /// Where the camera is.
    pub fn eye(self) -> Vec3 {
        self.eye
    }

    /// How much the picture's brightness is multiplied by.
    pub fn exposure(self) -> f32 {
        self.exposure
    }

    /// Turns places in the space into places as seen: x right, y up, looking along -z.
    pub fn view(self) -> Mat4 {
        self.view
    }

    /// Half the picture's width and height at a distance of one meter, for a picture `aspect` times
    /// as wide as high.
    pub fn half_size(self, aspect: f32) -> Vec2 {
        Vec2::new(self.half_height * aspect, self.half_height)
    }

    /// The ray to what is seen at `at` in the picture, x from -1 (left) to 1 and y from -1 (bottom)
    /// to 1. Its direction has a depth of one meter.
    pub fn ray(self, at: Vec2, aspect: f32) -> Ray {
        let seen = (at * self.half_size(aspect)).extend(-1.);
        Ray {
            origin: self.eye,
            // The view only turns and moves, so its transpose turns back.
            direction: glam::Mat3::from_mat4(self.view).transpose() * seen,
        }
    }

    /// Where in the picture `place` is seen, x and y from -1 to 1 within it. There is none for a
    /// place behind the eye.
    pub fn seen_at(self, place: Vec3, aspect: f32) -> Option<Vec2> {
        let seen = self.view.transform_point3(place);
        (seen.z < 0.).then(|| seen.truncate() / -seen.z / self.half_size(aspect))
    }

    /// Turns places as seen into places in the picture. The depth is [`Self::NEAR`] over the
    /// distance: 1 at the nearest, 0 at infinity.
    pub fn projection(self, aspect: f32) -> Mat4 {
        let half = self.half_size(aspect);
        Mat4::from_cols(
            Vec4::new(1. / half.x, 0., 0., 0.),
            Vec4::new(0., 1. / half.y, 0., 0.),
            Vec4::new(0., 0., 0., -1.),
            Vec4::new(0., 0., Self::NEAR, 0.),
        )
    }
}

/// How a space is looked at. While much of the picture moves, a large one is drawn with fewer
/// pixels, so that the movement stays smooth: the eye misses them only once the picture rests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pace {
    /// It rests, or only little in it moves: it is drawn in full sharpness.
    #[default]
    Still,
    /// The viewer moves, or something large does. Whoever paints it has to paint it once more
    /// when it has come to rest.
    Moving,
}

/// A space in a frame's scene.
#[derive(Clone, Debug)]
#[expect(missing_docs)]
pub struct PaintSpace {
    pub order: DrawOrder,
    pub bounds: Bounds<ScaledPixels>,
    pub content_mask: ContentMask<ScaledPixels>,
    pub opacity: f32,
    pub space: Arc<Space>,
    pub camera: Camera,
    pub pace: Pace,
    /// The sheets that were given content.
    pub sheets: Vec<Rc<LaidSheet>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(position: [f32; 3]) -> Vertex {
        Vertex {
            position,
            normal: [0., 0., 1.],
            uv: [0., 0.],
        }
    }

    #[test]
    fn a_mesh_takes_only_whole_triangles_of_its_own_vertices() {
        let corners = || vec![vertex([0.; 3]), vertex([1., 0., 0.]), vertex([0., 1., 0.])];
        assert!(Mesh::new(corners(), vec![0, 1, 2]).is_ok());
        assert_eq!(Mesh::new(corners(), vec![]).unwrap_err(), MeshError::Empty);
        assert_eq!(
            Mesh::new(corners(), vec![0, 1]).unwrap_err(),
            MeshError::IncompleteTriangle(2)
        );
        assert_eq!(
            Mesh::new(corners(), vec![0, 1, 3]).unwrap_err(),
            MeshError::IndexOutOfRange {
                index: 3,
                vertices: 3
            }
        );
    }

    #[test]
    fn the_camera_puts_its_target_in_the_middle_and_nearer_things_at_a_larger_depth() {
        let camera = Camera::new(Vec3::new(1., 2., 3.), Vec3::new(0., 1., 0.), 0.8).unwrap();
        let picture = camera.projection(1.5) * camera.view();
        let target = picture.project_point3(Vec3::new(0., 1., 0.));
        assert!(target.truncate().length() < 1e-5);
        let nearer = picture.project_point3(Vec3::new(0.5, 1.5, 1.5));
        assert!(nearer.z > target.z && target.z > 0.);
        assert!(Camera::new(Vec3::ZERO, Vec3::Y, 0.8).is_none());
    }

    #[test]
    fn a_ray_meets_the_nearest_visible_side_and_tells_the_texture_coordinates() {
        let object = |z: f32, sides| Object {
            mesh: Mesh::rectangle(2., 1.).unwrap(),
            material: Material {
                sides,
                ..Material::matte(LinearRgb::WHITE)
            },
            placement: Affine3A::from_translation(Vec3::new(0., 0., z)),
        };
        let surroundings = Surroundings {
            above: LinearRgb::WHITE,
            around: LinearRgb::WHITE,
            below: LinearRgb::WHITE,
        };
        let space = Space::new(
            vec![
                object(0., Sides::Front),
                object(1., Sides::Front),
                object(-1., Sides::Both),
            ],
            Lighting::new(None, surroundings, vec![]).unwrap(),
        );
        let camera = Camera::new(Vec3::new(0., 0., 5.), Vec3::ZERO, 1.).unwrap();
        let ray = |place: Vec3| camera.ray(camera.seen_at(place, 1.6).unwrap(), 1.6);
        let hit = space.hit(ray(Vec3::new(0.5, 0.25, 1.))).unwrap();
        assert_eq!(hit.object, 1);
        assert!((hit.distance - 4.).abs() < 1e-4);
        assert!((hit.uv - Vec2::new(0.75, 0.25)).length() < 1e-4);
        assert!(space.hit(ray(Vec3::new(1.5, 0., 1.))).is_none());
        // From behind, only the object with two sides is there.
        let back = Ray {
            origin: Vec3::new(0., 0., -5.),
            direction: Vec3::Z,
        };
        assert_eq!(space.hit(back).unwrap().object, 2);
    }

    #[test]
    fn what_can_be_seen_through_is_drawn_from_far_to_near_and_haze_stops_no_ray() {
        let object = |z: f32, body| Object {
            mesh: Mesh::rectangle(2., 1.).unwrap(),
            material: Material {
                body,
                ..Material::matte(LinearRgb::WHITE)
            },
            placement: Affine3A::from_translation(Vec3::new(0., 0., z)),
        };
        let surroundings = Surroundings {
            above: LinearRgb::WHITE,
            around: LinearRgb::WHITE,
            below: LinearRgb::WHITE,
        };
        let half = Opacity::new(0.5);
        let space = Space::new(
            vec![
                object(3., Body::Haze(half)),
                object(0., Body::Solid),
                object(1., Body::Glass(half)),
            ],
            Lighting::new(None, surroundings, vec![]).unwrap(),
        );
        let eye = Vec3::new(0., 0., 5.);
        assert_eq!(space.see_through_from(eye), vec![2, 0]);
        let ray = Ray {
            origin: eye,
            direction: Vec3::NEG_Z,
        };
        assert_eq!(space.hit(ray).unwrap().object, 2);
    }

    #[test]
    fn a_face_follows_the_picture_beyond_its_edges() {
        let turned = Affine3A::from_rotation_y(0.7) * Affine3A::from_translation(Vec3::Y);
        let face = Face::of(&Object {
            mesh: Mesh::rectangle(2., 1.).unwrap(),
            material: Material::matte(LinearRgb::WHITE),
            placement: turned,
        })
        .unwrap();
        let eye = Vec3::new(0.3, 1.2, 4.);
        for uv in [
            Vec2::ZERO,
            Vec2::ONE,
            Vec2::new(0.3, 0.8),
            Vec2::new(1.4, -0.5),
        ] {
            let ray = Ray {
                origin: eye,
                direction: face.place(uv) - eye,
            };
            assert!((face.meet(ray) - uv).length() < 1e-4);
        }
    }

    #[test]
    fn what_throws_no_shadow_does_not_count_for_the_suns_view() {
        let object = |z: f32, throws_shadow| Object {
            mesh: Mesh::rectangle(2., 1.).unwrap(),
            material: Material {
                throws_shadow,
                ..Material::matte(LinearRgb::WHITE)
            },
            placement: Affine3A::from_translation(Vec3::new(0., 0., z)),
        };
        let surroundings = Surroundings {
            above: LinearRgb::WHITE,
            around: LinearRgb::WHITE,
            below: LinearRgb::WHITE,
        };
        let extent = |objects| {
            Space::new(objects, Lighting::new(None, surroundings, vec![]).unwrap()).shadow_extent()
        };
        let wall = extent(vec![object(0., true), object(-20., false)]).unwrap();
        assert_eq!((wall.min().z, wall.max().z), (0., 0.));
        assert!(extent(vec![object(0., false)]).is_none());
    }

    #[test]
    fn only_what_throws_shadows_changes_them() {
        let board = |x: f32, throws_shadow| Object {
            mesh: SHAPE.with(Mesh::clone),
            material: Material {
                throws_shadow,
                ..Material::matte(LinearRgb::WHITE)
            },
            placement: Affine3A::from_translation(Vec3::X * x),
        };
        thread_local!(static SHAPE: Mesh = Mesh::rectangle(1., 1.).unwrap());
        let light = LinearRgb::WHITE;
        let surroundings = Surroundings {
            above: light,
            around: light,
            below: light,
        };
        let space = |towards: Vec3, boards: Vec<Object>| {
            let sun = Sun::new(towards, light, Sun::REAL_RADIUS);
            Space::new(boards, Lighting::new(sun, surroundings, vec![]).unwrap())
        };
        let room = space(Vec3::Y, vec![board(0., true), board(1., false)]);
        let like = |other: Space| room.throws_shadows_like(&other);
        assert!(like(space(
            Vec3::Y,
            vec![board(0., true), board(2., false)]
        )));
        assert!(!like(space(
            Vec3::Y,
            vec![board(0.1, true), board(1., false)]
        )));
        assert!(!like(space(
            Vec3::X,
            vec![board(0., true), board(1., false)]
        )));
    }

    #[test]
    fn the_suns_view_holds_the_whole_extent() {
        let extent = Extent::around([Vec3::new(-2., 0., -1.), Vec3::new(3., 2., 4.)]).unwrap();
        for towards in [Vec3::Y, Vec3::new(-1., 0.6, 0.4), Vec3::NEG_X] {
            let sun = Sun::new(towards, LinearRgb::WHITE, Sun::REAL_RADIUS).unwrap();
            let (view, _) = sun.view_of(extent);
            for corner in extent.corners() {
                let seen = view.project_point3(corner);
                assert!(seen.x.abs() <= 1. && seen.y.abs() <= 1.);
                assert!((0. ..=1.).contains(&seen.z));
            }
        }
    }
}
