//! maynard: the shader modules of a renderer. On a Vulkan device with `PASSTHROUGH_SHADERS` they
//! are the SPIR-V modules `build.rs` compiled from the WGSL, one per entry point, so no WGSL is
//! parsed, validated or translated at start; every other backend gets the WGSL source as before.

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
    /// The shared shader logic with WebGL2's texture-based instance transport (never on Vulkan).
    WebGl,
}

impl Variant {
    fn wgsl(self) -> &'static str {
        match self {
            Variant::Storage => crate::wgpu_renderer::STORAGE_BUFFER_SHADERS,
            Variant::Subpixel => crate::wgpu_renderer::SUBPIXEL_SHADERS,
            Variant::WebGl => crate::wgpu_renderer::WEBGL_SHADERS,
        }
    }

    fn spirv(self) -> &'static [(&'static str, &'static [u8])] {
        match self {
            Variant::Storage => spirv::STORAGE_SPIRV,
            Variant::Subpixel => spirv::SUBPIXEL_SPIRV,
            Variant::WebGl => &[],
        }
    }
}

pub(crate) enum ShaderModules {
    /// One module with every entry point, translated by wgpu (naga) from WGSL.
    Wgsl(wgpu::ShaderModule),
    /// One precompiled module per entry point.
    SpirV(Vec<(&'static str, wgpu::ShaderModule)>),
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
                .iter()
                .map(|&(entry_point, bytes)| {
                    let descriptor = wgpu::ShaderModuleDescriptorPassthrough {
                        label: Some(entry_point),
                        spirv: Some(bytemuck::cast_slice(bytes).into()),
                        ..Default::default()
                    };
                    // SAFETY: the words are naga's SPIR-V of the validated WGSL, written by
                    // `build.rs` with wgpu-hal's Vulkan options for a Vulkan 1.0 device without
                    // optional features (all bounds checks on), and `WgpuContext` asks for
                    // `PASSTHROUGH_SHADERS` only on Vulkan devices.
                    let module = unsafe { device.create_shader_module_passthrough(descriptor) };
                    (entry_point, module)
                })
                .collect();
            return ShaderModules::SpirV(modules);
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
            ShaderModules::SpirV(modules) => modules
                .iter()
                .find(|(name, _)| *name == entry_point)
                .map(|(_, module)| module)
                .unwrap_or_else(|| {
                    panic!("no precompiled SPIR-V for shader entry point {entry_point}")
                }),
        }
    }
}
