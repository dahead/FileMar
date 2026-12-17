//! maynard: the shader modules of a renderer. On a Vulkan device with `PASSTHROUGH_SHADERS` they
//! are the SPIR-V modules `build.rs` compiled from the WGSL, one per entry point, so no WGSL is
//! parsed, validated or translated at start; every other backend gets the WGSL source as before.

use std::cell::OnceCell;

mod spirv {
    include!(concat!(env!("OUT_DIR"), "/spirv_shaders.rs"));
}

/// Gives `include_bytes!` data the 4-byte alignment of SPIR-V words.
#[repr(C, align(4))]
pub(crate) struct Aligned<T: ?Sized>(pub T);

/// The WGSL shader variants and their precompiled counterparts.
#[derive(Clone, Copy)]
pub(crate) enum Variant {
    /// The shared shader logic with the storage-buffer instance transport.
    Storage,
    /// The storage variant plus subpixel text (dual-source blending).
    Subpixel,
    /// The shared shader logic with the texture-based instance transport of adapters without
    /// storage buffers (WebGL2, some OpenGL ES drivers): no SPIR-V.
    WebGl,
    /// The WebGL variant plus subpixel text: no SPIR-V.
    SubpixelWebGl,
}

impl Variant {
    /// The variant for an adapter that reads instances from a texture (`texture_instances`) or not,
    /// with subpixel text or without.
    pub(crate) fn of(texture_instances: bool, subpixel: bool) -> Self {
        match (texture_instances, subpixel) {
            (false, false) => Variant::Storage,
            (false, true) => Variant::Subpixel,
            (true, false) => Variant::WebGl,
            (true, true) => Variant::SubpixelWebGl,
        }
    }

    fn wgsl(self) -> &'static str {
        match self {
            Variant::Storage => crate::wgpu_renderer::STORAGE_BUFFER_SHADERS,
            Variant::Subpixel => crate::wgpu_renderer::SUBPIXEL_STORAGE_BUFFER_SHADERS,
            Variant::WebGl => crate::wgpu_renderer::WEBGL_SHADERS,
            Variant::SubpixelWebGl => crate::wgpu_renderer::SUBPIXEL_WEBGL_SHADERS,
        }
    }

    /// The precompiled entry points of the variant. The subpixel variant compiles only what the
    /// storage variant lacks (`build.rs`) and shares the rest with it: the shared entry points are
    /// the same code, and a pipeline may take its stages from different modules.
    fn spirv(self) -> Vec<(&'static str, &'static [u8])> {
        match self {
            Variant::Storage => spirv::STORAGE_SPIRV.to_vec(),
            Variant::Subpixel => [spirv::SUBPIXEL_SPIRV, spirv::STORAGE_SPIRV].concat(),
            Variant::WebGl | Variant::SubpixelWebGl => Vec::new(),
        }
    }
}

/// One precompiled entry point, made into a shader module when a pipeline first asks for it.
pub(crate) struct SpirVModule {
    entry_point: &'static str,
    bytes: &'static [u8],
    module: OnceCell<wgpu::ShaderModule>,
}

pub(crate) enum ShaderModules {
    /// One module with every entry point, translated by wgpu (naga) from WGSL.
    Wgsl(wgpu::ShaderModule),
    /// One precompiled module per entry point.
    SpirV {
        device: wgpu::Device,
        modules: Vec<SpirVModule>,
    },
}

impl ShaderModules {
    pub(crate) fn new(device: &wgpu::Device, label: &str, variant: Variant) -> Self {
        let spirv = variant.spirv();
        if device
            .features()
            .contains(wgpu::Features::PASSTHROUGH_SHADERS)
            && !spirv.is_empty()
        {
            let modules = spirv
                .into_iter()
                .map(|(entry_point, bytes)| SpirVModule {
                    entry_point,
                    bytes,
                    module: OnceCell::new(),
                })
                .collect();
            return ShaderModules::SpirV {
                device: device.clone(),
                modules,
            };
        }
        ShaderModules::Wgsl(device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(variant.wgsl().into()),
        }))
    }

    /// The module holding `entry_point`.
    pub(crate) fn module(&self, entry_point: &str) -> &wgpu::ShaderModule {
        match self {
            ShaderModules::Wgsl(module) => module,
            ShaderModules::SpirV { device, modules } => {
                let spirv = modules
                    .iter()
                    .find(|module| module.entry_point == entry_point)
                    .unwrap_or_else(|| {
                        panic!("no precompiled SPIR-V for shader entry point {entry_point}")
                    });
                spirv.module.get_or_init(|| {
                    let entry_points = [wgpu::PassthroughShaderEntryPoint {
                        name: spirv.entry_point.into(),
                        workgroup_size: (0, 0, 0),
                    }];
                    let descriptor = wgpu::ShaderModuleDescriptorPassthrough {
                        label: Some(spirv.entry_point),
                        entry_points: entry_points.as_slice().into(),
                        spirv: Some(bytemuck::cast_slice(spirv.bytes).into()),
                        ..Default::default()
                    };
                    // SAFETY: the words are naga's SPIR-V of the validated WGSL, written by
                    // `build.rs` with wgpu-hal's Vulkan options for a Vulkan 1.0 device without
                    // optional features (all bounds checks on), and `WgpuContext` asks for
                    // `PASSTHROUGH_SHADERS` only on Vulkan devices.
                    unsafe { device.create_shader_module_passthrough(descriptor) }
                })
            }
        }
    }
}
