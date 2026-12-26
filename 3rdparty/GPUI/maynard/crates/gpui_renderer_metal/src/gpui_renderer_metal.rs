#![cfg(any(target_os = "macos", target_os = "ios"))]
//! Metal rendering for GPUI on macOS and iOS.

mod metal_atlas;
mod metal_renderer;
mod space_renderer;
mod veil_renderer;

pub use metal_renderer::*;
