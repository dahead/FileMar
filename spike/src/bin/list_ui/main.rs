//! egui list spike: shows a folder (default: the enum_bench test folder) in a virtualized
//! details table and measures startup, loading and frame times.
//!
//! Environment:
//!   FILEMAR_RENDERER=wgpu|glow|soft  renderer backend (default wgpu; soft = CPU + softbuffer)
//!   FILEMAR_SPIKE_AUTOSCROLL=1     scroll through the whole list, print frame statistics, exit
//!   FILEMAR_TRACE=<file>           also append the statistics to this file
//! Argument: folder to show.

mod app;
mod soft;
mod stats;
mod table;

use std::path::PathBuf;
use std::time::Instant;

#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> eframe::Result {
    let started = Instant::now();
    let dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("filemar-bench-100000"));
    let renderer_name = std::env::var("FILEMAR_RENDERER").unwrap_or_else(|_| "wgpu".into());
    let renderer = match renderer_name.as_str() {
        "glow" => eframe::Renderer::Glow,
        _ => eframe::Renderer::Wgpu,
    };
    let autoscroll = std::env::var("FILEMAR_SPIKE_AUTOSCROLL").is_ok_and(|v| v == "1");
    // Spike experiment: FILEMAR_PRESENT=fifo|novsync|immediate|mailbox, FILEMAR_LATENCY=1|2|3
    let present_mode = match std::env::var("FILEMAR_PRESENT").as_deref() {
        Ok("fifo") => eframe::wgpu::PresentMode::Fifo,
        Ok("novsync") => eframe::wgpu::PresentMode::AutoNoVsync,
        Ok("immediate") => eframe::wgpu::PresentMode::Immediate,
        Ok("mailbox") => eframe::wgpu::PresentMode::Mailbox,
        _ => eframe::wgpu::PresentMode::AutoVsync,
    };
    let latency = std::env::var("FILEMAR_LATENCY").ok().and_then(|v| v.parse().ok()).or(Some(1));
    let wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default().with_surface_config(
        eframe::egui_wgpu::SurfaceConfig { present_mode, desired_maximum_frame_latency: latency },
    );
    eprintln!("present mode {present_mode:?}, latency {latency:?}");
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("filemar spike")
        .with_inner_size(window_size());
    if std::env::var("FILEMAR_TOPMOST").is_ok() {
        viewport = viewport.with_always_on_top();
    }
    let options = eframe::NativeOptions { renderer, wgpu_options, viewport, ..Default::default() };
    let soft = renderer_name == "soft";
    let config = app::Config { dir, renderer_name, autoscroll, started };
    if soft {
        soft::run(config, options.viewport);
        return Ok(());
    }
    eframe::run_native(
        "filemar-spike",
        options,
        Box::new(move |cc| Ok(Box::new(app::SpikeApp::new(cc.egui_ctx.clone(), config)))),
    )
}

/// Window size from FILEMAR_SIZE="<w>x<h>", default 1200x800.
fn window_size() -> [f32; 2] {
    std::env::var("FILEMAR_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some([w.parse().ok()?, h.parse().ok()?])
        })
        .unwrap_or([1200.0, 800.0])
}
