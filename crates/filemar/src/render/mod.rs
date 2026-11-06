//! Renderers that turn tessellated egui output into pixels on a window.
//!
//! Two implementations behind one trait (see `PLAN.md` §1.1):
//! - [`cpu::CpuRenderer`]: CPU rasterizer + softbuffer. Starts instantly, needs no GPU (VMs, RDP).
//! - [`gpu::GpuRenderer`]: egui-wgpu on DX12 / Vulkan / Metal. Less CPU per frame on a real GPU.
//!
//! Automatic mode (`PLAN.md` §1.1): start on the CPU renderer, create the GPU device on a background thread
//! ([`GpuDevice`]) and switch only for a real GPU; [`mirror::TextureMirror`] re-uploads the textures.

mod cpu;
mod gpu;
pub mod mirror;

pub use gpu::{GpuDevice, GpuRenderer};

use filemar_core::settings::RendererChoice;
use std::sync::Arc;
use winit::window::Window;

pub trait Renderer {
    /// Human-readable name, e.g. "CPU" or "GPU (NVIDIA GeForce RTX 4080, Vulkan)".
    fn name(&self) -> &str;

    /// True for the CPU renderer.
    fn is_cpu(&self) -> bool;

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

/// Parses `FILEMAR_RENDERER` (`cpu`, `gpu`, `auto`), which overrides the setting.
pub fn parse_choice(value: &str) -> Option<RendererChoice> {
    match value.trim().to_ascii_lowercase().as_str() {
        "cpu" => Some(RendererChoice::Cpu),
        "gpu" => Some(RendererChoice::Gpu),
        "auto" | "automatic" => Some(RendererChoice::Automatic),
        _ => None,
    }
}

pub fn create_cpu(window: Arc<Window>) -> Result<Box<dyn Renderer>, String> {
    Ok(Box::new(cpu::CpuRenderer::new(window)?))
}

/// Creates the GPU renderer, blocking for the driver start-up. Falls back to the CPU renderer, which works
/// everywhere, if no GPU renderer can be created (no adapter, driver error).
pub fn create_gpu_or_cpu(window: Arc<Window>) -> Result<Box<dyn Renderer>, String> {
    match GpuRenderer::new(window.clone()) {
        Ok(renderer) => Ok(Box::new(renderer)),
        Err(e) => {
            eprintln!("GPU renderer unavailable ({e}), using the CPU renderer");
            create_cpu(window)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_renderer_names() {
        assert_eq!(parse_choice("cpu"), Some(RendererChoice::Cpu));
        assert_eq!(parse_choice(" GPU "), Some(RendererChoice::Gpu));
        assert_eq!(parse_choice("auto"), Some(RendererChoice::Automatic));
        assert_eq!(parse_choice("soft"), None);
    }
}
