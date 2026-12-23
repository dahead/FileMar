//! maynard: draws three-dimensional spaces ([`gpui::space`]). Each space is drawn into a picture of
//! its own before the window's main pass, which then only lays the picture into the window.
//!
//! A picture takes five passes: the sun's view for the shadows, the camera's depths, from these how
//! open each place is to the light from everywhere, a blur of that, and the surfaces themselves with
//! four samples per pixel. The passes about openness work on half the width and height. The last
//! pass first draws only depths, so that surfaces hidden by others are never lit, and what can be
//! seen through comes last, from far to near. In a picture that rests, that is a layer of its own
//! ([`Layers`]), so that steam does not draw the whole room anew. Nothing is drawn again that would
//! look the same: the shadows only when something that throws them changed, the rest only when the
//! space, the camera or the size changed. The lit surfaces take by far the most time, in proportion
//! to the pixels, which is why a large picture has fewer of them while it moves ([`Pace`]).

use bytemuck::{Pod, Zeroable};
use gpui::{
    Bounds, DevicePixels, ScaledPixels, Size,
    space::{
        Camera, DrawnSheet, DrawnSpace, FrameValues, LaidSheet, Layers, Mesh, MeshId, ObjectValues,
        Pace, PaintSpace, Picture, PictureSize, Redraw, SURFACE_ANISOTROPY, SURFACE_SAMPLES,
        SheetId, SheetState, SheetVersions, Sides, Space, Texels, Texture, TextureId, Vertex,
    },
};
use gpui_util::collections::FxHashMap;
use std::{
    mem::{offset_of, size_of},
    num::NonZeroU64,
    rc::Rc,
    sync::Arc,
};
use wgpu::util::DeviceExt as _;

const PICTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const OPENNESS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// `Placement` of `space_picture.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PlacementUniform {
    bounds: [f32; 4],
    mask: [f32; 4],
    window_size: [f32; 2],
    opacity: f32,
    premultiplied: f32,
}

struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

/// One object of a space, ready to draw.
struct Draw {
    mesh: MeshId,
    uniform_offset: u32,
    textures: wgpu::BindGroup,
    sides: Sides,
    throws_shadow: bool,
    is_see_through: bool,
}

/// The elements on a sheet as a texture.
struct SheetPicture {
    size: PictureSize,
    levels: Vec<wgpu::TextureView>,
    whole: wgpu::TextureView,
    drawn: DrawnSheet,
}

/// What stays the same while only the camera moves.
struct Stage {
    space: Arc<Space>,
    /// The sheets that have a picture, and its size, as the textures of the draws refer to them.
    sheets: Vec<(SheetId, PictureSize)>,
    draws: Vec<Draw>,
    shadow_map: wgpu::TextureView,
    shadows_drawn: bool,
}

/// The pictures of one size.
struct Canvas {
    size: PictureSize,
    depth: wgpu::TextureView,
    raw_openness: wgpu::TextureView,
    openness: wgpu::TextureView,
    samples: wgpu::TextureView,
    sample_depth: wgpu::TextureView,
    picture: wgpu::TextureView,
    /// What can be seen through, if it was drawn apart from the rest.
    front: Option<wgpu::TextureView>,
    in_window: wgpu::BindGroup,
    drawn: DrawnSpace,
}

/// One space in the window.
struct View {
    stage: Stage,
    /// The one that is shown comes first. A second one is kept for the time after a movement or for
    /// the next one, since these have other sizes.
    canvases: Vec<Canvas>,
    frame: wgpu::Buffer,
    placement: wgpu::Buffer,
}

struct Layouts {
    /// Only the frame's uniform.
    frame: wgpu::BindGroupLayout,
    openness: wgpu::BindGroupLayout,
    smooth_openness: wgpu::BindGroupLayout,
    surface: wgpu::BindGroupLayout,
    object: wgpu::BindGroupLayout,
    smaller_level: wgpu::BindGroupLayout,
    in_window: wgpu::BindGroupLayout,
}

struct Pipelines {
    shadow_map: wgpu::RenderPipeline,
    depth: wgpu::RenderPipeline,
    openness: wgpu::RenderPipeline,
    smooth_openness: wgpu::RenderPipeline,
    /// Only the depths of the surfaces, for the same pass as they.
    nearest_front: wgpu::RenderPipeline,
    nearest_both: wgpu::RenderPipeline,
    surface_front: wgpu::RenderPipeline,
    surface_both: wgpu::RenderPipeline,
    /// What can be seen through: first the sides that face away, then those in front.
    see_through_back: wgpu::RenderPipeline,
    see_through_front: wgpu::RenderPipeline,
    smaller_color_level: wgpu::RenderPipeline,
    smaller_normal_level: wgpu::RenderPipeline,
    sheet: wgpu::RenderPipeline,
    in_window: wgpu::RenderPipeline,
}

/// The window's main pass, which the pictures are laid into.
#[derive(Clone, Copy)]
pub(crate) struct MainPass {
    pub(crate) color_format: wgpu::TextureFormat,
    pub(crate) blend: wgpu::BlendState,
    pub(crate) premultiplied_alpha: bool,
    pub(crate) depth_format: wgpu::TextureFormat,
    pub(crate) depth_compare: wgpu::CompareFunction,
}

pub(crate) struct SpaceRenderer {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    layouts: Layouts,
    pipelines: Pipelines,
    premultiplied_alpha: bool,
    max_texture_size: u32,
    surface_sampler: wgpu::Sampler,
    shadow_sampler: wgpu::Sampler,
    picture_sampler: wgpu::Sampler,
    plain_picture: wgpu::TextureView,
    /// For a sheet without content, and for a picture without a layer in front.
    black_picture: wgpu::TextureView,
    plain_relief: wgpu::TextureView,
    meshes: FxHashMap<MeshId, GpuMesh>,
    textures: FxHashMap<TextureId, wgpu::TextureView>,
    sheets: FxHashMap<SheetId, SheetPicture>,
    /// The spaces of the last frame in the order they were painted. `None` stands for one without
    /// area.
    views: Vec<Option<View>>,
}

impl SpaceRenderer {
    pub(crate) fn new(
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        main_pass: MainPass,
    ) -> Self {
        let layouts = Layouts::new(&device);
        let pipelines = Pipelines::new(&device, &layouts, main_pass);
        let surface_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("space_surface_sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: SURFACE_ANISOTROPY,
            ..Default::default()
        });
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("space_shadow_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let picture_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("space_picture_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let plain = |label, rgba: [u8; 4]| {
            device
                .create_texture_with_data(
                    &queue,
                    &wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d::default(),
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    },
                    wgpu::util::TextureDataOrder::LayerMajor,
                    &rgba,
                )
                .create_view(&Default::default())
        };
        let max_texture_size = device.limits().max_texture_dimension_2d;
        Self {
            plain_picture: plain("space_plain_picture", [255; 4]),
            black_picture: plain("space_black_picture", [0; 4]),
            plain_relief: plain("space_plain_relief", [128, 128, 255, 255]),
            device,
            queue,
            layouts,
            pipelines,
            premultiplied_alpha: main_pass.premultiplied_alpha,
            max_texture_size,
            surface_sampler,
            shadow_sampler,
            picture_sampler,
            meshes: FxHashMap::default(),
            textures: FxHashMap::default(),
            sheets: FxHashMap::default(),
            views: Vec::new(),
        }
    }

    /// Makes room for the picture of `sheet` and tells whether it has to be drawn. If so, the
    /// caller draws the sheet's scene and hands the result to [`Self::take_sheet_picture`].
    pub(crate) fn update_sheet(
        &mut self,
        sheet: &Rc<LaidSheet>,
        tiles_changed: bool,
    ) -> SheetState {
        let id = sheet.sheet().id();
        let Some(size) = PictureSize::of_sheet(sheet, self.max_texture_size) else {
            log::error!("{sheet:?} has more pixels than the GPU's textures can have");
            self.sheets.remove(&id);
            return SheetState::TooLarge;
        };
        if self
            .sheets
            .get(&id)
            .is_none_or(|picture| picture.size != size)
        {
            self.sheets
                .insert(id, SheetPicture::new(&self.device, size));
        }
        let Some(picture) = self.sheets.get_mut(&id) else {
            return SheetState::Outdated;
        };
        picture.drawn.state(sheet, tiles_changed)
    }

    /// Copies the elements of `sheet`, drawn into `target` like into a window, into its picture.
    pub(crate) fn take_sheet_picture(&mut self, sheet: &Rc<LaidSheet>, target: &wgpu::TextureView) {
        let Some(picture) = self.sheets.get_mut(&sheet.sheet().id()) else {
            return;
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("space_sheet"),
            });
        let pipelines = std::iter::once(&self.pipelines.sheet)
            .chain(std::iter::repeat(&self.pipelines.smaller_color_level));
        let sources = std::iter::once(target).chain(&picture.levels);
        for ((level, source), pipeline) in picture.levels.iter().zip(sources).zip(pipelines) {
            copy_picture(
                &self.device,
                &self.layouts,
                &self.picture_sampler,
                &mut encoder,
                pipeline,
                source,
                level,
            );
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        picture.drawn.set_drawn(sheet);
    }

    /// The sheets of a space that have a picture, with its size and version.
    fn sheet_pictures(
        &self,
        painted: &PaintSpace,
    ) -> impl Iterator<Item = (SheetId, PictureSize, u64)> {
        painted.sheets.iter().filter_map(|sheet| {
            let id = sheet.sheet().id();
            let picture = self.sheets.get(&id)?;
            Some((id, picture.size, picture.drawn.version()))
        })
    }

    /// Draws the pictures of a frame's spaces, as far as they changed, and frees what no space of
    /// the frame uses any more.
    pub(crate) fn draw_pictures(
        &mut self,
        spaces: &[PaintSpace],
        window_size: Size<DevicePixels>,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        let mut old_views = std::mem::take(&mut self.views).into_iter();
        let mut views = Vec::with_capacity(spaces.len());
        for painted in spaces {
            let old = old_views.next().flatten();
            let view = PictureSize::of(painted.bounds, self.max_texture_size)
                .map(|size| self.updated_view(old, painted, size, encoder));
            if let Some(view) = &view {
                self.write_placement(view, painted, window_size);
            }
            views.push(view);
        }
        self.views = views;
        self.free_unused();
        self.sheets
            .retain(|id, _| spaces.iter().any(|painted| painted.has_sheet(*id)));
    }

    /// Lays the picture of the frame's space at `index` into the window's main pass.
    pub(crate) fn lay_into_window(&self, index: usize, pass: &mut wgpu::RenderPass) {
        let view = self.views.get(index).and_then(Option::as_ref);
        if let Some(canvas) = view.and_then(|view| view.canvases.first()) {
            pass.set_pipeline(&self.pipelines.in_window);
            pass.set_bind_group(0, &canvas.in_window, &[]);
            pass.draw(0..4, 0..1);
        }
    }

    fn updated_view(
        &mut self,
        old: Option<View>,
        painted: &PaintSpace,
        size: PictureSize,
        encoder: &mut wgpu::CommandEncoder,
    ) -> View {
        let (sheets, versions): (Vec<_>, Vec<_>) = self
            .sheet_pictures(painted)
            .map(|(id, size, version)| ((id, size), version))
            .unzip();
        let ids: Vec<_> = sheets.iter().map(|(id, _)| *id).collect();
        let versions = SheetVersions::new(&painted.space, ids.into_iter().zip(versions));
        let mut view = match old {
            Some(mut view) => {
                if !Arc::ptr_eq(&view.stage.space, &painted.space) || view.stage.sheets != sheets {
                    let shadow_map = view.stage.shadow_map.clone();
                    let shadows_drawn = view.stage.shadows_drawn
                        && painted.space.throws_shadows_like(&view.stage.space);
                    view.stage = self.stage(&painted.space, sheets, shadow_map, encoder);
                    view.stage.shadows_drawn = shadows_drawn;
                    for canvas in &mut view.canvases {
                        canvas.drawn.forget();
                    }
                }
                view
            }
            None => {
                let shadow_map = target(
                    &self.device,
                    "space_shadow_map",
                    PictureSize::of_shadow_map(self.max_texture_size),
                    DEPTH_FORMAT,
                    1,
                    wgpu::TextureUsages::TEXTURE_BINDING,
                );
                View {
                    stage: self.stage(&painted.space, sheets, shadow_map, encoder),
                    canvases: Vec::new(),
                    frame: self.uniform_buffer::<FrameValues>("space_frame"),
                    placement: self.uniform_buffer::<PlacementUniform>("space_placement"),
                }
            }
        };
        let drawn_size = size.at(painted.pace);
        let sizes = [size.at(Pace::Still), size.at(Pace::Moving)];
        view.canvases.retain(|canvas| sizes.contains(&canvas.size));
        let shown = view
            .canvases
            .iter()
            .position(|canvas| canvas.size == drawn_size);
        let mut canvas = match shown {
            Some(index) => view.canvases.swap_remove(index),
            None => self.canvas(drawn_size, &view.placement),
        };
        let redraw = canvas
            .drawn
            .redraw(&painted.space, painted.camera, painted.pace, versions);
        if redraw != Redraw::Nothing {
            let shadow_map_size = PictureSize::of_shadow_map(self.max_texture_size).width();
            let frame = FrameValues::new(
                &painted.space,
                painted.camera,
                painted.pace,
                drawn_size,
                shadow_map_size,
            );
            self.queue
                .write_buffer(&view.frame, 0, bytemuck::bytes_of(&frame));
            if let Redraw::All(layers) = redraw {
                self.set_layers(&mut canvas, layers, &view.placement);
            }
            self.draw_picture(&mut view, &canvas, redraw, painted.camera, encoder);
        }
        view.canvases.insert(0, canvas);
        view
    }

    /// Makes room for a picture of `size` that goes to `placement` in the window.
    fn canvas(&self, size: PictureSize, placement: &wgpu::Buffer) -> Canvas {
        let device = &self.device;
        let read = wgpu::TextureUsages::TEXTURE_BINDING;
        let none = wgpu::TextureUsages::empty();
        let half = size.half();
        let several = |label, format| target(device, label, size, format, SURFACE_SAMPLES, none);
        let picture = target(device, "space_picture", size, PICTURE_FORMAT, 1, read);
        Canvas {
            size,
            depth: target(device, "space_depth", half, DEPTH_FORMAT, 1, read),
            raw_openness: target(device, "space_raw_openness", half, OPENNESS_FORMAT, 1, read),
            openness: target(device, "space_openness", half, OPENNESS_FORMAT, 1, read),
            samples: several("space_samples", PICTURE_FORMAT),
            sample_depth: several("space_sample_depth", DEPTH_FORMAT),
            in_window: self.in_window_group(&picture, None, placement),
            picture,
            front: None,
            drawn: DrawnSpace::default(),
        }
    }

    /// Gets `canvas` ready for a picture in `layers`.
    fn set_layers(&self, canvas: &mut Canvas, layers: Layers, placement: &wgpu::Buffer) {
        let front = match layers {
            Layers::Together => None,
            Layers::Apart => Some(canvas.front.take().unwrap_or_else(|| {
                target(
                    &self.device,
                    "space_front",
                    canvas.size,
                    PICTURE_FORMAT,
                    1,
                    wgpu::TextureUsages::TEXTURE_BINDING,
                )
            })),
        };
        canvas.in_window = self.in_window_group(&canvas.picture, front.as_ref(), placement);
        canvas.front = front;
    }

    fn stage(
        &mut self,
        space: &Arc<Space>,
        sheets: Vec<(SheetId, PictureSize)>,
        shadow_map: wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Stage {
        let stride = (size_of::<ObjectValues>() as u32)
            .next_multiple_of(self.device.limits().min_uniform_buffer_offset_alignment);
        let mut contents = vec![0; stride as usize * space.objects().len().max(1)];
        for (slot, object) in contents
            .chunks_exact_mut(stride as usize)
            .zip(space.objects())
        {
            slot[..size_of::<ObjectValues>()]
                .copy_from_slice(bytemuck::bytes_of(&ObjectValues::from(object)));
        }
        let uniforms = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("space_objects"),
                contents: &contents,
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let draws = space
            .objects()
            .iter()
            .enumerate()
            .map(|(index, object)| {
                let material = &object.material;
                let relief = material.relief.as_ref().map(|relief| &relief.map.texture);
                for texture in material.still_textures() {
                    self.upload_texture(texture, encoder);
                }
                self.upload_mesh(&object.mesh);
                let uploaded = |texture: Option<&Texture>, plain: &wgpu::TextureView| {
                    texture
                        .and_then(|texture| self.textures.get(&texture.id()))
                        .unwrap_or(plain)
                        .clone()
                };
                let picture = match &material.picture {
                    Some(Picture::Texture(map)) => {
                        uploaded(Some(&map.texture), &self.plain_picture)
                    }
                    Some(Picture::Sheet(sheet)) => sheets
                        .iter()
                        .find(|(id, _)| *id == sheet.id())
                        .and_then(|(id, _)| self.sheets.get(id))
                        .map_or(&self.black_picture, |picture| &picture.whole)
                        .clone(),
                    None => self.plain_picture.clone(),
                };
                Draw {
                    mesh: object.mesh.id(),
                    uniform_offset: index as u32 * stride,
                    textures: bind_group(
                        &self.device,
                        "space_object",
                        &self.layouts.object,
                        &[
                            (
                                0,
                                wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                    buffer: &uniforms,
                                    offset: 0,
                                    size: NonZeroU64::new(size_of::<ObjectValues>() as u64),
                                }),
                            ),
                            (1, view_of(&picture)),
                            (2, view_of(&uploaded(relief, &self.plain_relief))),
                        ],
                    ),
                    sides: object.visible_sides(),
                    throws_shadow: object.material.throws_shadow,
                    is_see_through: material.body.is_see_through(),
                }
            })
            .collect();
        Stage {
            space: Arc::clone(space),
            sheets,
            draws,
            shadow_map,
            shadows_drawn: false,
        }
    }

    fn upload_mesh(&mut self, mesh: &Mesh) {
        let device = &self.device;
        self.meshes.entry(mesh.id()).or_insert_with(|| {
            // SAFETY: `Vertex` is `repr(C)` and holds nothing but `f32`, so it has no padding.
            let vertices = unsafe {
                std::slice::from_raw_parts(
                    mesh.vertices().as_ptr().cast::<u8>(),
                    std::mem::size_of_val(mesh.vertices()),
                )
            };
            let buffer = |label, contents, usage| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents,
                    usage,
                })
            };
            GpuMesh {
                vertices: buffer("space_vertices", vertices, wgpu::BufferUsages::VERTEX),
                indices: buffer(
                    "space_indices",
                    bytemuck::cast_slice(mesh.indices()),
                    wgpu::BufferUsages::INDEX,
                ),
                index_count: mesh.indices().len() as u32,
            }
        });
    }

    /// Uploads a texture and draws its smaller levels, each from the one before.
    fn upload_texture(&mut self, texture: &Texture, encoder: &mut wgpu::CommandEncoder) {
        if self.textures.contains_key(&texture.id()) {
            return;
        }
        let (format, pipeline) = match texture.texels() {
            Texels::Colors => (
                wgpu::TextureFormat::Rgba8UnormSrgb,
                &self.pipelines.smaller_color_level,
            ),
            Texels::Normals => (
                wgpu::TextureFormat::Rgba8Unorm,
                &self.pipelines.smaller_normal_level,
            ),
        };
        let (width, height) = (texture.width(), texture.height());
        if width.max(height) > self.max_texture_size {
            log::error!(
                "a texture of {width} x {height} pixels is larger than the GPU's {}",
                self.max_texture_size
            );
            return;
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let levels = width.max(height).ilog2() + 1;
        let uploaded = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("space_texture"),
            size,
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        self.queue.write_texture(
            uploaded.as_image_copy(),
            texture.rgba(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
            size,
        );
        let level_view = |level| {
            uploaded.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        for level in 1..levels {
            copy_picture(
                &self.device,
                &self.layouts,
                &self.picture_sampler,
                encoder,
                pipeline,
                &level_view(level - 1),
                &level_view(level),
            );
        }
        self.textures
            .insert(texture.id(), uploaded.create_view(&Default::default()));
    }

    /// Draws what `redraw` says of the picture on `canvas`.
    fn draw_picture(
        &self,
        view: &mut View,
        canvas: &Canvas,
        redraw: Redraw,
        camera: Camera,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        let group = |label, layout, more: &[_]| self.frame_group(&view.frame, label, layout, more);
        if redraw != Redraw::SeeThrough {
            let frame = group("space_frame", &self.layouts.frame, &[]);
            self.draw_shadows(&mut view.stage, &frame, encoder);
            self.draw_openness(view, canvas, &frame, encoder);
        }
        let light = group(
            "space_surface",
            &self.layouts.surface,
            &[
                (1, view_of(&view.stage.shadow_map)),
                (2, wgpu::BindingResource::Sampler(&self.shadow_sampler)),
                (3, view_of(&canvas.openness)),
                (4, wgpu::BindingResource::Sampler(&self.surface_sampler)),
                (5, view_of(&canvas.depth)),
                (7, view_of(&view.stage.shadow_map)),
            ],
        );
        // The depths of the solid objects stay for the layer in front of them.
        let store = match canvas.front {
            Some(_) => wgpu::StoreOp::Store,
            None => wgpu::StoreOp::Discard,
        };
        if redraw != Redraw::SeeThrough {
            let depth = (&canvas.sample_depth, wgpu::LoadOp::Clear(0.), store);
            let mut pass = color_pass(
                encoder,
                "space_surfaces",
                &canvas.samples,
                Some(&canvas.picture),
                Some(depth),
            );
            pass.set_bind_group(0, &light, &[]);
            self.draw_objects(&view.stage, &mut pass, |draw| {
                (!draw.is_see_through).then_some(match draw.sides {
                    Sides::Front => &self.pipelines.nearest_front,
                    Sides::Both => &self.pipelines.nearest_both,
                })
            });
            self.draw_objects(&view.stage, &mut pass, |draw| {
                (!draw.is_see_through).then_some(match draw.sides {
                    Sides::Front => &self.pipelines.surface_front,
                    Sides::Both => &self.pipelines.surface_both,
                })
            });
            if canvas.front.is_none() {
                self.draw_see_through(&view.stage, camera, &mut pass);
            }
        }
        if let Some(front) = &canvas.front {
            let depth = (&canvas.sample_depth, wgpu::LoadOp::Load, store);
            let mut pass = color_pass(
                encoder,
                "space_front",
                &canvas.samples,
                Some(front),
                Some(depth),
            );
            pass.set_bind_group(0, &light, &[]);
            self.draw_see_through(&view.stage, camera, &mut pass);
        }
    }

    /// Draws the sun's view, unless that is done.
    fn draw_shadows(
        &self,
        stage: &mut Stage,
        frame: &wgpu::BindGroup,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        if stage.shadows_drawn {
            return;
        }
        let mut pass = depth_pass(encoder, "space_shadow_map", &stage.shadow_map, 1.);
        if stage.space.lighting().sun().is_some() {
            pass.set_bind_group(0, frame, &[]);
            self.draw_objects(stage, &mut pass, |draw| {
                draw.throws_shadow.then_some(&self.pipelines.shadow_map)
            });
        }
        drop(pass);
        stage.shadows_drawn = true;
    }

    /// Binds `more` next to the values of the `frame`.
    fn frame_group(
        &self,
        frame: &wgpu::Buffer,
        label: &str,
        layout: &wgpu::BindGroupLayout,
        more: &[(u32, wgpu::BindingResource)],
    ) -> wgpu::BindGroup {
        let mut entries = vec![(0, frame.as_entire_binding())];
        entries.extend_from_slice(more);
        bind_group(&self.device, label, layout, &entries)
    }

    /// Draws how open each place is to the light from everywhere.
    fn draw_openness(
        &self,
        view: &View,
        canvas: &Canvas,
        frame: &wgpu::BindGroup,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        {
            let mut pass = depth_pass(encoder, "space_depth", &canvas.depth, 0.);
            pass.set_bind_group(0, frame, &[]);
            self.draw_objects(&view.stage, &mut pass, |draw| {
                (!draw.is_see_through).then_some(&self.pipelines.depth)
            });
        }
        {
            let depths = self.frame_group(
                &view.frame,
                "space_openness",
                &self.layouts.openness,
                &[(5, view_of(&canvas.depth))],
            );
            let mut pass = color_pass(encoder, "space_openness", &canvas.raw_openness, None, None);
            pass.set_pipeline(&self.pipelines.openness);
            pass.set_bind_group(0, &depths, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let raw = self.frame_group(
                &view.frame,
                "space_smooth_openness",
                &self.layouts.smooth_openness,
                &[
                    (5, view_of(&canvas.depth)),
                    (6, view_of(&canvas.raw_openness)),
                ],
            );
            let mut pass = color_pass(
                encoder,
                "space_smooth_openness",
                &canvas.openness,
                None,
                None,
            );
            pass.set_pipeline(&self.pipelines.smooth_openness);
            pass.set_bind_group(0, &raw, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Draws what can be seen through, from far to near.
    fn draw_see_through(&self, stage: &Stage, camera: Camera, pass: &mut wgpu::RenderPass) {
        for index in stage.space.see_through_from(camera.eye()) {
            let draw = &stage.draws[index];
            match draw.sides {
                Sides::Front => {}
                Sides::Both => self.draw_object(draw, pass, &self.pipelines.see_through_back),
            }
            self.draw_object(draw, pass, &self.pipelines.see_through_front);
        }
    }

    /// Draws the objects `pipeline` has one for.
    fn draw_objects<'a>(
        &'a self,
        stage: &Stage,
        pass: &mut wgpu::RenderPass,
        pipeline: impl Fn(&Draw) -> Option<&'a wgpu::RenderPipeline>,
    ) {
        for draw in &stage.draws {
            if let Some(pipeline) = pipeline(draw) {
                self.draw_object(draw, pass, pipeline);
            }
        }
    }

    fn draw_object(
        &self,
        draw: &Draw,
        pass: &mut wgpu::RenderPass,
        pipeline: &wgpu::RenderPipeline,
    ) {
        let Some(mesh) = self.meshes.get(&draw.mesh) else {
            return;
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, &draw.textures, &[draw.uniform_offset]);
        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
        pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
    }

    fn write_placement(&self, view: &View, painted: &PaintSpace, window_size: Size<DevicePixels>) {
        let rectangle = |bounds: Bounds<ScaledPixels>| {
            [
                bounds.origin.x.0,
                bounds.origin.y.0,
                bounds.size.width.0,
                bounds.size.height.0,
            ]
        };
        let placement = PlacementUniform {
            bounds: rectangle(painted.bounds),
            mask: rectangle(painted.content_mask.bounds),
            window_size: [window_size.width.0 as f32, window_size.height.0 as f32],
            opacity: painted.opacity,
            premultiplied: f32::from(self.premultiplied_alpha),
        };
        self.queue
            .write_buffer(&view.placement, 0, bytemuck::bytes_of(&placement));
    }

    /// What lays `picture` into the window, with `front` over it.
    fn in_window_group(
        &self,
        picture: &wgpu::TextureView,
        front: Option<&wgpu::TextureView>,
        placement: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        bind_group(
            &self.device,
            "space_in_window",
            &self.layouts.in_window,
            &[
                (0, view_of(picture)),
                (1, wgpu::BindingResource::Sampler(&self.picture_sampler)),
                (2, placement.as_entire_binding()),
                (3, view_of(front.unwrap_or(&self.black_picture))),
            ],
        )
    }

    fn uniform_buffer<T>(&self, label: &str) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: size_of::<T>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn free_unused(&mut self) {
        let objects = || {
            self.views
                .iter()
                .flatten()
                .flat_map(|view| view.stage.space.objects())
        };
        self.meshes
            .retain(|id, _| objects().any(|object| object.mesh.id() == *id));
        self.textures.retain(|id, _| {
            objects().any(|object| {
                object
                    .material
                    .still_textures()
                    .any(|texture| texture.id() == *id)
            })
        });
    }
}

impl SheetPicture {
    fn new(device: &wgpu::Device, size: PictureSize) -> Self {
        let level_count = size.width().max(size.height()).ilog2() + 1;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("space_sheet"),
            size: wgpu::Extent3d {
                width: size.width(),
                height: size.height(),
                depth_or_array_layers: 1,
            },
            mip_level_count: level_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let level = |base_mip_level| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        Self {
            size,
            levels: (0..level_count).map(level).collect(),
            whole: texture.create_view(&Default::default()),
            drawn: DrawnSheet::default(),
        }
    }
}

impl Layouts {
    fn new(device: &wgpu::Device) -> Self {
        let vertex_and_fragment = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let uniform = |binding, size: usize, has_dynamic_offset| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vertex_and_fragment,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset,
                min_binding_size: NonZeroU64::new(size as u64),
            },
            count: None,
        };
        let texture = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: fragment,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler = |binding, kind| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: fragment,
            ty: wgpu::BindingType::Sampler(kind),
            count: None,
        };
        let color = wgpu::TextureSampleType::Float { filterable: true };
        let depth = wgpu::TextureSampleType::Depth;
        let depth_numbers = wgpu::TextureSampleType::Float { filterable: false };
        let filtering = wgpu::SamplerBindingType::Filtering;
        let frame = uniform(0, size_of::<FrameValues>(), false);
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        Self {
            frame: layout("space_frame_layout", &[frame]),
            openness: layout("space_openness_layout", &[frame, texture(5, depth_numbers)]),
            smooth_openness: layout(
                "space_smooth_openness_layout",
                &[frame, texture(5, depth_numbers), texture(6, color)],
            ),
            surface: layout(
                "space_surface_layout",
                &[
                    frame,
                    texture(1, depth),
                    sampler(2, wgpu::SamplerBindingType::Comparison),
                    texture(3, color),
                    sampler(4, filtering),
                    texture(5, depth_numbers),
                    texture(7, depth_numbers),
                ],
            ),
            object: layout(
                "space_object_layout",
                &[
                    uniform(0, size_of::<ObjectValues>(), true),
                    texture(1, color),
                    texture(2, color),
                ],
            ),
            smaller_level: layout(
                "space_smaller_level_layout",
                &[texture(0, color), sampler(1, filtering)],
            ),
            in_window: layout(
                "space_in_window_layout",
                &[
                    texture(0, color),
                    sampler(1, filtering),
                    uniform(2, size_of::<PlacementUniform>(), false),
                    texture(3, color),
                ],
            ),
        }
    }
}

/// What differs between the pipelines.
struct PipelineSpec<'a> {
    label: &'a str,
    module: &'a wgpu::ShaderModule,
    vertex: &'a str,
    fragment: Option<(&'a str, wgpu::ColorTargetState)>,
    layouts: &'a [&'a wgpu::BindGroupLayout],
    vertices: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    topology: wgpu::PrimitiveTopology,
    cull: Option<wgpu::Face>,
    depth: Option<(wgpu::TextureFormat, wgpu::CompareFunction, bool)>,
    samples: u32,
}

impl PipelineSpec<'_> {
    fn build(self, device: &wgpu::Device) -> wgpu::RenderPipeline {
        let layouts: Vec<_> = self.layouts.iter().copied().map(Some).collect();
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(self.label),
            bind_group_layouts: &layouts,
            immediate_size: 0,
        });
        let targets;
        let fragment = match self.fragment {
            Some((entry_point, target)) => {
                targets = [Some(target)];
                Some(wgpu::FragmentState {
                    module: self.module,
                    entry_point: Some(entry_point),
                    targets: &targets,
                    compilation_options: Default::default(),
                })
            }
            None => None,
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(self.label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: self.module,
                entry_point: Some(self.vertex),
                buffers: self.vertices,
                compilation_options: Default::default(),
            },
            fragment,
            primitive: wgpu::PrimitiveState {
                topology: self.topology,
                cull_mode: self.cull,
                ..Default::default()
            },
            depth_stencil: self
                .depth
                .map(|(format, compare, write)| wgpu::DepthStencilState {
                    format,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
            multisample: wgpu::MultisampleState {
                count: self.samples,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        })
    }
}

impl Pipelines {
    fn new(device: &wgpu::Device, layouts: &Layouts, main_pass: MainPass) -> Self {
        let module = |label, source: &'static str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let space = module("space_shaders", include_str!("space.wgsl"));
        let picture = module("space_picture_shaders", include_str!("space_picture.wgsl"));

        let attribute = |format, offset: usize, shader_location| wgpu::VertexAttribute {
            format,
            offset: offset as u64,
            shader_location,
        };
        let attributes = [
            attribute(
                wgpu::VertexFormat::Float32x3,
                offset_of!(Vertex, position),
                0,
            ),
            attribute(wgpu::VertexFormat::Float32x3, offset_of!(Vertex, normal), 1),
            attribute(wgpu::VertexFormat::Float32x2, offset_of!(Vertex, uv), 2),
        ];
        let vertices = |attributes| {
            [Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes,
            })]
        };
        let only_positions = vertices(&attributes[..1]);
        let whole_vertices = vertices(&attributes);
        let opaque = |format: wgpu::TextureFormat| wgpu::ColorTargetState::from(format);

        let depth_only = |label, vertex, compare| {
            PipelineSpec {
                label,
                module: &space,
                vertex,
                fragment: None,
                layouts: &[&layouts.frame, &layouts.object],
                vertices: &only_positions,
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull: None,
                depth: Some((DEPTH_FORMAT, compare, true)),
                samples: 1,
            }
            .build(device)
        };
        let whole_picture = |label, module, vertex, fragment, layout, format| {
            PipelineSpec {
                label,
                module,
                vertex,
                fragment: Some((fragment, opaque(format))),
                layouts: &[layout],
                vertices: &[],
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull: None,
                depth: None,
                samples: 1,
            }
            .build(device)
        };
        let nearest = |label, cull| {
            PipelineSpec {
                label,
                module: &space,
                vertex: "vs_depth",
                fragment: Some((
                    "fs_nothing",
                    wgpu::ColorTargetState {
                        write_mask: wgpu::ColorWrites::empty(),
                        ..opaque(PICTURE_FORMAT)
                    },
                )),
                layouts: &[&layouts.surface, &layouts.object],
                vertices: &only_positions,
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull,
                depth: Some((DEPTH_FORMAT, wgpu::CompareFunction::Greater, true)),
                samples: SURFACE_SAMPLES,
            }
            .build(device)
        };
        let surface = |label, cull| {
            PipelineSpec {
                label,
                module: &space,
                vertex: "vs_surface",
                fragment: Some(("fs_surface", opaque(PICTURE_FORMAT))),
                layouts: &[&layouts.surface, &layouts.object],
                vertices: &whole_vertices,
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull,
                depth: Some((DEPTH_FORMAT, wgpu::CompareFunction::Equal, false)),
                samples: SURFACE_SAMPLES,
            }
            .build(device)
        };
        let see_through = |label, cull| {
            PipelineSpec {
                label,
                module: &space,
                vertex: "vs_surface",
                fragment: Some((
                    "fs_surface",
                    wgpu::ColorTargetState {
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        ..opaque(PICTURE_FORMAT)
                    },
                )),
                layouts: &[&layouts.surface, &layouts.object],
                vertices: &whole_vertices,
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull: Some(cull),
                depth: Some((DEPTH_FORMAT, wgpu::CompareFunction::Greater, false)),
                samples: SURFACE_SAMPLES,
            }
            .build(device)
        };
        let smaller_level = |label, format| {
            whole_picture(
                label,
                &picture,
                "vs_smaller_level",
                "fs_smaller_level",
                &layouts.smaller_level,
                format,
            )
        };
        Self {
            shadow_map: depth_only(
                "space_shadow_map",
                "vs_shadow_map",
                wgpu::CompareFunction::Less,
            ),
            depth: depth_only("space_depth", "vs_depth", wgpu::CompareFunction::Greater),
            openness: whole_picture(
                "space_openness",
                &space,
                "vs_whole_picture",
                "fs_openness",
                &layouts.openness,
                OPENNESS_FORMAT,
            ),
            smooth_openness: whole_picture(
                "space_smooth_openness",
                &space,
                "vs_whole_picture",
                "fs_smooth_openness",
                &layouts.smooth_openness,
                OPENNESS_FORMAT,
            ),
            nearest_front: nearest("space_nearest_front", Some(wgpu::Face::Back)),
            nearest_both: nearest("space_nearest_both", None),
            surface_front: surface("space_surface_front", Some(wgpu::Face::Back)),
            surface_both: surface("space_surface_both", None),
            see_through_back: see_through("space_see_through_back", wgpu::Face::Front),
            see_through_front: see_through("space_see_through_front", wgpu::Face::Back),
            smaller_color_level: smaller_level(
                "space_smaller_color_level",
                wgpu::TextureFormat::Rgba8UnormSrgb,
            ),
            smaller_normal_level: smaller_level(
                "space_smaller_normal_level",
                wgpu::TextureFormat::Rgba8Unorm,
            ),
            sheet: whole_picture(
                "space_sheet",
                &picture,
                "vs_smaller_level",
                "fs_sheet",
                &layouts.smaller_level,
                wgpu::TextureFormat::Rgba8UnormSrgb,
            ),
            in_window: PipelineSpec {
                label: "space_in_window",
                module: &picture,
                vertex: "vs_in_window",
                fragment: Some((
                    "fs_in_window",
                    wgpu::ColorTargetState {
                        format: main_pass.color_format,
                        blend: Some(main_pass.blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    },
                )),
                layouts: &[&layouts.in_window],
                vertices: &[],
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                cull: None,
                depth: Some((main_pass.depth_format, main_pass.depth_compare, false)),
                samples: 1,
            }
            .build(device),
        }
    }
}

fn target(
    device: &wgpu::Device,
    label: &str,
    size: PictureSize,
    format: wgpu::TextureFormat,
    sample_count: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size.width(),
                height: size.height(),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: usage | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&Default::default())
}

/// Fills `target` with `source` through one of the pipelines that take only a picture.
fn copy_picture(
    device: &wgpu::Device,
    layouts: &Layouts,
    sampler: &wgpu::Sampler,
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::RenderPipeline,
    source: &wgpu::TextureView,
    target: &wgpu::TextureView,
) {
    let source = bind_group(
        device,
        "space_copied_picture",
        &layouts.smaller_level,
        &[
            (0, view_of(source)),
            (1, wgpu::BindingResource::Sampler(sampler)),
        ],
    );
    let mut pass = color_pass(encoder, "space_copied_picture", target, None, None);
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &source, &[]);
    pass.draw(0..3, 0..1);
}

fn view_of(view: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::TextureView(view)
}

fn bind_group(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    entries: &[(u32, wgpu::BindingResource)],
) -> wgpu::BindGroup {
    let entries: Vec<_> = entries
        .iter()
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding: *binding,
            resource: resource.clone(),
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &entries,
    })
}

fn depth_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    label: &str,
    depth: &wgpu::TextureView,
    farthest: f32,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(farthest),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}

/// A pass that starts with an empty picture. With `resolved`, the samples in `color` are averaged
/// into it and then dropped. `depth` says what the depths start from and whether they are kept.
fn color_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    label: &str,
    color: &wgpu::TextureView,
    resolved: Option<&wgpu::TextureView>,
    depth: Option<(&wgpu::TextureView, wgpu::LoadOp<f32>, wgpu::StoreOp)>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: color,
            resolve_target: resolved,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: if resolved.is_some() {
                    wgpu::StoreOp::Discard
                } else {
                    wgpu::StoreOp::Store
                },
            },
            depth_slice: None,
        })],
        depth_stencil_attachment: depth.map(|(view, load, store)| {
            wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(wgpu::Operations { load, store }),
                stencil_ops: None,
            }
        }),
        ..Default::default()
    })
}
