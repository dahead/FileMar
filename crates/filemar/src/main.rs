//! filemar – a fast file manager for Windows and Linux.
//!
//! Environment:
//!   FILEMAR_RENDERER=cpu|gpu   renderer (default: cpu; automatic selection follows in phase 4)

// Release builds are GUI programs without a console window; debug builds keep the console for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod render;
mod runner;

#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    let requested = match std::env::var("FILEMAR_RENDERER") {
        Ok(value) => render::RendererKind::parse(&value).unwrap_or_else(|| {
            eprintln!("FILEMAR_RENDERER={value:?} is unknown (expected cpu or gpu), using cpu");
            render::RendererKind::Cpu
        }),
        Err(_) => render::RendererKind::Cpu,
    };
    if let Err(e) = runner::run(requested) {
        eprintln!("filemar: {e}");
        std::process::exit(1);
    }
}
