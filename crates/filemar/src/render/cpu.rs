//! CPU renderer: egui_software_backend rasterizer + softbuffer presentation
//! (GDI on Windows, X11 / Wayland shared memory on Linux). No GPU, no DirectX / OpenGL / Vulkan.

use super::Renderer;
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::num::NonZeroU32;
use std::sync::Arc;
use winit::window::Window;

type Surface = softbuffer::Surface<Arc<Window>, Arc<Window>>;

pub struct CpuRenderer {
    surface: Surface,
    rasterizer: EguiSoftwareRender,
    width: u32,
    height: u32,
    /// Texture changes not yet handed to the rasterizer: it applies them only while rendering a frame,
    /// so deltas of skipped frames (minimized, buffer error) are collected here.
    pending_textures: egui::TexturesDelta,
    /// Copy the next frame (theme screenshots), and the copy.
    capture: bool,
    captured: Option<(u32, u32, Vec<u8>)>,
}

impl Drop for CpuRenderer {
    fn drop(&mut self) {
        self.pending_textures.clear(); // dropping unapplied deltas on exit is intended
    }
}

impl CpuRenderer {
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        let context = softbuffer::Context::new(window.clone()).map_err(|e| format!("softbuffer context: {e}"))?;
        let surface = Surface::new(&context, window.clone()).map_err(|e| format!("softbuffer surface: {e}"))?;
        let size = window.inner_size();
        let mut renderer = Self {
            surface,
            // softbuffer pixels are 0x00RRGGBB, i.e. B, G, R, X in memory.
            rasterizer: EguiSoftwareRender::new(ColorFieldOrder::Bgra),
            width: 0,
            height: 0,
            pending_textures: egui::TexturesDelta::default(),
            capture: false,
            captured: None,
        };
        renderer.resize(size.width, size.height);
        Ok(renderer)
    }
}

impl Renderer for CpuRenderer {
    fn name(&self) -> &str {
        "CPU"
    }

    fn is_cpu(&self) -> bool {
        true
    }

    fn resize(&mut self, width: u32, height: u32) {
        if (width, height) == (self.width, self.height) {
            return;
        }
        if let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height))
            && let Err(e) = self.surface.resize(w, h)
        {
            eprintln!("softbuffer resize to {width}x{height} failed: {e}");
            return;
        }
        self.width = width;
        self.height = height;
    }

    fn paint(
        &mut self,
        primitives: &[egui::ClippedPrimitive],
        textures_delta: egui::TexturesDelta,
        pixels_per_point: f32,
    ) {
        self.pending_textures.append(textures_delta);
        if self.width == 0 || self.height == 0 {
            return; // minimized
        }
        let mut buffer = match self.surface.buffer_mut() {
            Ok(buffer) => buffer,
            Err(e) => return eprintln!("softbuffer buffer: {e}"),
        };
        buffer.fill(0);
        // SAFETY: u32 and [u8; 4] have the same size; the alignment of [u8; 4] (1) divides that of u32 (4).
        let pixels: &mut [[u8; 4]] =
            unsafe { std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast(), buffer.len()) };
        let mut target = BufferMutRef::new(pixels, self.width as usize, self.height as usize);
        self.rasterizer.render(&mut target, primitives, &self.pending_textures, pixels_per_point);
        self.pending_textures.clear(); // applied by the rasterizer
        if std::mem::take(&mut self.capture) {
            // Memory order is B, G, R, X (see `new`).
            let rgba = pixels.iter().flat_map(|&[b, g, r, _]| [r, g, b, 255]).collect();
            self.captured = Some((self.width, self.height, rgba));
        }
        if let Err(e) = buffer.present() {
            eprintln!("softbuffer present: {e}");
        }
    }

    fn capture_next_frame(&mut self) -> bool {
        self.capture = true;
        true
    }

    fn take_capture(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        self.captured.take()
    }
}
