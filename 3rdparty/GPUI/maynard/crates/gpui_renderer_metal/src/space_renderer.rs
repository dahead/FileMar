//! maynard: draws three-dimensional spaces ([`gpui::space`]). Each space is drawn into a picture of
//! its own before the window's frame, which then only lays the picture into the window.
//!
//! A picture takes five passes: the sun's view for the shadows, the camera's depths, from these how
//! open each place is to the light from everywhere, a blur of that, and the surfaces themselves with
//! several samples per pixel. The passes about openness work on half the width and height. The last
//! pass first draws only depths, so that surfaces hidden by others are never lit, and what can be
//! seen through comes last, from far to near. In a picture that rests, that is a layer of its own
//! ([`Layers`]), so that steam does not draw the whole room anew. Nothing is drawn again that would
//! look the same: the shadows only when something that throws them changed, the rest only when the
//! space, the camera, the size or a sheet changed. The lit surfaces take by far the most time, in
//! proportion to the pixels, which is why a large picture has fewer of them while it moves
//! ([`Pace`]).
//!
//! The values of the camera and of the objects are small enough for Metal to copy them into the
//! commands, so no buffer is shared with a frame that is still being drawn.

use std::{mem::size_of_val, ptr::NonNull, rc::Rc, sync::Arc};

use anyhow::{Context as _, Result};
use gpui::{
    Bounds, ScaledPixels,
    space::{
        Camera, DrawnSheet, DrawnSpace, FrameValues, LaidSheet, Layers, Mesh, MeshId, ObjectValues,
        Pace, PaintSpace, Picture, PictureSize, Redraw, SURFACE_ANISOTROPY, SURFACE_SAMPLES,
        SheetId, SheetState, SheetVersions, Sides, Space, Texels, Texture, TextureId,
    },
};
use gpui_util::collections::FxHashMap;
use objc2::{Message, rc::Retained, runtime::ProtocolObject};
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBlendFactor, MTLBlitCommandEncoder, MTLBuffer, MTLClearColor, MTLColorWriteMask,
    MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLCompareFunction, MTLCullMode,
    MTLDepthStencilDescriptor, MTLDepthStencilState, MTLDevice, MTLIndexType, MTLLibrary,
    MTLLoadAction, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRenderCommandEncoder,
    MTLRenderPassDescriptor, MTLRenderPipelineDescriptor, MTLRenderPipelineState,
    MTLResourceOptions, MTLSamplerAddressMode, MTLSamplerDescriptor, MTLSamplerMinMagFilter,
    MTLSamplerMipFilter, MTLSamplerState, MTLSize, MTLStorageMode, MTLStoreAction, MTLTexture,
    MTLTextureDescriptor, MTLTextureType, MTLTextureUsage, MTLWinding,
};

use crate::{metal_atlas::MAX_TEXTURE_SIZE, metal_renderer::build_pipeline_state};

type GpuTexture = Retained<ProtocolObject<dyn MTLTexture>>;
type GpuBuffer = Retained<ProtocolObject<dyn MTLBuffer>>;

const PICTURE_FORMAT: MTLPixelFormat = MTLPixelFormat::RGBA8Unorm;
const OPENNESS_FORMAT: MTLPixelFormat = MTLPixelFormat::R8Unorm;
const DEPTH_FORMAT: MTLPixelFormat = MTLPixelFormat::Depth32Float;
/// Holds light: smaller levels are averages of it.
const SHEET_FORMAT: MTLPixelFormat = MTLPixelFormat::RGBA8Unorm_sRGB;

/// Farthest away in the sun's view, where the depth grows with the distance.
const FARTHEST_FROM_SUN: f64 = 1.;
/// Farthest away in the camera's view, where the depth shrinks with the distance.
const FARTHEST_FROM_EYE: f64 = 0.;

const NOTHING_DRAWN: MTLClearColor = MTLClearColor {
    red: 0.,
    green: 0.,
    blue: 0.,
    alpha: 0.,
};

/// The buffer slots of `space.metal`. The window's own pass keeps the values all its shaders share
/// in the first ones, so what is used there comes after these.
#[repr(C)]
enum SpaceInputIndex {
    Frame = 0,
    Object = 1,
    Corners = 2,
    Placement = 3,
}

/// The texture slots of `space.metal`.
#[repr(C)]
enum SpaceTextureIndex {
    Picture = 0,
    Relief = 1,
    Shadows = 2,
    Openness = 3,
    Depths = 4,
    Front = 5,
}

/// Where in the window a picture lies.
#[repr(C)]
struct SpacePlacement {
    bounds: Bounds<ScaledPixels>,
    mask: Bounds<ScaledPixels>,
    opacity: f32,
}

struct GpuMesh {
    vertices: GpuBuffer,
    indices: GpuBuffer,
    index_count: usize,
}

/// One object of a space, ready to draw.
struct Draw {
    mesh: MeshId,
    values: ObjectValues,
    picture: GpuTexture,
    relief: GpuTexture,
    sides: Sides,
    throws_shadow: bool,
    is_see_through: bool,
}

/// The elements on a sheet as a texture with smaller levels.
struct SheetPicture {
    size: PictureSize,
    texture: GpuTexture,
    drawn: DrawnSheet,
}

/// What stays the same while only the camera moves.
struct Stage {
    space: Arc<Space>,
    /// The sheets that have a picture, and its size, as the textures of the draws refer to them.
    sheets: Vec<(SheetId, PictureSize)>,
    draws: Vec<Draw>,
    shadows_drawn: bool,
}

/// The pictures of one size.
struct Canvas {
    size: PictureSize,
    depth: GpuTexture,
    raw_openness: GpuTexture,
    openness: GpuTexture,
    samples: GpuTexture,
    sample_depth: GpuTexture,
    picture: GpuTexture,
    /// What can be seen through, if it was drawn apart from the rest.
    front: Option<GpuTexture>,
    drawn: DrawnSpace,
}

/// One space in the window.
struct View {
    stage: Stage,
    /// The one that is shown comes first. A second one is kept for the time after a movement or for
    /// the next one, since these have other sizes.
    canvases: Vec<Canvas>,
    shadow_map: GpuTexture,
    placement: SpacePlacement,
}

/// Shaders and the fixed steps around them.
struct Pipeline {
    state: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    /// Without one, the pass must have no depths.
    depth: Option<Retained<ProtocolObject<dyn MTLDepthStencilState>>>,
    hidden: MTLCullMode,
}

struct Pipelines {
    shadow_map: Pipeline,
    depth: Pipeline,
    openness: Pipeline,
    smooth_openness: Pipeline,
    /// Only the depths of the surfaces, for the same pass as they.
    nearest_front: Pipeline,
    nearest_both: Pipeline,
    surface_front: Pipeline,
    surface_both: Pipeline,
    /// What can be seen through: first the sides that face away, then those in front.
    see_through_back: Pipeline,
    see_through_front: Pipeline,
    sheet: Pipeline,
    /// Belongs to the window's pass, which has its own depths and shows all sides.
    in_window: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
}

/// Draws the spaces of one window.
pub(crate) struct SpaceRenderer {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    is_apple_gpu: bool,
    pipelines: Pipelines,
    surface_sampler: Retained<ProtocolObject<dyn MTLSamplerState>>,
    plain_picture: GpuTexture,
    /// For a sheet without content, and for a picture without a layer in front.
    black_picture: GpuTexture,
    plain_relief: GpuTexture,
    meshes: FxHashMap<MeshId, GpuMesh>,
    textures: FxHashMap<TextureId, GpuTexture>,
    sheets: FxHashMap<SheetId, SheetPicture>,
    /// The spaces of the last frame in the order they were painted. `None` stands for one without
    /// area.
    views: Vec<Option<View>>,
}

impl SpaceRenderer {
    pub(crate) fn new(
        device: &ProtocolObject<dyn MTLDevice>,
        library: &ProtocolObject<dyn MTLLibrary>,
        command_queue: &ProtocolObject<dyn MTLCommandQueue>,
        is_apple_gpu: bool,
    ) -> Result<Self> {
        let command_buffer = command_queue
            .commandBuffer()
            .context("creating a command buffer for a space's plain textures")?;
        let plain = |rgba: [u8; 4]| {
            uploaded_texture(device, &command_buffer, (1, 1), PICTURE_FORMAT, &rgba)
        };
        let renderer = Self {
            pipelines: Pipelines::new(device, library)
                .context("creating the pipelines for spaces")?,
            surface_sampler: surface_sampler(device)?,
            plain_picture: plain([255; 4])?,
            black_picture: plain([0; 4])?,
            plain_relief: plain([128, 128, 255, 255])?,
            device: device.retain(),
            is_apple_gpu,
            meshes: FxHashMap::default(),
            textures: FxHashMap::default(),
            sheets: FxHashMap::default(),
            views: Vec::new(),
        };
        command_buffer.commit();
        Ok(renderer)
    }

    /// Makes room for the picture of `sheet` and tells whether it has to be drawn. If so, the
    /// caller draws the sheet's scene and hands the result to [`Self::take_sheet_picture`].
    pub(crate) fn update_sheet(
        &mut self,
        sheet: &Rc<LaidSheet>,
        tiles_changed: bool,
    ) -> Result<SheetState> {
        let id = sheet.sheet().id();
        let Some(size) = PictureSize::of_sheet(sheet, max_texture_size()) else {
            log::error!("{sheet:?} has more pixels than the GPU's textures can have");
            self.sheets.remove(&id);
            return Ok(SheetState::TooLarge);
        };
        match self.sheets.get_mut(&id) {
            Some(picture) if picture.size == size => Ok(picture.drawn.state(sheet, tiles_changed)),
            _ => {
                self.sheets
                    .insert(id, SheetPicture::new(&self.device, size)?);
                Ok(SheetState::Outdated)
            }
        }
    }

    /// Copies the elements of `sheet`, which `command_buffer` draws like a window into `drawn`,
    /// into its picture.
    pub(crate) fn take_sheet_picture(
        &mut self,
        sheet: &Rc<LaidSheet>,
        drawn: &ProtocolObject<dyn MTLTexture>,
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
    ) -> Result<()> {
        let Some(picture) = self.sheets.get_mut(&sheet.sheet().id()) else {
            return Ok(());
        };
        {
            let pass = Pass::begin(command_buffer, Some(Colors::kept(&picture.texture)), None)?;
            pass.read(SpaceTextureIndex::Picture, drawn);
            pass.draw_whole_picture(&self.pipelines.sheet);
        }
        draw_smaller_levels(command_buffer, &picture.texture)?;
        picture.drawn.set_drawn(sheet);
        Ok(())
    }

    /// Draws the pictures of a frame's spaces, as far as they changed, and frees what no space of
    /// the frame uses any more. After an error the renderer must not be used again, since what it
    /// holds may not have been drawn.
    pub(crate) fn draw_pictures(
        &mut self,
        spaces: &[PaintSpace],
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
    ) -> Result<()> {
        let mut old_views = std::mem::take(&mut self.views).into_iter();
        self.views = spaces
            .iter()
            .map(|painted| {
                let old = old_views.next().flatten();
                PictureSize::of(painted.bounds, max_texture_size())
                    .map(|size| self.updated_view(old, painted, size, command_buffer))
                    .transpose()
            })
            .collect::<Result<_>>()?;
        self.free_unused();
        self.sheets
            .retain(|id, _| spaces.iter().any(|painted| painted.has_sheet(*id)));
        Ok(())
    }

    /// Lays the picture of the frame's space at `index` into the window, whose pass `encoder`
    /// writes.
    pub(crate) fn lay_into_window(
        &self,
        index: usize,
        encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>,
    ) {
        let Some(Some(view)) = self.views.get(index) else {
            return;
        };
        let Some(canvas) = view.canvases.first() else {
            return;
        };
        let front = canvas.front.as_ref().unwrap_or(&self.black_picture);
        encoder.setRenderPipelineState(&self.pipelines.in_window);
        // SAFETY: Metal copies the placement, which matches the shaders' `SpacePlacement`, and
        // retains the textures. The vertex shader makes up the four corners.
        unsafe {
            encoder.setVertexBytes_length_atIndex(
                NonNull::from(&view.placement).cast(),
                size_of_val(&view.placement),
                SpaceInputIndex::Placement as usize,
            );
            encoder.setFragmentBytes_length_atIndex(
                NonNull::from(&view.placement).cast(),
                size_of_val(&view.placement),
                SpaceInputIndex::Placement as usize,
            );
            encoder.setFragmentTexture_atIndex(
                Some(&canvas.picture),
                SpaceTextureIndex::Picture as usize,
            );
            encoder.setFragmentTexture_atIndex(Some(front), SpaceTextureIndex::Front as usize);
            encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, 0, 4);
        }
    }

    fn updated_view(
        &mut self,
        old: Option<View>,
        painted: &PaintSpace,
        size: PictureSize,
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
    ) -> Result<View> {
        let (sheets, versions): (Vec<_>, Vec<_>) = painted
            .sheets
            .iter()
            .filter_map(|sheet| {
                let id = sheet.sheet().id();
                let picture = self.sheets.get(&id)?;
                Some(((id, picture.size), (id, picture.drawn.version())))
            })
            .unzip();
        let versions = SheetVersions::new(&painted.space, versions);
        let shadow_map_size = PictureSize::of_shadow_map(max_texture_size());
        let placement = SpacePlacement {
            bounds: painted.bounds,
            mask: painted.content_mask.bounds,
            opacity: painted.opacity,
        };
        let mut view = match old {
            Some(mut view) => {
                if !Arc::ptr_eq(&view.stage.space, &painted.space) || view.stage.sheets != sheets {
                    let shadows_drawn = view.stage.shadows_drawn
                        && painted.space.throws_shadows_like(&view.stage.space);
                    view.stage = self.stage(&painted.space, sheets, command_buffer)?;
                    view.stage.shadows_drawn = shadows_drawn;
                    for canvas in &mut view.canvases {
                        canvas.drawn.forget();
                    }
                }
                View { placement, ..view }
            }
            None => View {
                stage: self.stage(&painted.space, sheets, command_buffer)?,
                canvases: Vec::new(),
                shadow_map: TextureSpec::drawn(shadow_map_size, DEPTH_FORMAT)
                    .create(&self.device)?,
                placement,
            },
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
            None => Canvas::new(&self.device, drawn_size, self.is_apple_gpu)?,
        };
        let redraw = canvas
            .drawn
            .redraw(&painted.space, painted.camera, painted.pace, versions);
        if redraw != Redraw::Nothing {
            let frame = FrameValues::new(
                &painted.space,
                painted.camera,
                painted.pace,
                drawn_size,
                shadow_map_size.width(),
            );
            if let Redraw::All(layers) = redraw {
                canvas.set_layers(&self.device, layers)?;
            }
            self.draw_picture(
                &mut view,
                &canvas,
                redraw,
                painted.camera,
                &frame,
                command_buffer,
            )?;
        }
        view.canvases.insert(0, canvas);
        Ok(view)
    }

    fn stage(
        &mut self,
        space: &Arc<Space>,
        sheets: Vec<(SheetId, PictureSize)>,
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
    ) -> Result<Stage> {
        let draws = space
            .objects()
            .iter()
            .map(|object| {
                let material = &object.material;
                for texture in material.still_textures() {
                    self.upload_texture(texture, command_buffer)?;
                }
                self.upload_mesh(&object.mesh)?;
                let picture = match &material.picture {
                    Some(Picture::Texture(map)) => self
                        .textures
                        .get(&map.texture.id())
                        .unwrap_or(&self.plain_picture),
                    Some(Picture::Sheet(sheet)) => sheets
                        .iter()
                        .find(|(id, _)| *id == sheet.id())
                        .and_then(|(id, _)| self.sheets.get(id))
                        .map_or(&self.black_picture, |picture| &picture.texture),
                    None => &self.plain_picture,
                };
                let relief = material
                    .relief
                    .as_ref()
                    .and_then(|relief| self.textures.get(&relief.map.texture.id()))
                    .unwrap_or(&self.plain_relief);
                Ok(Draw {
                    mesh: object.mesh.id(),
                    values: ObjectValues::from(object),
                    picture: picture.clone(),
                    relief: relief.clone(),
                    sides: object.visible_sides(),
                    throws_shadow: material.throws_shadow,
                    is_see_through: material.body.is_see_through(),
                })
            })
            .collect::<Result<_>>()?;
        Ok(Stage {
            space: Arc::clone(space),
            sheets,
            draws,
            shadows_drawn: false,
        })
    }

    fn upload_mesh(&mut self, mesh: &Mesh) -> Result<()> {
        if self.meshes.contains_key(&mesh.id()) {
            return Ok(());
        }
        let uploaded = GpuMesh {
            vertices: fixed_buffer(&self.device, mesh.vertices())?,
            indices: fixed_buffer(&self.device, mesh.indices())?,
            index_count: mesh.indices().len(),
        };
        self.meshes.insert(mesh.id(), uploaded);
        Ok(())
    }

    fn upload_texture(
        &mut self,
        texture: &Texture,
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
    ) -> Result<()> {
        if self.textures.contains_key(&texture.id()) {
            return Ok(());
        }
        let format = match texture.texels() {
            Texels::Colors => MTLPixelFormat::RGBA8Unorm_sRGB,
            Texels::Normals => MTLPixelFormat::RGBA8Unorm,
        };
        let (width, height) = (texture.width(), texture.height());
        if width.max(height) > max_texture_size() {
            log::error!(
                "a texture of {width} x {height} pixels is larger than the GPU's {}",
                max_texture_size()
            );
            return Ok(());
        }
        let uploaded = uploaded_texture(
            &self.device,
            command_buffer,
            (width, height),
            format,
            texture.rgba(),
        )?;
        self.textures.insert(texture.id(), uploaded);
        Ok(())
    }

    /// Draws what `redraw` says of the picture on `canvas`.
    fn draw_picture(
        &self,
        view: &mut View,
        canvas: &Canvas,
        redraw: Redraw,
        camera: Camera,
        frame: &FrameValues,
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
    ) -> Result<()> {
        if redraw != Redraw::SeeThrough {
            self.draw_shadows(view, frame, command_buffer)?;
            self.draw_openness(view, canvas, frame, command_buffer)?;
            let depths = Depths {
                texture: &canvas.sample_depth,
                start: DepthStart::Farthest(FARTHEST_FROM_EYE),
                // Those of the solid objects are needed whenever the front is drawn.
                end: match canvas.front {
                    Some(_) => MTLStoreAction::Store,
                    None => MTLStoreAction::DontCare,
                },
            };
            let pass =
                self.begin_surfaces(view, canvas, &canvas.picture, depths, frame, command_buffer)?;
            self.draw_objects(&pass, &view.stage, |draw| {
                (!draw.is_see_through).then_some(match draw.sides {
                    Sides::Front => &self.pipelines.nearest_front,
                    Sides::Both => &self.pipelines.nearest_both,
                })
            });
            self.draw_objects(&pass, &view.stage, |draw| {
                (!draw.is_see_through).then_some(match draw.sides {
                    Sides::Front => &self.pipelines.surface_front,
                    Sides::Both => &self.pipelines.surface_both,
                })
            });
            if canvas.front.is_none() {
                self.draw_see_through(&pass, &view.stage, camera);
            }
        }
        if let Some(front) = &canvas.front {
            let depths = Depths {
                texture: &canvas.sample_depth,
                start: DepthStart::AsTheyAre,
                end: MTLStoreAction::Store,
            };
            let pass = self.begin_surfaces(view, canvas, front, depths, frame, command_buffer)?;
            self.draw_see_through(&pass, &view.stage, camera);
        }
        Ok(())
    }

    /// Draws the sun's view, unless that is done.
    fn draw_shadows(
        &self,
        view: &mut View,
        frame: &FrameValues,
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
    ) -> Result<()> {
        if view.stage.shadows_drawn {
            return Ok(());
        }
        let depths = Depths::kept(&view.shadow_map, FARTHEST_FROM_SUN);
        let pass = Pass::begin(command_buffer, None, Some(depths))?;
        if view.stage.space.lighting().sun().is_some() {
            pass.set_frame(frame);
            self.draw_objects(&pass, &view.stage, |draw| {
                draw.throws_shadow.then_some(&self.pipelines.shadow_map)
            });
        }
        view.stage.shadows_drawn = true;
        Ok(())
    }

    /// Draws how open each place is to the light from everywhere.
    fn draw_openness(
        &self,
        view: &View,
        canvas: &Canvas,
        frame: &FrameValues,
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
    ) -> Result<()> {
        {
            let depths = Depths::kept(&canvas.depth, FARTHEST_FROM_EYE);
            let pass = Pass::begin(command_buffer, None, Some(depths))?;
            pass.set_frame(frame);
            self.draw_objects(&pass, &view.stage, |draw| {
                (!draw.is_see_through).then_some(&self.pipelines.depth)
            });
        }
        {
            let colors = Colors::kept(&canvas.raw_openness);
            let pass = Pass::begin(command_buffer, Some(colors), None)?;
            pass.set_frame(frame);
            pass.read(SpaceTextureIndex::Depths, &canvas.depth);
            pass.draw_whole_picture(&self.pipelines.openness);
        }
        let pass = Pass::begin(command_buffer, Some(Colors::kept(&canvas.openness)), None)?;
        pass.set_frame(frame);
        pass.read(SpaceTextureIndex::Depths, &canvas.depth);
        pass.read(SpaceTextureIndex::Openness, &canvas.raw_openness);
        pass.draw_whole_picture(&self.pipelines.smooth_openness);
        Ok(())
    }

    /// Starts drawing lit surfaces into the samples of `canvas`, whose averages go into `picture`.
    fn begin_surfaces(
        &self,
        view: &View,
        canvas: &Canvas,
        picture: &ProtocolObject<dyn MTLTexture>,
        depths: Depths,
        frame: &FrameValues,
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
    ) -> Result<Pass> {
        let colors = Colors {
            texture: &canvas.samples,
            averages: Some(picture),
        };
        let pass = Pass::begin(command_buffer, Some(colors), Some(depths))?;
        pass.set_frame(frame);
        pass.read(SpaceTextureIndex::Shadows, &view.shadow_map);
        pass.read(SpaceTextureIndex::Openness, &canvas.openness);
        pass.read(SpaceTextureIndex::Depths, &canvas.depth);
        // SAFETY: the shaders have one sampler, in the first slot, and Metal retains it.
        unsafe {
            pass.0
                .setFragmentSamplerState_atIndex(Some(&self.surface_sampler), 0);
        }
        Ok(pass)
    }

    /// Draws what can be seen through, from far to near.
    fn draw_see_through(&self, pass: &Pass, stage: &Stage, camera: Camera) {
        for index in stage.space.see_through_from(camera.eye()) {
            let draw = &stage.draws[index];
            match draw.sides {
                Sides::Front => {}
                Sides::Both => self.draw_object(pass, draw, &self.pipelines.see_through_back),
            }
            self.draw_object(pass, draw, &self.pipelines.see_through_front);
        }
    }

    /// Draws the objects `pipeline` has one for.
    fn draw_objects<'a>(
        &'a self,
        pass: &Pass,
        stage: &Stage,
        pipeline: impl Fn(&Draw) -> Option<&'a Pipeline>,
    ) {
        for draw in &stage.draws {
            if let Some(pipeline) = pipeline(draw) {
                self.draw_object(pass, draw, pipeline);
            }
        }
    }

    fn draw_object(&self, pass: &Pass, draw: &Draw, pipeline: &Pipeline) {
        let Some(mesh) = self.meshes.get(&draw.mesh) else {
            return;
        };
        pass.set_pipeline(pipeline);
        pass.set_values(SpaceInputIndex::Object, &draw.values);
        pass.read(SpaceTextureIndex::Picture, &draw.picture);
        pass.read(SpaceTextureIndex::Relief, &draw.relief);
        // SAFETY: a `Mesh` has no index past its vertices, whose layout is that of the shaders'
        // `SpaceVertex`. Metal retains the buffers.
        unsafe {
            pass.0.setVertexBuffer_offset_atIndex(
                Some(&mesh.vertices),
                0,
                SpaceInputIndex::Corners as usize,
            );
            pass.0
                .drawIndexedPrimitives_indexCount_indexType_indexBuffer_indexBufferOffset(
                    MTLPrimitiveType::Triangle,
                    mesh.index_count,
                    MTLIndexType::UInt32,
                    &mesh.indices,
                    0,
                );
        }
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
                let mut textures = object.material.still_textures();
                textures.any(|texture| texture.id() == *id)
            })
        });
    }
}

impl SheetPicture {
    fn new(device: &ProtocolObject<dyn MTLDevice>, size: PictureSize) -> Result<Self> {
        let spec = TextureSpec {
            has_smaller_levels: true,
            ..TextureSpec::drawn(size, SHEET_FORMAT)
        };
        Ok(Self {
            size,
            texture: spec.create(device)?,
            drawn: DrawnSheet::default(),
        })
    }
}

impl Canvas {
    fn new(
        device: &ProtocolObject<dyn MTLDevice>,
        size: PictureSize,
        is_apple_gpu: bool,
    ) -> Result<Self> {
        let half = size.half();
        let samples = |format, storage| TextureSpec {
            samples: SURFACE_SAMPLES as usize,
            usage: MTLTextureUsage::RenderTarget,
            storage,
            ..TextureSpec::drawn(size, format)
        };
        // Only the averages leave the pass, so Apple GPUs need no memory for the samples.
        let sample_storage = if is_apple_gpu {
            MTLStorageMode::Memoryless
        } else {
            MTLStorageMode::Private
        };
        Ok(Self {
            size,
            depth: TextureSpec::drawn(half, DEPTH_FORMAT).create(device)?,
            raw_openness: TextureSpec::drawn(half, OPENNESS_FORMAT).create(device)?,
            openness: TextureSpec::drawn(half, OPENNESS_FORMAT).create(device)?,
            samples: samples(PICTURE_FORMAT, sample_storage).create(device)?,
            sample_depth: samples(DEPTH_FORMAT, MTLStorageMode::Private).create(device)?,
            picture: TextureSpec::drawn(size, PICTURE_FORMAT).create(device)?,
            front: None,
            drawn: DrawnSpace::default(),
        })
    }

    /// Gets ready for a picture in `layers`.
    fn set_layers(&mut self, device: &ProtocolObject<dyn MTLDevice>, layers: Layers) -> Result<()> {
        match layers {
            Layers::Together => self.front = None,
            Layers::Apart if self.front.is_none() => {
                self.front = Some(TextureSpec::drawn(self.size, PICTURE_FORMAT).create(device)?);
            }
            Layers::Apart => {}
        }
        Ok(())
    }
}

/// The picture a pass draws into, which starts out empty.
struct Colors<'a> {
    texture: &'a ProtocolObject<dyn MTLTexture>,
    /// Takes the averages of the samples, which themselves are then gone.
    averages: Option<&'a ProtocolObject<dyn MTLTexture>>,
}

impl<'a> Colors<'a> {
    fn kept(texture: &'a ProtocolObject<dyn MTLTexture>) -> Self {
        Self {
            texture,
            averages: None,
        }
    }
}

/// The depths a pass draws into.
struct Depths<'a> {
    texture: &'a ProtocolObject<dyn MTLTexture>,
    start: DepthStart,
    end: MTLStoreAction,
}

/// What depths a pass starts from.
enum DepthStart {
    Farthest(f64),
    AsTheyAre,
}

impl<'a> Depths<'a> {
    fn kept(texture: &'a ProtocolObject<dyn MTLTexture>, farthest: f64) -> Self {
        Self {
            texture,
            start: DepthStart::Farthest(farthest),
            end: MTLStoreAction::Store,
        }
    }
}

/// A pass into textures of its own. It ends when it is dropped, which Metal demands before the next
/// one begins.
struct Pass(Retained<ProtocolObject<dyn MTLRenderCommandEncoder>>);

impl Drop for Pass {
    fn drop(&mut self) {
        self.0.endEncoding();
    }
}

impl Pass {
    fn begin(
        command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
        colors: Option<Colors>,
        depths: Option<Depths>,
    ) -> Result<Self> {
        let descriptor = MTLRenderPassDescriptor::new();
        if let Some(colors) = colors {
            // SAFETY: index zero is within the pass's color attachments.
            let attachment = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
            attachment.setTexture(Some(colors.texture));
            attachment.setLoadAction(MTLLoadAction::Clear);
            attachment.setClearColor(NOTHING_DRAWN);
            attachment.setResolveTexture(colors.averages);
            attachment.setStoreAction(match colors.averages {
                Some(_) => MTLStoreAction::MultisampleResolve,
                None => MTLStoreAction::Store,
            });
        }
        if let Some(depths) = depths {
            let attachment = descriptor.depthAttachment();
            attachment.setTexture(Some(depths.texture));
            match depths.start {
                DepthStart::Farthest(farthest) => {
                    attachment.setLoadAction(MTLLoadAction::Clear);
                    attachment.setClearDepth(farthest);
                }
                DepthStart::AsTheyAre => attachment.setLoadAction(MTLLoadAction::Load),
            }
            attachment.setStoreAction(depths.end);
        }
        let encoder = command_buffer
            .renderCommandEncoderWithDescriptor(&descriptor)
            .context("creating a pass for a space")?;
        // Like the triangles of a `Mesh`.
        encoder.setFrontFacingWinding(MTLWinding::CounterClockwise);
        Ok(Self(encoder))
    }

    fn set_frame(&self, frame: &FrameValues) {
        self.set_values(SpaceInputIndex::Frame, frame);
    }

    /// Copies `values` for the shaders, which have a struct of the same layout in `slot`.
    fn set_values<T: Copy>(&self, slot: SpaceInputIndex, values: &T) {
        const { assert!(size_of::<T>() <= 4096, "Metal copies no more than 4 KiB") };
        let index = slot as usize;
        let bytes = NonNull::from(values).cast();
        // SAFETY: Metal copies the values during the calls, and the slots exist.
        unsafe {
            self.0
                .setVertexBytes_length_atIndex(bytes, size_of::<T>(), index);
            self.0
                .setFragmentBytes_length_atIndex(bytes, size_of::<T>(), index);
        }
    }

    fn read(&self, slot: SpaceTextureIndex, texture: &ProtocolObject<dyn MTLTexture>) {
        // SAFETY: the slot exists, and Metal retains the texture.
        unsafe {
            self.0
                .setFragmentTexture_atIndex(Some(texture), slot as usize);
        }
    }

    fn set_pipeline(&self, pipeline: &Pipeline) {
        self.0.setRenderPipelineState(&pipeline.state);
        self.0.setCullMode(pipeline.hidden);
        if let Some(depth) = &pipeline.depth {
            self.0.setDepthStencilState(Some(depth));
        }
    }

    /// Fills the target with one triangle, whose corners the vertex shader makes up.
    fn draw_whole_picture(&self, pipeline: &Pipeline) {
        self.set_pipeline(pipeline);
        // SAFETY: the vertex shader reads no buffer.
        unsafe {
            self.0
                .drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, 3);
        }
    }
}

/// How what a pipeline draws gets into the picture.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mixing {
    /// Not at all: only its depths count.
    DepthsOnly,
    Replaces,
    /// Colors that are already multiplied with their opacity lie over what was drawn before.
    ThinnedOut,
}

/// Shaders to be put together.
struct PipelineSpec {
    vertex: &'static str,
    fragment: Option<&'static str>,
    /// The format of the picture, if the pass has one.
    color: Option<MTLPixelFormat>,
    mixing: Mixing,
    has_depths: bool,
    samples: u32,
}

impl PipelineSpec {
    fn create(
        self,
        device: &ProtocolObject<dyn MTLDevice>,
        library: &ProtocolObject<dyn MTLLibrary>,
    ) -> Result<Retained<ProtocolObject<dyn MTLRenderPipelineState>>> {
        let function = |name: &str| {
            library
                .newFunctionWithName(&NSString::from_str(name))
                .with_context(|| format!("locating the shader {name}"))
        };
        let label = self.fragment.unwrap_or(self.vertex);
        let descriptor = MTLRenderPipelineDescriptor::new();
        descriptor.setLabel(Some(&NSString::from_str(label)));
        descriptor.setVertexFunction(Some(&*function(self.vertex)?));
        if let Some(fragment) = self.fragment {
            descriptor.setFragmentFunction(Some(&*function(fragment)?));
        }
        descriptor.setRasterSampleCount(self.samples as usize);
        if let Some(format) = self.color {
            // SAFETY: index zero is within the pipeline's color attachments.
            let color = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
            color.setPixelFormat(format);
            match self.mixing {
                Mixing::DepthsOnly => color.setWriteMask(MTLColorWriteMask::None),
                Mixing::Replaces => {}
                Mixing::ThinnedOut => {
                    color.setBlendingEnabled(true);
                    color.setSourceRGBBlendFactor(MTLBlendFactor::One);
                    color.setSourceAlphaBlendFactor(MTLBlendFactor::One);
                    color.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
                    color.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
                }
            }
        }
        if self.has_depths {
            descriptor.setDepthAttachmentPixelFormat(DEPTH_FORMAT);
        }
        device
            .newRenderPipelineStateWithDescriptor_error(&descriptor)
            .with_context(|| format!("creating the pipeline of {label}"))
    }
}

impl Pipelines {
    fn new(
        device: &ProtocolObject<dyn MTLDevice>,
        library: &ProtocolObject<dyn MTLLibrary>,
    ) -> Result<Self> {
        // The pass has a picture only where the surfaces follow.
        let depths = |vertex, color: Option<MTLPixelFormat>, compare, hidden| {
            anyhow::Ok(Pipeline {
                state: PipelineSpec {
                    vertex,
                    fragment: None,
                    color,
                    mixing: Mixing::DepthsOnly,
                    has_depths: true,
                    samples: if color.is_some() { SURFACE_SAMPLES } else { 1 },
                }
                .create(device, library)?,
                depth: Some(depth_state(device, compare, true)?),
                hidden,
            })
        };
        let surface = |mixing, compare, hidden| {
            anyhow::Ok(Pipeline {
                state: PipelineSpec {
                    vertex: "space_surface_vertex",
                    fragment: Some("space_surface_fragment"),
                    color: Some(PICTURE_FORMAT),
                    mixing,
                    has_depths: true,
                    samples: SURFACE_SAMPLES,
                }
                .create(device, library)?,
                depth: Some(depth_state(device, compare, false)?),
                hidden,
            })
        };
        let solid = |hidden| surface(Mixing::Replaces, MTLCompareFunction::Equal, hidden);
        let see_through = |hidden| surface(Mixing::ThinnedOut, MTLCompareFunction::Greater, hidden);
        let whole_picture = |vertex, fragment, format| {
            anyhow::Ok(Pipeline {
                state: PipelineSpec {
                    vertex,
                    fragment: Some(fragment),
                    color: Some(format),
                    mixing: Mixing::Replaces,
                    has_depths: false,
                    samples: 1,
                }
                .create(device, library)?,
                depth: None,
                hidden: MTLCullMode::None,
            })
        };
        let nearest = |color, hidden| {
            depths(
                "space_depth_vertex",
                color,
                MTLCompareFunction::Greater,
                hidden,
            )
        };
        let openness =
            |fragment| whole_picture("space_whole_picture_vertex", fragment, OPENNESS_FORMAT);
        Ok(Self {
            shadow_map: depths(
                "space_shadow_map_vertex",
                None,
                MTLCompareFunction::Less,
                MTLCullMode::None,
            )?,
            depth: nearest(None, MTLCullMode::None)?,
            openness: openness("space_openness_fragment")?,
            smooth_openness: openness("space_smooth_openness_fragment")?,
            nearest_front: nearest(Some(PICTURE_FORMAT), MTLCullMode::Back)?,
            nearest_both: nearest(Some(PICTURE_FORMAT), MTLCullMode::None)?,
            surface_front: solid(MTLCullMode::Back)?,
            surface_both: solid(MTLCullMode::None)?,
            see_through_back: see_through(MTLCullMode::Front)?,
            see_through_front: see_through(MTLCullMode::Back)?,
            sheet: whole_picture("space_sheet_vertex", "space_sheet_fragment", SHEET_FORMAT)?,
            in_window: build_pipeline_state(
                device,
                library,
                "space_in_window",
                "space_in_window_vertex",
                "space_in_window_fragment",
                MTLPixelFormat::BGRA8Unorm,
                true,
            )?,
        })
    }
}

/// A texture to be made in the GPU's own memory.
struct TextureSpec {
    size: (u32, u32),
    format: MTLPixelFormat,
    usage: MTLTextureUsage,
    storage: MTLStorageMode,
    samples: usize,
    /// Whether it has all smaller levels, which [`draw_smaller_levels`] fills.
    has_smaller_levels: bool,
}

impl TextureSpec {
    /// One that is drawn into and then read.
    fn drawn(size: PictureSize, format: MTLPixelFormat) -> Self {
        Self {
            size: (size.width(), size.height()),
            format,
            usage: MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead,
            storage: MTLStorageMode::Private,
            samples: 1,
            has_smaller_levels: false,
        }
    }

    fn create(self, device: &ProtocolObject<dyn MTLDevice>) -> Result<GpuTexture> {
        let (width, height) = self.size;
        let descriptor = MTLTextureDescriptor::new();
        descriptor.setPixelFormat(self.format);
        descriptor.setUsage(self.usage);
        descriptor.setStorageMode(self.storage);
        if self.samples > 1 {
            descriptor.setTextureType(MTLTextureType::Type2DMultisample);
        }
        // SAFETY: the callers keep both sides between 1 and the largest size of a texture, every
        // GPU has 1 and 4 samples per pixel, and there are as many levels as halvings.
        unsafe {
            descriptor.setWidth(width as usize);
            descriptor.setHeight(height as usize);
            descriptor.setSampleCount(self.samples);
            if self.has_smaller_levels {
                descriptor.setMipmapLevelCount(width.max(height).ilog2() as usize + 1);
            }
        }
        device
            .newTextureWithDescriptor(&descriptor)
            .with_context(|| format!("creating a texture of {width} x {height} for a space"))
    }
}

fn max_texture_size() -> u32 {
    MAX_TEXTURE_SIZE.width.0 as u32
}

/// A texture that takes the pixels `rgba` and their smaller levels when `command_buffer` runs.
fn uploaded_texture(
    device: &ProtocolObject<dyn MTLDevice>,
    command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
    (width, height): (u32, u32),
    format: MTLPixelFormat,
    rgba: &[u8],
) -> Result<GpuTexture> {
    let (width_in_pixels, height_in_pixels) = (width as usize, height as usize);
    let row_bytes = width_in_pixels * 4;
    anyhow::ensure!(
        rgba.len() == row_bytes * height_in_pixels,
        "the pixels do not fill the texture"
    );
    let texture = TextureSpec {
        size: (width, height),
        format,
        // Metal draws the smaller levels.
        usage: MTLTextureUsage::ShaderRead | MTLTextureUsage::RenderTarget,
        storage: MTLStorageMode::Private,
        samples: 1,
        has_smaller_levels: true,
    }
    .create(device)?;
    let pixels = fixed_buffer(device, rgba)?;
    let blit = command_buffer
        .blitCommandEncoder()
        .context("creating the commands that fill a space's texture")?;
    // SAFETY: the buffer holds all pixels of the first level, as checked above, and Metal retains
    // it until they are copied.
    unsafe {
        blit.copyFromBuffer_sourceOffset_sourceBytesPerRow_sourceBytesPerImage_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
            &pixels,
            0,
            row_bytes,
            rgba.len(),
            MTLSize {
                width: width_in_pixels,
                height: height_in_pixels,
                depth: 1,
            },
            &texture,
            0,
            0,
            MTLOrigin { x: 0, y: 0, z: 0 },
        );
    }
    blit.endEncoding();
    draw_smaller_levels(command_buffer, &texture)?;
    Ok(texture)
}

/// Fills the smaller levels of `texture` from its first one, if it has any.
fn draw_smaller_levels(
    command_buffer: &ProtocolObject<dyn MTLCommandBuffer>,
    texture: &ProtocolObject<dyn MTLTexture>,
) -> Result<()> {
    if texture.mipmapLevelCount() > 1 {
        let blit = command_buffer
            .blitCommandEncoder()
            .context("creating the commands for a texture's smaller levels")?;
        blit.generateMipmapsForTexture(texture);
        blit.endEncoding();
    }
    Ok(())
}

/// A buffer whose contents never change.
fn fixed_buffer<T: Copy>(
    device: &ProtocolObject<dyn MTLDevice>,
    contents: &[T],
) -> Result<GpuBuffer> {
    // SAFETY: Metal copies the contents during the call, as many bytes as they have.
    unsafe {
        device.newBufferWithBytes_length_options(
            NonNull::from(contents).cast(),
            size_of_val(contents),
            MTLResourceOptions::StorageModeShared,
        )
    }
    .context("creating a buffer for a space")
}

fn surface_sampler(
    device: &ProtocolObject<dyn MTLDevice>,
) -> Result<Retained<ProtocolObject<dyn MTLSamplerState>>> {
    let descriptor = MTLSamplerDescriptor::new();
    descriptor.setSAddressMode(MTLSamplerAddressMode::Repeat);
    descriptor.setTAddressMode(MTLSamplerAddressMode::Repeat);
    descriptor.setMinFilter(MTLSamplerMinMagFilter::Linear);
    descriptor.setMagFilter(MTLSamplerMinMagFilter::Linear);
    descriptor.setMipFilter(MTLSamplerMipFilter::Linear);
    descriptor.setMaxAnisotropy(usize::from(SURFACE_ANISOTROPY));
    device
        .newSamplerStateWithDescriptor(&descriptor)
        .context("creating the sampler for surfaces")
}

fn depth_state(
    device: &ProtocolObject<dyn MTLDevice>,
    compare: MTLCompareFunction,
    is_written: bool,
) -> Result<Retained<ProtocolObject<dyn MTLDepthStencilState>>> {
    let descriptor = MTLDepthStencilDescriptor::new();
    descriptor.setDepthCompareFunction(compare);
    descriptor.setDepthWriteEnabled(is_written);
    device
        .newDepthStencilStateWithDescriptor(&descriptor)
        .context("creating a depth state for spaces")
}
