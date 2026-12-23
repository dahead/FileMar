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

use std::{
    mem::{offset_of, size_of, size_of_val},
    rc::Rc,
    slice,
    sync::Arc,
};

use anyhow::{Context as _, Result};
use gpui::{
    Bounds, DevicePixels, ScaledPixels, Size,
    space::{
        Camera, DrawnSheet, DrawnSpace, FrameValues, LaidSheet, Layers, Mesh, MeshId, ObjectValues,
        Pace, PaintSpace, Picture, PictureSize, Redraw, SURFACE_ANISOTROPY, SURFACE_SAMPLES,
        SheetId, SheetState, SheetVersions, Sides, Space, Texels, Texture, TextureId, Vertex,
    },
};
use gpui_util::collections::FxHashMap;
use windows::{
    Win32::Graphics::{
        Direct3D::{
            D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, D3D_SRV_DIMENSION_TEXTURE2D,
        },
        Direct3D11::*,
        Dxgi::Common::{
            DXGI_FORMAT, DXGI_FORMAT_D32_FLOAT, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
            DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R32_FLOAT, DXGI_FORMAT_R32_TYPELESS,
            DXGI_FORMAT_R32_UINT, DXGI_FORMAT_R32G32_FLOAT, DXGI_FORMAT_R32G32B32_FLOAT,
            DXGI_SAMPLE_DESC,
        },
    },
    core::s,
};

use crate::directx_renderer::{
    create_blend_state, create_constant_buffer, create_depth_stencil_state, create_fragment_shader,
    create_vertex_shader,
    shader_resources::{compiled, compiled_shader},
    update_buffer,
};

const PICTURE_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
const OPENNESS_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8_UNORM;
/// The largest side of a texture on GPUs of feature level 10.
const MAX_TEXTURE_SIZE_10: u32 = 8192;

/// The constant buffers of `space.hlsl` and `space_picture.hlsl`.
const FRAME_SLOT: u32 = 0;
const OBJECT_SLOT: u32 = 1;
const PLACEMENT_SLOT: u32 = 2;
/// `front` of `space_picture.hlsl`, a texture slot the window's own shaders leave free.
const FRONT_SLOT: u32 = 4;

/// Farthest away in the sun's view, where the depth grows with the distance.
const FARTHEST_FROM_SUN: f32 = 1.;
/// Farthest away in the camera's view, where the depth shrinks with the distance.
const FARTHEST_FROM_EYE: f32 = 0.;

/// `Placement` of `space_picture.hlsl`.
#[repr(C)]
#[derive(Clone, Copy)]
struct PlacementValues {
    bounds: [f32; 4],
    mask: [f32; 4],
    window_size: [f32; 2],
    opacity: f32,
    unused: f32,
}

impl PlacementValues {
    fn new(painted: &PaintSpace, window_size: Size<DevicePixels>) -> Self {
        let rectangle = |bounds: Bounds<ScaledPixels>| {
            [
                bounds.origin.x.0,
                bounds.origin.y.0,
                bounds.size.width.0,
                bounds.size.height.0,
            ]
        };
        Self {
            bounds: rectangle(painted.bounds),
            mask: rectangle(painted.content_mask.bounds),
            window_size: [window_size.width.0 as f32, window_size.height.0 as f32],
            opacity: painted.opacity,
            unused: 0.,
        }
    }
}

struct GpuMesh {
    vertices: Option<ID3D11Buffer>,
    indices: ID3D11Buffer,
    index_count: u32,
}

/// One object of a space, ready to draw.
struct Draw {
    mesh: MeshId,
    values: Option<ID3D11Buffer>,
    /// Its picture and its relief.
    textures: [Option<ID3D11ShaderResourceView>; 2],
    sides: Sides,
    throws_shadow: bool,
    is_see_through: bool,
}

/// A texture that is drawn into and then read.
struct ColorTarget {
    drawn: Option<ID3D11RenderTargetView>,
    read: Option<ID3D11ShaderResourceView>,
}

/// Depths that are drawn and then read as plain numbers.
struct DepthTarget {
    drawn: ID3D11DepthStencilView,
    read: Option<ID3D11ShaderResourceView>,
}

/// The elements on a sheet as a texture with smaller levels.
struct SheetPicture {
    size: PictureSize,
    target: ColorTarget,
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
    depth: DepthTarget,
    raw_openness: ColorTarget,
    openness: ColorTarget,
    samples: ID3D11Texture2D,
    samples_drawn: Option<ID3D11RenderTargetView>,
    sample_depth: ID3D11DepthStencilView,
    picture: ResolvedPicture,
    /// What can be seen through, if it was drawn apart from the rest.
    front: Option<ResolvedPicture>,
    drawn: DrawnSpace,
}

/// A picture that takes the averages of the samples.
struct ResolvedPicture {
    texture: ID3D11Texture2D,
    read: Option<ID3D11ShaderResourceView>,
}

/// One space in the window.
struct View {
    stage: Stage,
    /// The one that is shown comes first. A second one is kept for the time after a movement or for
    /// the next one, since these have other sizes.
    canvases: Vec<Canvas>,
    shadow_map: DepthTarget,
    frame: ID3D11Buffer,
    placement: ID3D11Buffer,
}

/// Shaders and the fixed steps around them.
struct Pipeline {
    vertex: ID3D11VertexShader,
    /// There is none where only depths are drawn.
    fragment: Option<ID3D11PixelShader>,
    /// There is none where the vertex shader makes up the corners by itself.
    corners: Option<ID3D11InputLayout>,
    rasterizer: ID3D11RasterizerState,
    /// Without one, the colors replace what was there.
    blend: Option<ID3D11BlendState>,
    /// Without one, the pass must have no depths.
    depth: Option<ID3D11DepthStencilState>,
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
    in_window: Pipeline,
}

/// Draws the spaces of one window. It changes the state of the device context, and leaves it
/// cleared, except for [`Self::lay_into_window`], which belongs to the window's frame.
pub(crate) struct SpaceRenderer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    pipelines: Pipelines,
    max_texture_size: u32,
    surface_sampler: Option<ID3D11SamplerState>,
    shadow_sampler: Option<ID3D11SamplerState>,
    picture_sampler: Option<ID3D11SamplerState>,
    plain_picture: Option<ID3D11ShaderResourceView>,
    /// For a sheet without content, and for a picture without a layer in front.
    black_picture: Option<ID3D11ShaderResourceView>,
    plain_relief: Option<ID3D11ShaderResourceView>,
    meshes: FxHashMap<MeshId, GpuMesh>,
    textures: FxHashMap<TextureId, Option<ID3D11ShaderResourceView>>,
    sheets: FxHashMap<SheetId, SheetPicture>,
    /// The spaces of the last frame in the order they were painted. `None` stands for one without
    /// area.
    views: Vec<Option<View>>,
}

impl SpaceRenderer {
    pub(crate) fn new(device: &ID3D11Device, context: &ID3D11DeviceContext) -> Result<Self> {
        // SAFETY: the call has no preconditions.
        let feature_level = unsafe { device.GetFeatureLevel() };
        let max_texture_size = if feature_level.0 >= D3D_FEATURE_LEVEL_11_0.0 {
            D3D11_REQ_TEXTURE2D_U_OR_V_DIMENSION
        } else {
            MAX_TEXTURE_SIZE_10
        };
        let plain = |rgba: [u8; 4]| -> Result<_> {
            let texture = TextureSpec {
                size: (1, 1),
                format: DXGI_FORMAT_R8G8B8A8_UNORM,
                bind: D3D11_BIND_SHADER_RESOURCE,
                samples: 1,
                has_smaller_levels: false,
            }
            .create(device, Some(&rgba))?;
            read_view(device, &texture, None)
        };
        Ok(Self {
            pipelines: Pipelines::new(device).context("creating the pipelines for spaces")?,
            max_texture_size,
            surface_sampler: sampler(
                device,
                D3D11_FILTER_ANISOTROPIC,
                D3D11_TEXTURE_ADDRESS_WRAP,
                D3D11_COMPARISON_NEVER,
            )?,
            shadow_sampler: sampler(
                device,
                D3D11_FILTER_COMPARISON_MIN_MAG_LINEAR_MIP_POINT,
                D3D11_TEXTURE_ADDRESS_CLAMP,
                D3D11_COMPARISON_LESS_EQUAL,
            )?,
            picture_sampler: sampler(
                device,
                D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
                D3D11_TEXTURE_ADDRESS_CLAMP,
                D3D11_COMPARISON_NEVER,
            )?,
            plain_picture: plain([255; 4])?,
            black_picture: plain([0; 4])?,
            plain_relief: plain([128, 128, 255, 255])?,
            device: device.clone(),
            context: context.clone(),
            meshes: FxHashMap::default(),
            textures: FxHashMap::default(),
            sheets: FxHashMap::default(),
            views: Vec::new(),
        })
    }

    /// Makes room for the picture of `sheet` and tells whether it has to be drawn. If so, the
    /// caller draws the sheet's scene and hands the result to [`Self::take_sheet_picture`].
    pub(crate) fn update_sheet(
        &mut self,
        sheet: &Rc<LaidSheet>,
        tiles_changed: bool,
    ) -> Result<SheetState> {
        let id = sheet.sheet().id();
        let Some(size) = PictureSize::of_sheet(sheet, self.max_texture_size) else {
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

    /// Copies the elements of `sheet`, which were drawn like into a window and are read through
    /// `drawn`, into its picture.
    pub(crate) fn take_sheet_picture(
        &mut self,
        sheet: &Rc<LaidSheet>,
        drawn: &Option<ID3D11ShaderResourceView>,
    ) {
        let Some(picture) = self.sheets.get_mut(&sheet.sheet().id()) else {
            return;
        };
        begin_pass(
            &self.context,
            picture.size,
            Some(&picture.target.drawn),
            None,
        );
        self.pipelines.sheet.bind(&self.context);
        // SAFETY: all objects belong to this context's device and are alive.
        unsafe {
            self.context
                .PSSetShaderResources(0, Some(slice::from_ref(drawn)));
            self.context
                .PSSetSamplers(0, Some(slice::from_ref(&self.picture_sampler)));
            draw_whole_picture(&self.context);
            self.context.ClearState();
            if let Some(read) = &picture.target.read {
                self.context.GenerateMips(read);
            }
        }
        picture.drawn.set_drawn(sheet);
    }

    /// Draws the pictures of a frame's spaces, as far as they changed, and frees what no space of
    /// the frame uses any more.
    pub(crate) fn draw_pictures(
        &mut self,
        spaces: &[PaintSpace],
        window_size: Size<DevicePixels>,
    ) -> Result<()> {
        let mut old_views = std::mem::take(&mut self.views).into_iter();
        let views = spaces
            .iter()
            .map(|painted| {
                let old = old_views.next().flatten();
                let Some(size) = PictureSize::of(painted.bounds, self.max_texture_size) else {
                    return Ok(None);
                };
                let view = self.updated_view(old, painted, size)?;
                update_buffer(
                    &self.context,
                    &view.placement,
                    &[PlacementValues::new(painted, window_size)],
                )?;
                Ok(Some(view))
            })
            .collect::<Result<Vec<_>>>();
        // SAFETY: the call has no preconditions.
        unsafe { self.context.ClearState() };
        self.views = views?;
        self.free_unused();
        self.sheets
            .retain(|id, _| spaces.iter().any(|painted| painted.has_sheet(*id)));
        Ok(())
    }

    /// Lays the picture of the frame's space at `index` into the window. It leaves the constant
    /// buffers and the textures alone that the window's own shaders share.
    pub(crate) fn lay_into_window(&self, index: usize) {
        let Some(Some(view)) = self.views.get(index) else {
            return;
        };
        let Some(canvas) = view.canvases.first() else {
            return;
        };
        let front = canvas.front.as_ref().map(|front| &front.read);
        let front = front.unwrap_or(&self.black_picture);
        self.pipelines.in_window.bind(&self.context);
        let placement = [Some(view.placement.clone())];
        // SAFETY: all objects belong to this context's device and are alive.
        unsafe {
            self.context
                .VSSetConstantBuffers(PLACEMENT_SLOT, Some(&placement));
            self.context
                .PSSetConstantBuffers(PLACEMENT_SLOT, Some(&placement));
            self.context
                .PSSetShaderResources(0, Some(slice::from_ref(&canvas.picture.read)));
            self.context
                .PSSetShaderResources(FRONT_SLOT, Some(slice::from_ref(front)));
            self.context
                .PSSetSamplers(0, Some(slice::from_ref(&self.picture_sampler)));
            self.context
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            self.context.Draw(4, 0);
            self.context.PSSetShaderResources(0, Some(&[None]));
            self.context.PSSetShaderResources(FRONT_SLOT, Some(&[None]));
        }
    }

    fn updated_view(
        &mut self,
        old: Option<View>,
        painted: &PaintSpace,
        size: PictureSize,
    ) -> Result<View> {
        let (sheets, versions): (Vec<_>, Vec<_>) = painted
            .sheets
            .iter()
            .filter_map(|sheet| {
                let id = sheet.sheet().id();
                let picture = self.sheets.get(&id)?;
                Some(((id, picture.size), picture.drawn.version()))
            })
            .unzip();
        let ids: Vec<_> = sheets.iter().map(|(id, _)| *id).collect();
        let versions = SheetVersions::new(&painted.space, ids.into_iter().zip(versions));
        let shadow_map_size = PictureSize::of_shadow_map(self.max_texture_size);
        let mut view = match old {
            Some(mut view) => {
                if !Arc::ptr_eq(&view.stage.space, &painted.space) || view.stage.sheets != sheets {
                    let shadows_drawn = view.stage.shadows_drawn
                        && painted.space.throws_shadows_like(&view.stage.space);
                    view.stage = self.stage(&painted.space, sheets)?;
                    view.stage.shadows_drawn = shadows_drawn;
                    for canvas in &mut view.canvases {
                        canvas.drawn.forget();
                    }
                }
                view
            }
            None => View {
                stage: self.stage(&painted.space, sheets)?,
                canvases: Vec::new(),
                shadow_map: DepthTarget::new(&self.device, shadow_map_size)?,
                frame: create_constant_buffer::<FrameValues>(&self.device)?
                    .context("creating a space's frame values")?,
                placement: create_constant_buffer::<PlacementValues>(&self.device)?
                    .context("creating a space's placement")?,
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
            None => Canvas::new(&self.device, drawn_size)?,
        };
        let redraw = canvas
            .drawn
            .redraw(&painted.space, painted.camera, painted.pace, versions);
        if redraw != Redraw::Nothing {
            let values = FrameValues::new(
                &painted.space,
                painted.camera,
                painted.pace,
                drawn_size,
                shadow_map_size.width(),
            );
            update_buffer(&self.context, &view.frame, &[values])?;
            if let Redraw::All(layers) = redraw {
                canvas.set_layers(&self.device, layers)?;
            }
            self.draw_picture(&mut view, &canvas, redraw, painted.camera, shadow_map_size);
        }
        view.canvases.insert(0, canvas);
        Ok(view)
    }

    fn stage(&mut self, space: &Arc<Space>, sheets: Vec<(SheetId, PictureSize)>) -> Result<Stage> {
        let draws = space
            .objects()
            .iter()
            .map(|object| {
                let material = &object.material;
                for texture in material.still_textures() {
                    self.upload_texture(texture)?;
                }
                self.upload_mesh(&object.mesh)?;
                let uploaded = |texture: &Texture| self.textures.get(&texture.id()).cloned();
                let picture = match &material.picture {
                    Some(Picture::Texture(map)) => {
                        uploaded(&map.texture).unwrap_or_else(|| self.plain_picture.clone())
                    }
                    Some(Picture::Sheet(sheet)) => sheets
                        .iter()
                        .find(|(id, _)| *id == sheet.id())
                        .and_then(|(id, _)| self.sheets.get(id))
                        .map_or(&self.black_picture, |picture| &picture.target.read)
                        .clone(),
                    None => self.plain_picture.clone(),
                };
                let relief = material
                    .relief
                    .as_ref()
                    .and_then(|relief| uploaded(&relief.map.texture))
                    .unwrap_or_else(|| self.plain_relief.clone());
                let values = [ObjectValues::from(object)];
                Ok(Draw {
                    mesh: object.mesh.id(),
                    values: Some(fixed_buffer(
                        &self.device,
                        &values,
                        D3D11_BIND_CONSTANT_BUFFER,
                    )?),
                    textures: [picture, relief],
                    sides: object.visible_sides(),
                    throws_shadow: object.material.throws_shadow,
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
            vertices: Some(fixed_buffer(
                &self.device,
                mesh.vertices(),
                D3D11_BIND_VERTEX_BUFFER,
            )?),
            indices: fixed_buffer(&self.device, mesh.indices(), D3D11_BIND_INDEX_BUFFER)?,
            index_count: mesh.indices().len() as u32,
        };
        self.meshes.insert(mesh.id(), uploaded);
        Ok(())
    }

    /// Uploads a texture and lets the GPU draw its smaller levels.
    fn upload_texture(&mut self, texture: &Texture) -> Result<()> {
        if self.textures.contains_key(&texture.id()) {
            return Ok(());
        }
        let format = match texture.texels() {
            Texels::Colors => DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
            Texels::Normals => DXGI_FORMAT_R8G8B8A8_UNORM,
        };
        let (width, height) = (texture.width(), texture.height());
        if width.max(height) > self.max_texture_size {
            log::error!(
                "a texture of {width} x {height} pixels is larger than the GPU's {}",
                self.max_texture_size
            );
            return Ok(());
        }
        let uploaded = TextureSpec {
            size: (width, height),
            format,
            bind: D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET,
            samples: 1,
            has_smaller_levels: true,
        }
        .create(&self.device, None)?;
        let read = read_view(&self.device, &uploaded, None)?;
        // SAFETY: a `Texture` holds four bytes for each of its pixels, which is what the call reads.
        unsafe {
            self.context.UpdateSubresource(
                &uploaded,
                0,
                None,
                texture.rgba().as_ptr().cast(),
                width * 4,
                0,
            );
            if let Some(read) = &read {
                self.context.GenerateMips(read);
            }
        }
        self.textures.insert(texture.id(), read);
        Ok(())
    }

    /// Draws what `redraw` says of the picture on `canvas`.
    fn draw_picture(
        &self,
        view: &mut View,
        canvas: &Canvas,
        redraw: Redraw,
        camera: Camera,
        shadow_map_size: PictureSize,
    ) {
        let context = &self.context;
        let frame = [Some(view.frame.clone())];
        // SAFETY: the buffer belongs to this context's device.
        unsafe {
            context.VSSetConstantBuffers(FRAME_SLOT, Some(&frame));
            context.PSSetConstantBuffers(FRAME_SLOT, Some(&frame));
        }

        if redraw != Redraw::SeeThrough {
            self.draw_shadows(view, shadow_map_size);
            self.draw_openness(view, canvas);
            let farthest = Some(FARTHEST_FROM_EYE);
            self.begin_surfaces(view, canvas, farthest);
            self.draw_objects(&view.stage, |draw| {
                (!draw.is_see_through).then_some(match draw.sides {
                    Sides::Front => &self.pipelines.nearest_front,
                    Sides::Both => &self.pipelines.nearest_both,
                })
            });
            self.draw_objects(&view.stage, |draw| {
                (!draw.is_see_through).then_some(match draw.sides {
                    Sides::Front => &self.pipelines.surface_front,
                    Sides::Both => &self.pipelines.surface_both,
                })
            });
            if canvas.front.is_none() {
                self.draw_see_through(&view.stage, camera);
            }
            canvas.picture.resolve(context, &canvas.samples);
        }
        if let Some(front) = &canvas.front {
            // The depths of the solid objects are still there.
            self.begin_surfaces(view, canvas, None);
            self.draw_see_through(&view.stage, camera);
            front.resolve(context, &canvas.samples);
        }
    }

    /// Draws the sun's view, unless that is done.
    fn draw_shadows(&self, view: &mut View, shadow_map_size: PictureSize) {
        let context = &self.context;
        if !view.stage.shadows_drawn {
            let shadows = (&view.shadow_map.drawn, Some(FARTHEST_FROM_SUN));
            begin_pass(context, shadow_map_size, None, Some(shadows));
            if view.stage.space.lighting().sun().is_some() {
                self.draw_objects(&view.stage, |draw| {
                    draw.throws_shadow.then_some(&self.pipelines.shadow_map)
                });
            }
            view.stage.shadows_drawn = true;
        }
    }

    /// Draws how open each place is to the light from everywhere.
    fn draw_openness(&self, view: &View, canvas: &Canvas) {
        let context = &self.context;
        let half = canvas.size.half();
        let depths = (&canvas.depth.drawn, Some(FARTHEST_FROM_EYE));
        begin_pass(context, half, None, Some(depths));
        self.draw_objects(&view.stage, |draw| {
            (!draw.is_see_through).then_some(&self.pipelines.depth)
        });

        // `depth_map` and `raw_openness_map` of the shaders.
        const DEPTH_MAP_SLOT: u32 = 4;
        begin_pass(context, half, Some(&canvas.raw_openness.drawn), None);
        self.pipelines.openness.bind(context);
        // SAFETY: all objects belong to this context's device and are alive.
        unsafe {
            context.PSSetShaderResources(DEPTH_MAP_SLOT, Some(slice::from_ref(&canvas.depth.read)));
            draw_whole_picture(context);
        }

        begin_pass(context, half, Some(&canvas.openness.drawn), None);
        self.pipelines.smooth_openness.bind(context);
        // SAFETY: as above.
        unsafe {
            let read = [canvas.depth.read.clone(), canvas.raw_openness.read.clone()];
            context.PSSetShaderResources(DEPTH_MAP_SLOT, Some(&read));
            draw_whole_picture(context);
        }
    }

    /// Starts drawing lit surfaces into the samples of `canvas`, with the depths they have or, if
    /// given, starting from `farthest`.
    fn begin_surfaces(&self, view: &View, canvas: &Canvas, farthest: Option<f32>) {
        /// `shadow_map` and the ones after it.
        const SHADOW_MAP_SLOT: u32 = 2;
        let context = &self.context;
        begin_pass(
            context,
            canvas.size,
            Some(&canvas.samples_drawn),
            Some((&canvas.sample_depth, farthest)),
        );
        // SAFETY: all objects belong to this context's device and are alive.
        unsafe {
            let read = [
                view.shadow_map.read.clone(),
                canvas.openness.read.clone(),
                canvas.depth.read.clone(),
            ];
            context.PSSetShaderResources(SHADOW_MAP_SLOT, Some(&read));
            let samplers = [self.surface_sampler.clone(), self.shadow_sampler.clone()];
            context.PSSetSamplers(0, Some(&samplers));
        }
    }

    /// Draws what can be seen through, from far to near.
    fn draw_see_through(&self, stage: &Stage, camera: Camera) {
        for index in stage.space.see_through_from(camera.eye()) {
            let draw = &stage.draws[index];
            match draw.sides {
                Sides::Front => {}
                Sides::Both => self.draw_object(draw, &self.pipelines.see_through_back),
            }
            self.draw_object(draw, &self.pipelines.see_through_front);
        }
    }

    /// Draws the objects `pipeline` has one for.
    fn draw_objects<'a>(&'a self, stage: &Stage, pipeline: impl Fn(&Draw) -> Option<&'a Pipeline>) {
        for draw in &stage.draws {
            if let Some(pipeline) = pipeline(draw) {
                self.draw_object(draw, pipeline);
            }
        }
    }

    fn draw_object(&self, draw: &Draw, pipeline: &Pipeline) {
        let Some(mesh) = self.meshes.get(&draw.mesh) else {
            return;
        };
        let context = &self.context;
        pipeline.bind(context);
        // SAFETY: all objects belong to this context's device and are alive, and a `Mesh` has no
        // index past its vertices.
        unsafe {
            context.VSSetConstantBuffers(OBJECT_SLOT, Some(slice::from_ref(&draw.values)));
            context.PSSetConstantBuffers(OBJECT_SLOT, Some(slice::from_ref(&draw.values)));
            context.PSSetShaderResources(0, Some(&draw.textures));
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.IASetVertexBuffers(
                0,
                1,
                Some(&mesh.vertices),
                Some(&(size_of::<Vertex>() as u32)),
                Some(&0),
            );
            context.IASetIndexBuffer(&mesh.indices, DXGI_FORMAT_R32_UINT, 0);
            context.DrawIndexed(mesh.index_count, 0, 0);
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

impl ColorTarget {
    fn new(
        device: &ID3D11Device,
        size: PictureSize,
        format: DXGI_FORMAT,
        has_smaller_levels: bool,
    ) -> Result<Self> {
        let texture = TextureSpec {
            size: (size.width(), size.height()),
            format,
            bind: D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET,
            samples: 1,
            has_smaller_levels,
        }
        .create(device, None)?;
        Ok(Self {
            drawn: drawn_view(device, &texture)?,
            read: read_view(device, &texture, None)?,
        })
    }
}

impl DepthTarget {
    fn new(device: &ID3D11Device, size: PictureSize) -> Result<Self> {
        let texture = TextureSpec {
            size: (size.width(), size.height()),
            // Without a type, so that it can be drawn as depths and read as numbers.
            format: DXGI_FORMAT_R32_TYPELESS,
            bind: D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_DEPTH_STENCIL,
            samples: 1,
            has_smaller_levels: false,
        }
        .create(device, None)?;
        let as_depths = D3D11_DEPTH_STENCIL_VIEW_DESC {
            Format: DXGI_FORMAT_D32_FLOAT,
            ViewDimension: D3D11_DSV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        let as_numbers = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32_FLOAT,
            ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                },
            },
        };
        Ok(Self {
            drawn: depth_view(device, &texture, Some(&as_depths))?,
            read: read_view(device, &texture, Some(&as_numbers))?,
        })
    }
}

impl SheetPicture {
    fn new(device: &ID3D11Device, size: PictureSize) -> Result<Self> {
        Ok(Self {
            size,
            target: ColorTarget::new(device, size, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, true)?,
            drawn: DrawnSheet::default(),
        })
    }
}

impl Canvas {
    fn new(device: &ID3D11Device, size: PictureSize) -> Result<Self> {
        let texture = |format, bind, samples| {
            TextureSpec {
                size: (size.width(), size.height()),
                format,
                bind,
                samples,
                has_smaller_levels: false,
            }
            .create(device, None)
        };
        let samples = texture(PICTURE_FORMAT, D3D11_BIND_RENDER_TARGET, SURFACE_SAMPLES)?;
        let sample_depth = texture(
            DXGI_FORMAT_D32_FLOAT,
            D3D11_BIND_DEPTH_STENCIL,
            SURFACE_SAMPLES,
        )?;
        let half = size.half();
        Ok(Self {
            size,
            depth: DepthTarget::new(device, half)?,
            raw_openness: ColorTarget::new(device, half, OPENNESS_FORMAT, false)?,
            openness: ColorTarget::new(device, half, OPENNESS_FORMAT, false)?,
            samples_drawn: drawn_view(device, &samples)?,
            samples,
            sample_depth: depth_view(device, &sample_depth, None)?,
            picture: ResolvedPicture::new(device, size)?,
            front: None,
            drawn: DrawnSpace::default(),
        })
    }

    /// Gets ready for a picture in `layers`.
    fn set_layers(&mut self, device: &ID3D11Device, layers: Layers) -> Result<()> {
        match layers {
            Layers::Together => self.front = None,
            Layers::Apart if self.front.is_none() => {
                self.front = Some(ResolvedPicture::new(device, self.size)?);
            }
            Layers::Apart => {}
        }
        Ok(())
    }
}

impl ResolvedPicture {
    fn new(device: &ID3D11Device, size: PictureSize) -> Result<Self> {
        let texture = TextureSpec {
            size: (size.width(), size.height()),
            format: PICTURE_FORMAT,
            bind: D3D11_BIND_SHADER_RESOURCE,
            samples: 1,
            has_smaller_levels: false,
        }
        .create(device, None)?;
        Ok(Self {
            read: read_view(device, &texture, None)?,
            texture,
        })
    }

    /// Takes the averages of `samples`, which have the same size.
    fn resolve(&self, context: &ID3D11DeviceContext, samples: &ID3D11Texture2D) {
        // SAFETY: both textures have the same size and format, and only the source has several
        // samples.
        unsafe { context.ResolveSubresource(&self.texture, 0, samples, 0, PICTURE_FORMAT) };
    }
}

impl Pipeline {
    fn bind(&self, context: &ID3D11DeviceContext) {
        // SAFETY: all objects belong to this context's device and are alive.
        unsafe {
            context.VSSetShader(&self.vertex, None);
            context.PSSetShader(self.fragment.as_ref(), None);
            context.IASetInputLayout(self.corners.as_ref());
            context.RSSetState(&self.rasterizer);
            context.OMSetBlendState(self.blend.as_ref(), None, u32::MAX);
            context.OMSetDepthStencilState(self.depth.as_ref(), 0);
        }
    }
}

impl Pipelines {
    fn new(device: &ID3D11Device) -> Result<Self> {
        let element = |name, format, offset: usize| D3D11_INPUT_ELEMENT_DESC {
            SemanticName: name,
            SemanticIndex: 0,
            Format: format,
            InputSlot: 0,
            AlignedByteOffset: offset as u32,
            InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        };
        let elements = [
            element(
                s!("POSITION"),
                DXGI_FORMAT_R32G32B32_FLOAT,
                offset_of!(Vertex, position),
            ),
            element(
                s!("NORMAL"),
                DXGI_FORMAT_R32G32B32_FLOAT,
                offset_of!(Vertex, normal),
            ),
            element(
                s!("TEXCOORD"),
                DXGI_FORMAT_R32G32_FLOAT,
                offset_of!(Vertex, uv),
            ),
        ];
        let corners = |elements: &[D3D11_INPUT_ELEMENT_DESC], vertex: &[u8]| -> Result<_> {
            let mut layout = None;
            // SAFETY: the names in `elements` are static, and `vertex` is a compiled shader.
            unsafe { device.CreateInputLayout(elements, vertex, Some(&mut layout))? };
            Ok(layout)
        };
        let front = rasterizer(device, D3D11_CULL_BACK)?;
        let both = rasterizer(device, D3D11_CULL_NONE)?;
        let depths = |vertex: &'static [u8], rasterizer: &ID3D11RasterizerState, compare| {
            anyhow::Ok(Pipeline {
                vertex: create_vertex_shader(device, compiled(vertex)?)?,
                fragment: None,
                corners: corners(&elements[..1], vertex)?,
                rasterizer: rasterizer.clone(),
                blend: None,
                depth: Some(create_depth_stencil_state(
                    device,
                    D3D11_DEPTH_WRITE_MASK_ALL,
                    compare,
                )?),
            })
        };
        let surface = |rasterizer: &ID3D11RasterizerState| {
            let vertex = compiled(compiled_shader!("space_surface_vs"))?;
            let fragment = compiled(compiled_shader!("space_surface_ps"))?;
            anyhow::Ok(Pipeline {
                vertex: create_vertex_shader(device, vertex)?,
                fragment: Some(create_fragment_shader(device, fragment)?),
                corners: corners(&elements, vertex)?,
                rasterizer: rasterizer.clone(),
                blend: None,
                depth: Some(create_depth_stencil_state(
                    device,
                    D3D11_DEPTH_WRITE_MASK_ZERO,
                    D3D11_COMPARISON_EQUAL,
                )?),
            })
        };
        let see_through = |rasterizer: &ID3D11RasterizerState| {
            anyhow::Ok(Pipeline {
                blend: Some(thinned_out(device)?),
                depth: Some(create_depth_stencil_state(
                    device,
                    D3D11_DEPTH_WRITE_MASK_ZERO,
                    D3D11_COMPARISON_GREATER,
                )?),
                ..surface(rasterizer)?
            })
        };
        let whole_picture = |vertex: &'static [u8], fragment: &'static [u8]| {
            anyhow::Ok(Pipeline {
                vertex: create_vertex_shader(device, compiled(vertex)?)?,
                fragment: Some(create_fragment_shader(device, compiled(fragment)?)?),
                corners: None,
                rasterizer: both.clone(),
                blend: None,
                depth: None,
            })
        };
        let seen_from_eye = compiled_shader!("space_depth_vs");
        Ok(Self {
            shadow_map: depths(
                compiled_shader!("space_shadow_map_vs"),
                &both,
                D3D11_COMPARISON_LESS,
            )?,
            depth: depths(seen_from_eye, &both, D3D11_COMPARISON_GREATER)?,
            openness: whole_picture(
                compiled_shader!("space_whole_picture_vs"),
                compiled_shader!("space_openness_ps"),
            )?,
            smooth_openness: whole_picture(
                compiled_shader!("space_whole_picture_vs"),
                compiled_shader!("space_smooth_openness_ps"),
            )?,
            nearest_front: depths(seen_from_eye, &front, D3D11_COMPARISON_GREATER)?,
            nearest_both: depths(seen_from_eye, &both, D3D11_COMPARISON_GREATER)?,
            surface_front: surface(&front)?,
            surface_both: surface(&both)?,
            see_through_back: see_through(&rasterizer(device, D3D11_CULL_FRONT)?)?,
            see_through_front: see_through(&front)?,
            sheet: whole_picture(
                compiled_shader!("space_sheet_vs"),
                compiled_shader!("space_sheet_ps"),
            )?,
            in_window: Pipeline {
                blend: Some(create_blend_state(device)?),
                depth: Some(create_depth_stencil_state(
                    device,
                    D3D11_DEPTH_WRITE_MASK_ZERO,
                    D3D11_COMPARISON_GREATER,
                )?),
                ..whole_picture(
                    compiled_shader!("space_in_window_vs"),
                    compiled_shader!("space_in_window_ps"),
                )?
            },
        })
    }
}

/// A texture to be made.
struct TextureSpec {
    size: (u32, u32),
    format: DXGI_FORMAT,
    bind: D3D11_BIND_FLAG,
    samples: u32,
    /// Whether it has all smaller levels, which `GenerateMips` fills.
    has_smaller_levels: bool,
}

impl TextureSpec {
    /// Makes the texture, filled with `rgba` if given.
    fn create(self, device: &ID3D11Device, rgba: Option<&[u8]>) -> Result<ID3D11Texture2D> {
        let (width, height) = self.size;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            // 0 stands for all levels.
            MipLevels: if self.has_smaller_levels { 0 } else { 1 },
            ArraySize: 1,
            Format: self.format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: self.samples,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: self.bind.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: if self.has_smaller_levels {
                D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32
            } else {
                0
            },
        };
        let row_bytes = width * 4;
        let contents = rgba
            .map(|rgba| {
                anyhow::ensure!(
                    !self.has_smaller_levels && rgba.len() as u32 == row_bytes * height,
                    "the pixels do not fill the texture"
                );
                Ok(D3D11_SUBRESOURCE_DATA {
                    pSysMem: rgba.as_ptr().cast(),
                    SysMemPitch: row_bytes,
                    SysMemSlicePitch: 0,
                })
            })
            .transpose()?;
        let mut texture = None;
        // SAFETY: `contents` points to all pixels of the only level, as checked above.
        unsafe {
            device.CreateTexture2D(
                &desc,
                contents.as_ref().map(std::ptr::from_ref),
                Some(&mut texture),
            )?
        };
        texture.context("creating a texture for a space")
    }
}

fn read_view(
    device: &ID3D11Device,
    texture: &ID3D11Texture2D,
    desc: Option<&D3D11_SHADER_RESOURCE_VIEW_DESC>,
) -> Result<Option<ID3D11ShaderResourceView>> {
    let mut view = None;
    // SAFETY: `desc` and `view` are valid for the duration of the call.
    unsafe {
        device.CreateShaderResourceView(texture, desc.map(std::ptr::from_ref), Some(&mut view))?
    };
    Ok(view)
}

fn drawn_view(
    device: &ID3D11Device,
    texture: &ID3D11Texture2D,
) -> Result<Option<ID3D11RenderTargetView>> {
    let mut view = None;
    // SAFETY: `view` is valid for the duration of the call.
    unsafe { device.CreateRenderTargetView(texture, None, Some(&mut view))? };
    Ok(view)
}

fn depth_view(
    device: &ID3D11Device,
    texture: &ID3D11Texture2D,
    desc: Option<&D3D11_DEPTH_STENCIL_VIEW_DESC>,
) -> Result<ID3D11DepthStencilView> {
    let mut view = None;
    // SAFETY: `desc` and `view` are valid for the duration of the call.
    unsafe {
        device.CreateDepthStencilView(texture, desc.map(std::ptr::from_ref), Some(&mut view))?
    };
    view.context("creating a view of a space's depths")
}

/// A buffer whose contents never change.
fn fixed_buffer<T: Copy>(
    device: &ID3D11Device,
    contents: &[T],
    bind: D3D11_BIND_FLAG,
) -> Result<ID3D11Buffer> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: u32::try_from(size_of_val(contents))
            .context("a buffer for a space is too large")?,
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: bind.0 as u32,
        ..Default::default()
    };
    let contents = D3D11_SUBRESOURCE_DATA {
        pSysMem: contents.as_ptr().cast(),
        ..Default::default()
    };
    let mut buffer = None;
    // SAFETY: `contents` points to as many bytes as `desc` says.
    unsafe { device.CreateBuffer(&desc, Some(&contents), Some(&mut buffer))? };
    buffer.context("creating a buffer for a space")
}

fn sampler(
    device: &ID3D11Device,
    filter: D3D11_FILTER,
    beyond_edges: D3D11_TEXTURE_ADDRESS_MODE,
    compare: D3D11_COMPARISON_FUNC,
) -> Result<Option<ID3D11SamplerState>> {
    let desc = D3D11_SAMPLER_DESC {
        Filter: filter,
        AddressU: beyond_edges,
        AddressV: beyond_edges,
        AddressW: beyond_edges,
        MaxAnisotropy: u32::from(SURFACE_ANISOTROPY),
        ComparisonFunc: compare,
        MaxLOD: D3D11_FLOAT32_MAX,
        ..Default::default()
    };
    let mut sampler = None;
    // SAFETY: `desc` and `sampler` are valid for the duration of the call.
    unsafe { device.CreateSamplerState(&desc, Some(&mut sampler))? };
    Ok(sampler)
}

/// Lays colors that are already multiplied with their opacity over what was drawn before.
fn thinned_out(device: &ID3D11Device) -> Result<ID3D11BlendState> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
        BlendEnable: true.into(),
        SrcBlend: D3D11_BLEND_ONE,
        DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
        BlendOp: D3D11_BLEND_OP_ADD,
        SrcBlendAlpha: D3D11_BLEND_ONE,
        DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
        BlendOpAlpha: D3D11_BLEND_OP_ADD,
        RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
    };
    let mut state = None;
    // SAFETY: `desc` and `state` are valid for the duration of the call.
    unsafe { device.CreateBlendState(&desc, Some(&mut state))? };
    state.context("creating a blend state for spaces")
}

fn rasterizer(device: &ID3D11Device, hidden: D3D11_CULL_MODE) -> Result<ID3D11RasterizerState> {
    let desc = D3D11_RASTERIZER_DESC {
        FillMode: D3D11_FILL_SOLID,
        CullMode: hidden,
        // Like the triangles of a `Mesh`.
        FrontCounterClockwise: true.into(),
        DepthClipEnable: true.into(),
        MultisampleEnable: true.into(),
        ..Default::default()
    };
    let mut state = None;
    // SAFETY: `desc` and `state` are valid for the duration of the call.
    unsafe { device.CreateRasterizerState(&desc, Some(&mut state))? };
    state.context("creating a rasterizer state for spaces")
}

/// Starts drawing into targets of `size`: an empty picture, and depths with the value they start
/// from; without one they stay as they are. No texture is read any more afterwards, since none can be read while it is drawn into.
fn begin_pass(
    context: &ID3D11DeviceContext,
    size: PictureSize,
    color: Option<&Option<ID3D11RenderTargetView>>,
    depth: Option<(&ID3D11DepthStencilView, Option<f32>)>,
) {
    /// As many textures as `space.hlsl` reads.
    const TEXTURE_SLOTS: usize = 6;
    let viewport = D3D11_VIEWPORT {
        Width: size.width() as f32,
        Height: size.height() as f32,
        MaxDepth: 1.,
        ..Default::default()
    };
    // SAFETY: all objects belong to this context's device and are alive.
    unsafe {
        context.PSSetShaderResources(0, Some(&[const { None }; TEXTURE_SLOTS]));
        context.OMSetRenderTargets(color.map(slice::from_ref), depth.map(|(view, _)| view));
        context.RSSetViewports(Some(&[viewport]));
        if let Some(Some(color)) = color {
            context.ClearRenderTargetView(color, &[0.; 4]);
        }
        if let Some((view, Some(farthest))) = depth {
            context.ClearDepthStencilView(view, D3D11_CLEAR_DEPTH.0, farthest, 0);
        }
    }
}

/// Fills the target with one triangle, whose corners the vertex shader makes up.
///
/// # Safety
///
/// Shaders that need no vertices must be bound, with all the textures and buffers they read.
unsafe fn draw_whole_picture(context: &ID3D11DeviceContext) {
    // SAFETY: the caller guarantees it.
    unsafe {
        context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        context.Draw(3, 0);
    }
}
