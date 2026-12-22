//! Reads 3D models from binary glTF files (`.glb`) into objects for a [`gpui::space::Space`].
//!
//! It reads meshes of triangles with their placement in the model, and materials with color,
//! picture, normal map, metalness, roughness and a clear coat (`KHR_materials_clearcoat`). Blended
//! materials and those that let light through (`KHR_materials_transmission`) become glass, which
//! throws no shadow. What a space cannot show, like animation of bones, is an error instead of a
//! model that looks wrong.

use std::collections::HashMap;

use gltf::image::Source;
use gpui::space::{
    Body, Coat, LinearRgb, Material, Mesh, MeshError, Object, Opacity, Picture, Relief, Sides,
    Texels, Texture, TextureError, TextureMap, Vertex,
    glam::{Affine2, Affine3A, Mat4, Vec2, Vec3},
};
use thiserror::Error;

/// Why a file is not a model a space can show.
#[derive(Debug, Error)]
pub enum LoadError {
    /// The file is no valid glTF.
    #[error("not a valid glTF file: {0}")]
    Invalid(#[from] gltf::Error),
    /// The file refers to other files instead of holding everything itself.
    #[error("the model keeps its data outside the file")]
    OutsideData,
    /// The model uses something a space cannot show.
    #[error("a space cannot show {0}")]
    Unsupported(Unsupported),
    /// A mesh has no positions.
    #[error("a mesh has no positions")]
    NoPositions,
    /// A mesh is broken.
    #[error(transparent)]
    Mesh(#[from] MeshError),
    /// A picture cannot be read.
    #[error("a picture cannot be read: {0}")]
    Picture(#[from] image::ImageError),
    /// A picture has an impossible size.
    #[error(transparent)]
    Texture(#[from] TextureError),
}

/// Something glTF knows and a space does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum Unsupported {
    /// Lines, points or strips instead of single triangles.
    #[error("meshes of anything but single triangles")]
    Topology,
    /// Materials with holes where their picture is transparent.
    #[error("materials with cut-out holes")]
    Holes,
    /// Pictures of how much light goes through.
    #[error("textures for transmission")]
    TransmissionTexture,
    /// Materials that glow.
    #[error("glowing materials")]
    Glow,
    /// Pictures of metalness and roughness.
    #[error("textures for metalness and roughness")]
    MetalnessTexture,
    /// Textures that use another set of coordinates than the first.
    #[error("a second set of texture coordinates")]
    SecondUvSet,
    /// Meshes bent by bones.
    #[error("skinned meshes")]
    Skin,
}

/// Reads the objects of the default scene of a `.glb` file, placed as they are in the model.
pub fn load(glb: &[u8]) -> Result<Vec<Object>, LoadError> {
    let model = gltf::Gltf::from_slice(glb)?;
    let scene = model
        .default_scene()
        .or_else(|| model.scenes().next())
        .into_iter();
    let mut loader = Loader {
        blob: model.blob.as_deref().unwrap_or_default(),
        textures: HashMap::new(),
        objects: Vec::new(),
    };
    for node in scene.flat_map(|scene| scene.nodes()) {
        loader.add_node(&node, Affine3A::IDENTITY)?;
    }
    Ok(loader.objects)
}

struct Loader<'a> {
    blob: &'a [u8],
    /// Several materials may share a picture.
    textures: HashMap<(usize, Texels), Texture>,
    objects: Vec<Object>,
}

impl Loader<'_> {
    fn add_node(&mut self, node: &gltf::Node, parent: Affine3A) -> Result<(), LoadError> {
        if node.skin().is_some() {
            return Err(LoadError::Unsupported(Unsupported::Skin));
        }
        let own = Mat4::from_cols_array_2d(&node.transform().matrix());
        let placement = parent * Affine3A::from_mat4(own);
        for primitive in node.mesh().iter().flat_map(|mesh| mesh.primitives()) {
            let object = Object {
                mesh: self.mesh(&primitive)?,
                material: self.material(&primitive.material())?,
                placement,
            };
            self.objects.push(object);
        }
        node.children()
            .try_for_each(|child| self.add_node(&child, placement))
    }

    fn mesh(&self, primitive: &gltf::Primitive) -> Result<Mesh, LoadError> {
        if primitive.mode() != gltf::mesh::Mode::Triangles {
            return Err(LoadError::Unsupported(Unsupported::Topology));
        }
        let reader = primitive.reader(|buffer| match buffer.source() {
            gltf::buffer::Source::Bin => Some(self.blob),
            gltf::buffer::Source::Uri(_) => None,
        });
        let positions: Vec<[f32; 3]> = reader
            .read_positions()
            .ok_or(LoadError::NoPositions)?
            .collect();
        let indices: Vec<u32> = match reader.read_indices() {
            Some(indices) => indices.into_u32().collect(),
            None => (0..positions.len() as u32).collect(),
        };
        let normals = match reader.read_normals() {
            Some(normals) => normals.collect(),
            None => smooth_normals(&positions, &indices),
        };
        let uvs: Vec<[f32; 2]> = match reader.read_tex_coords(0) {
            Some(uvs) => uvs.into_f32().collect(),
            None => vec![[0.; 2]; positions.len()],
        };
        let vertices = positions
            .into_iter()
            .zip(normals)
            .zip(uvs)
            .map(|((position, normal), uv)| Vertex {
                position,
                normal,
                uv,
            })
            .collect();
        Ok(Mesh::new(vertices, indices)?)
    }

    fn material(&mut self, material: &gltf::Material) -> Result<Material, LoadError> {
        let surface = material.pbr_metallic_roughness();
        let transmission = material.extension_value("KHR_materials_transmission");
        let unsupported = [
            (
                material.alpha_mode() == gltf::material::AlphaMode::Mask,
                Unsupported::Holes,
            ),
            (
                transmission.is_some_and(|through| through.get("transmissionTexture").is_some()),
                Unsupported::TransmissionTexture,
            ),
            (
                material.emissive_factor() != [0.; 3] || material.emissive_texture().is_some(),
                Unsupported::Glow,
            ),
            (
                surface.metallic_roughness_texture().is_some(),
                Unsupported::MetalnessTexture,
            ),
        ];
        if let Some((_, what)) = unsupported.into_iter().find(|(found, _)| *found) {
            return Err(LoadError::Unsupported(what));
        }
        let [red, green, blue, alpha] = surface.base_color_factor();
        let transmitted = transmission.map_or(0., |through| number(through, "transmissionFactor"));
        let body = match material.alpha_mode() {
            gltf::material::AlphaMode::Blend => {
                Body::Glass(Opacity::new(alpha * (1. - transmitted)))
            }
            _ if transmitted > 0. => Body::Glass(Opacity::new(1. - transmitted)),
            _ => Body::Solid,
        };
        let picture = surface
            .base_color_texture()
            .map(|info| {
                self.map(
                    &info.texture(),
                    info.tex_coord(),
                    info.texture_transform(),
                    Texels::Colors,
                )
                .map(Picture::Texture)
            })
            .transpose()?;
        let relief = material
            .normal_texture()
            .map(|normals| {
                let map = self.map(
                    &normals.texture(),
                    normals.tex_coord(),
                    // The `gltf` crate reads the transform of a normal map only as raw JSON.
                    None,
                    Texels::Normals,
                )?;
                let placement = normals
                    .extension_value("KHR_texture_transform")
                    .map_or(Affine2::IDENTITY, uv_placement_from_json);
                Ok::<_, LoadError>(Relief {
                    map: TextureMap { placement, ..map },
                    depth: normals.scale(),
                })
            })
            .transpose()?;
        let coat = material
            .extension_value("KHR_materials_clearcoat")
            .map(|coat| Coat {
                strength: number(coat, "clearcoatFactor"),
                roughness: number(coat, "clearcoatRoughnessFactor"),
            })
            .filter(|coat| coat.strength > 0.);
        Ok(Material {
            body,
            color: LinearRgb::new(red, green, blue),
            picture,
            glow: LinearRgb::BLACK,
            relief,
            metalness: surface.metallic_factor(),
            roughness: surface.roughness_factor(),
            coat,
            sides: if material.double_sided() {
                Sides::Both
            } else {
                Sides::Front
            },
            throws_shadow: !body.is_see_through(),
        })
    }

    fn map(
        &mut self,
        texture: &gltf::Texture,
        uv_set: u32,
        transform: Option<gltf::texture::TextureTransform>,
        texels: Texels,
    ) -> Result<TextureMap, LoadError> {
        let moved_set = transform
            .as_ref()
            .and_then(|transform| transform.tex_coord());
        if moved_set.unwrap_or(uv_set) != 0 {
            return Err(LoadError::Unsupported(Unsupported::SecondUvSet));
        }
        let placement = transform.map_or(Affine2::IDENTITY, |transform| {
            uv_placement(transform.offset(), transform.rotation(), transform.scale())
        });
        let picture = texture.source();
        let key = (picture.index(), texels);
        if let Some(texture) = self.textures.get(&key) {
            return Ok(TextureMap {
                texture: texture.clone(),
                placement,
            });
        }
        let Source::View { view, .. } = picture.source() else {
            return Err(LoadError::OutsideData);
        };
        let bytes = self
            .blob
            .get(view.offset()..view.offset() + view.length())
            .ok_or(LoadError::OutsideData)?;
        let pixels = image::load_from_memory(bytes)?.into_rgba8();
        let (width, height) = pixels.dimensions();
        let texture = Texture::new(texels, width, height, pixels.into_raw())?;
        self.textures.insert(key, texture.clone());
        Ok(TextureMap { texture, placement })
    }
}

fn number(object: &gltf::json::Value, key: &str) -> f32 {
    object
        .get(key)
        .and_then(gltf::json::Value::as_f64)
        .unwrap_or_default() as f32
}

fn uv_placement(offset: [f32; 2], rotation: f32, scale: [f32; 2]) -> Affine2 {
    // glTF turns counter-clockwise with v pointing down, which is clockwise in its numbers.
    Affine2::from_scale_angle_translation(Vec2::from(scale), -rotation, Vec2::from(offset))
}

fn uv_placement_from_json(transform: &gltf::json::Value) -> Affine2 {
    let pair = |key: &str, default: f32| {
        let part = |index: usize| {
            transform
                .get(key)
                .and_then(|pair| pair.get(index))
                .and_then(gltf::json::Value::as_f64)
                .map_or(default, |value| value as f32)
        };
        [part(0), part(1)]
    };
    uv_placement(
        pair("offset", 0.),
        number(transform, "rotation"),
        pair("scale", 1.),
    )
}

/// The direction each corner faces, as the mean of the triangles that share it.
fn smooth_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut sums = vec![Vec3::ZERO; positions.len()];
    for triangle in indices.chunks_exact(3) {
        let corners = [triangle[0], triangle[1], triangle[2]].map(|index| index as usize);
        // An index past the end is reported when the mesh is made.
        if corners.iter().any(|&corner| corner >= positions.len()) {
            continue;
        }
        let [a, b, c] = corners.map(|corner| Vec3::from(positions[corner]));
        let facing = (b - a).cross(c - a);
        for corner in corners {
            sums[corner] += facing;
        }
    }
    sums.into_iter()
        .map(|sum| sum.normalize_or(Vec3::Y).to_array())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_keeps_its_parts_and_materials() {
        let cup = load(include_bytes!("../examples/office/mug.glb")).unwrap();
        assert_eq!(cup.len(), 4);
        assert_eq!(
            cup.iter()
                .filter(|part| part.material.coat.is_some())
                .count(),
            3
        );

        let board = load(include_bytes!("../examples/office/pinboard.glb")).unwrap();
        let cork = board
            .iter()
            .find_map(|part| part.material.relief.as_ref())
            .unwrap();
        assert_eq!(cork.map.texture.texels(), Texels::Normals);
        assert_eq!(
            cork.map.placement.transform_vector2(Vec2::ONE),
            Vec2::new(2.2, 1.3)
        );
    }

    #[test]
    fn a_broken_file_is_an_error() {
        assert!(matches!(load(b"no model"), Err(LoadError::Invalid(_))));
    }
}
