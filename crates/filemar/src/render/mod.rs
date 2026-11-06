//! Renderers that turn tessellated egui output into pixels on a window.
//!
//! Two implementations behind one trait (see `PLAN.md` §1.1):
//! - [`cpu::CpuRenderer`]: CPU rasterizer + softbuffer. Starts instantly, needs no GPU (VMs, RDP).
//! - [`gpu::GpuRenderer`]: egui-wgpu on DX12 / Vulkan / Metal. Less CPU per frame on a real GPU.

mod cpu;
mod gpu;

use std::sync::Arc;
use winit::window::Window;

pub trait Renderer {
    /// Human-readable name, e.g. "CPU" or "GPU (NVIDIA GeForce RTX 4080, Vulkan)".
    fn name(&self) -> &str;

    /// The window's inner size changed (physical pixels).
    fn resize(&mut self, width: u32, height: u32);

    /// Uploads texture changes, draws `primitives` and presents the frame. Takes ownership of `textures_delta`:
    /// every delta must eventually be applied, even when this frame is skipped (otherwise e.g. the font atlas,
    /// which egui sends only once, is lost), and egui asserts in debug builds that a delta is not dropped unapplied.
    fn paint(
        &mut self,
        primitives: &[egui::ClippedPrimitive],
        textures_delta: egui::TexturesDelta,
        pixels_per_point: f32,
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RendererKind {
    Cpu,
    Gpu,
}

impl RendererKind {
    /// Parses the value of `FILEMAR_RENDERER`.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "cpu" => Some(Self::Cpu),
            "gpu" => Some(Self::Gpu),
            _ => None,
        }
    }
}

/// Creates the requested renderer for `window`. If the GPU renderer cannot be created (no adapter,
/// driver error), falls back to the CPU renderer, which works everywhere.
pub fn create(kind: RendererKind, window: Arc<Window>) -> Result<Box<dyn Renderer>, String> {
    if kind == RendererKind::Gpu {
        match gpu::GpuRenderer::new(window.clone()) {
            Ok(renderer) => return Ok(Box::new(renderer)),
            Err(e) => eprintln!("GPU renderer unavailable ({e}), using the CPU renderer"),
        }
    }
    Ok(Box::new(cpu::CpuRenderer::new(window)?))
}

#[cfg(test)]
mod tests {
    use super::RendererKind;

    #[test]
    fn parses_renderer_names() {
        assert_eq!(RendererKind::parse("cpu"), Some(RendererKind::Cpu));
        assert_eq!(RendererKind::parse(" GPU "), Some(RendererKind::Gpu));
        assert_eq!(RendererKind::parse("soft"), None);
    }
}
