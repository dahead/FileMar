//! GPU renderer: egui-wgpu on DX12 / Vulkan / Metal. Software adapters (WARP, llvmpipe) work but are
//! far slower than the CPU renderer; the automatic selection (`super::select`) only switches to a real GPU.

use egui_wgpu::wgpu;
use std::sync::Arc;
use winit::event_loop::OwnedDisplayHandle;
use winit::window::Window;

pub struct GpuRenderer {
    // Field order matters: the surface must be dropped before the device and the window.
    surface: wgpu::Surface<'static>,
    renderer: egui_wgpu::Renderer,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    name: String,
}

/// A wgpu device created off the UI thread (the slow part: ~100–300 ms of driver start-up), shared by all windows.
/// Each window attaches its own surface and egui-wgpu renderer on the UI thread ([`GpuRenderer::from_device`]).
pub struct GpuDevice {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// e.g. "NVIDIA GeForce RTX 4080, Vulkan, DiscreteGpu".
    pub description: String,
    /// A discrete or integrated GPU – not a software adapter (WARP, llvmpipe, SwiftShader) or a virtual one.
    pub is_real: bool,
}

impl GpuDevice {
    /// Creates instance, adapter and device. Blocks; meant for a background thread.
    /// Uses the event loop's display handle, not a window's, so no window is kept alive by the device.
    pub fn create(display: OwnedDisplayHandle) -> Result<Self, String> {
        let descriptor = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(display)).with_env();
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::PRIMARY, ..descriptor });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        }))
        .map_err(|e| format!("adapter: {e}"))?;
        let info = adapter.get_info();
        let is_real = matches!(info.device_type, wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu);
        let (device, queue) = pollster::block_on(
            adapter.request_device(&wgpu::DeviceDescriptor { label: Some("filemar"), ..Default::default() }),
        )
        .map_err(|e| format!("device: {e}"))?;
        let description = format!("{}, {:?}, {:?}", info.name, info.backend, info.device_type);
        Ok(Self { instance, adapter, device, queue, description, is_real })
    }
}

impl GpuRenderer {
    /// Attaches a surface for `window` to the shared device. Fast; runs on the UI thread.
    pub fn from_device(gpu: &GpuDevice, window: Arc<Window>) -> Result<Self, String> {
        let GpuDevice { instance, adapter, description, .. } = gpu;
        let (device, queue) = (gpu.device.clone(), gpu.queue.clone());
        let surface = instance.create_surface(window.clone()).map_err(|e| format!("surface: {e}"))?;
        if !adapter.is_surface_supported(&surface) {
            return Err(format!("{description} cannot present to this window"));
        }
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(adapter, size.width.max(1), size.height.max(1))
            .ok_or("the adapter cannot present to this window")?;
        // egui-wgpu expects a gamma-space (non-sRGB) target.
        let formats = surface.get_capabilities(adapter).formats;
        config.format = egui_wgpu::preferred_framebuffer_format(&formats).map_err(|e| format!("format: {e}"))?;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 1;
        surface.configure(&device, &config);

        let renderer = egui_wgpu::Renderer::new(&device, config.format, egui_wgpu::RendererOptions::default());
        let name = format!("GPU ({description})");
        Ok(Self { surface, renderer, device, queue, config, name })
    }

    fn reconfigure(&mut self) {
        self.surface.configure(&self.device, &self.config);
    }

    fn draw(&mut self, frame: wgpu::SurfaceTexture, primitives: &[egui::ClippedPrimitive], pixels_per_point: f32) {
        let screen =
            egui_wgpu::ScreenDescriptor { size_in_pixels: [self.config.width, self.config.height], pixels_per_point };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("egui") });
        let user_commands = self.renderer.update_buffers(&self.device, &self.queue, &mut encoder, primitives, &screen);
        {
            let color = wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            };
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("egui"),
                    color_attachments: &[Some(color)],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                })
                .forget_lifetime();
            self.renderer.render(&mut pass, primitives, &screen);
        }
        self.queue.submit(user_commands.into_iter().chain([encoder.finish()]));
        self.queue.present(frame);
    }
}

impl super::Renderer for GpuRenderer {
    fn name(&self) -> &str {
        &self.name
    }

    fn is_cpu(&self) -> bool {
        false
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == (self.config.width, self.config.height) {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.reconfigure();
    }

    fn paint(
        &mut self,
        primitives: &[egui::ClippedPrimitive],
        mut textures_delta: egui::TexturesDelta,
        pixels_per_point: f32,
    ) {
        // Textures are updated even when no frame can be acquired, so no texture delta is lost.
        for (id, deltas) in &textures_delta.set {
            for delta in deltas {
                self.renderer.update_texture(&self.device, &self.queue, *id, delta);
            }
        }
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                self.draw(frame, primitives, pixels_per_point);
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => self.reconfigure(),
            _ => {} // timeout or occluded: skip this frame
        }
        for id in &textures_delta.free {
            self.renderer.free_texture(id);
        }
        textures_delta.clear(); // applied above
    }
}
