//! maynard: draws a scene's veil (`gpui::PaintVeil`). What lies beneath it is drawn into a picture of its own, since a
//! window's surface cannot be read; the main pass then starts with that picture, softened, and draws the rest over it.

use crate::space_renderer::MainPass;
use gpui::{DevicePixels, PaintVeil, Size, VeilClearing, VeilValues};
use std::{
    mem::{offset_of, size_of},
    num::NonZeroU64,
    slice,
    sync::Arc,
};

pub(crate) struct VeilRenderer {
    device: Arc<wgpu::Device>,
    color_format: wgpu::TextureFormat,
    layout: wgpu::BindGroupLayout,
    smear: wgpu::RenderPipeline,
    veil: wgpu::RenderPipeline,
    clearing: wgpu::RenderPipeline,
    /// Stands in for the smeared picture while that is drawn.
    nothing: wgpu::TextureView,
    /// Kept while frames have a veil.
    pictures: Option<Pictures>,
}

/// The pictures of a window's size.
struct Pictures {
    size: Size<DevicePixels>,
    /// What lies beneath the veil.
    beneath: wgpu::TextureView,
    /// The same smeared to the sides.
    smeared: wgpu::TextureView,
}

/// A frame's veil, ready to be laid over the picture beneath it.
pub(crate) struct LaidVeil {
    bindings: wgpu::BindGroup,
    clearings: wgpu::Buffer,
    clearing_count: u32,
}

impl VeilRenderer {
    pub(crate) fn new(device: Arc<wgpu::Device>, main_pass: MainPass) -> Self {
        let shaders = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("veil_shaders"),
            source: wgpu::ShaderSource::Wgsl(include_str!("veil.wgsl").into()),
        });
        let picture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("veil_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(size_of::<VeilValues>() as u64),
                    },
                    count: None,
                },
                picture(1),
                picture(2),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("veil_pipeline_layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: offset_of!(VeilClearing, edges) as u64,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: offset_of!(VeilClearing, corner_radii) as u64,
                shader_location: 1,
            },
        ];
        let per_clearing = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<VeilClearing>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attributes,
        })];
        // The shaders say what each pixel becomes, so nothing is blended.
        let targets = [Some(wgpu::ColorTargetState {
            format: main_pass.color_format,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })];
        // The main pass has depths, which a veil neither minds nor changes.
        let in_main_pass = Some(wgpu::DepthStencilState {
            format: main_pass.depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        });
        let pipeline = |label, vertex, fragment, buffers, depth_stencil| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shaders,
                    entry_point: Some(vertex),
                    buffers,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shaders,
                    entry_point: Some(fragment),
                    targets: &targets,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let one_pixel = Size {
            width: DevicePixels(1),
            height: DevicePixels(1),
        };
        Self {
            smear: pipeline("veil_smear", "vs_veil", "fs_veil_smear", &[], None),
            veil: pipeline("veil", "vs_veil", "fs_veil", &[], in_main_pass.clone()),
            clearing: pipeline(
                "veil_clearing",
                "vs_veil_clearing",
                "fs_veil_clearing",
                &per_clearing,
                in_main_pass,
            ),
            nothing: picture_view(&device, one_pixel, main_pass.color_format),
            color_format: main_pass.color_format,
            layout,
            pictures: None,
            device,
        }
    }

    /// What the frame's elements beneath the veil are to be drawn into.
    pub(crate) fn picture_beneath(&mut self, size: Size<DevicePixels>) -> wgpu::TextureView {
        if let Some(pictures) = self.pictures.as_ref().filter(|kept| kept.size == size) {
            return pictures.beneath.clone();
        }
        let pictures = Pictures {
            size,
            beneath: picture_view(&self.device, size, self.color_format),
            smeared: picture_view(&self.device, size, self.color_format),
        };
        self.pictures.insert(pictures).beneath.clone()
    }

    /// The last frame had no veil: its pictures are as large as the window.
    pub(crate) fn drop_pictures(&mut self) {
        self.pictures = None;
    }

    /// Smears the picture beneath `veil`, which was drawn by then, to the sides, and gets ready to lay the veil.
    pub(crate) fn prepare(
        &self,
        veil: &PaintVeil,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Option<LaidVeil> {
        let pictures = self.pictures.as_ref()?;
        let values = self.buffer(
            "veil_values",
            wgpu::BufferUsages::UNIFORM,
            slice::from_ref(&veil.values(pictures.size)),
        );
        let bindings = |smeared| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("veil_bindings"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: values.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&pictures.beneath),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(smeared),
                    },
                ],
            })
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("veil_smear_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &pictures.smeared,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.smear);
        pass.set_bind_group(0, &bindings(&self.nothing), &[]);
        pass.draw(0..4, 0..1);
        drop(pass);

        let clearings = veil.clearings();
        Some(LaidVeil {
            bindings: bindings(&pictures.smeared),
            clearings: self.buffer("veil_clearings", wgpu::BufferUsages::VERTEX, &clearings),
            clearing_count: clearings.len() as u32,
        })
    }

    /// Fills the window, whose main pass `pass` is, with the picture beneath the veil as it shows through it.
    pub(crate) fn lay_into_window(&self, veil: &LaidVeil, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_bind_group(0, &veil.bindings, &[]);
        pass.set_pipeline(&self.veil);
        pass.draw(0..4, 0..1);
        if veil.clearing_count > 0 {
            pass.set_pipeline(&self.clearing);
            pass.set_vertex_buffer(0, veil.clearings.slice(..));
            pass.draw(0..4, 0..veil.clearing_count);
        }
    }

    fn buffer<T>(&self, label: &str, usage: wgpu::BufferUsages, records: &[T]) -> wgpu::Buffer {
        // SAFETY: the records are `VeilValues` or `VeilClearing`, which are `repr(C)` structs of `f32` alone, so
        // they have no padding and every byte is initialized.
        let bytes =
            unsafe { slice::from_raw_parts(records.as_ptr().cast::<u8>(), size_of_val(records)) };
        // A buffer cannot be empty.
        let size = bytes.len().max(size_of::<VeilClearing>()) as u64;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage,
            mapped_at_creation: true,
        });
        if !bytes.is_empty() {
            buffer
                .slice(..bytes.len() as u64)
                .get_mapped_range_mut()
                .expect("the buffer was mapped when it was made")
                .copy_from_slice(bytes);
        }
        buffer.unmap();
        buffer
    }
}

fn picture_view(
    device: &wgpu::Device,
    size: Size<DevicePixels>,
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("veil_picture"),
        size: wgpu::Extent3d {
            width: size.width.0 as u32,
            height: size.height.0 as u32,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}
