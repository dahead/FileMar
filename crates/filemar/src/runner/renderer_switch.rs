//! Automatic renderer selection (`PLAN.md` §1.1): the window starts on the CPU renderer; a background thread
//! creates the GPU device, and the window switches to it only for a real GPU. The result is cached per machine
//! (`machine.toml`), so a machine without a real GPU skips the probe on later starts.

use crate::render::{self, GpuDevice, GpuRenderer, Renderer, mirror::TextureMirror};
use filemar_core::machine::{GpuProbe, MachineCache};
use filemar_core::settings::RendererChoice;
use std::path::PathBuf;
use std::sync::Arc;
use winit::event_loop::EventLoopProxy;
use winit::window::{Window, WindowId};

/// Events sent to the event loop from other threads.
pub enum UserEvent {
    /// `ctx.request_repaint()` was called for the window.
    Repaint(WindowId),
    /// The background GPU probe of the window finished.
    GpuProbed(WindowId, ProbeResult),
    /// Command line of a later instance (single instance).
    Args(Vec<String>),
    Tray(filemar_platform::TrayEvent),
    /// Native drag & drop event of the window.
    Dnd(WindowId, filemar_platform::dnd::DndEvent),
}

pub enum ProbeResult {
    Real(GpuDevice),
    /// Only a software or virtual adapter (its description); the device was already dropped on the probe thread.
    NotReal(String),
    Failed(String),
}

/// What the app needs to know about the active renderer.
#[derive(Clone, Debug)]
pub struct RendererInfo {
    pub name: String,
    /// CPU renderer on a machine without a real GPU (VM, remote desktop): reduced motion by default.
    pub software_only: bool,
}

/// Renderer selection state of one window.
pub struct Selection {
    choice: RendererChoice,
    machine: MachineCache,
    config_dir: PathBuf,
    /// Present while a switch may still happen (probe running).
    mirror: Option<TextureMirror>,
    /// Full texture upload for a renderer that was just switched to; merged into the next frame's delta.
    pending_upload: Option<egui::TexturesDelta>,
}

impl Selection {
    pub fn new(choice: RendererChoice, machine: MachineCache, config_dir: PathBuf) -> Self {
        Self { choice, machine, config_dir, mirror: None, pending_upload: None }
    }

    /// Creates the first renderer for `window` and starts the GPU probe if the automatic mode wants one.
    pub fn create(
        &mut self,
        window: &Arc<Window>,
        proxy: &EventLoopProxy<UserEvent>,
    ) -> Result<Box<dyn Renderer>, String> {
        match self.choice {
            RendererChoice::Cpu => render::create_cpu(window.clone()),
            RendererChoice::Gpu => render::create_gpu_or_cpu(window.clone()),
            RendererChoice::Automatic => {
                let renderer = render::create_cpu(window.clone())?;
                if self.machine.gpu != GpuProbe::None {
                    self.mirror = Some(TextureMirror::default());
                    spawn_probe(window.clone(), proxy.clone());
                }
                Ok(renderer)
            }
        }
    }

    /// The machine cache with the probe result, for windows opened later.
    pub fn machine(&self) -> &MachineCache {
        &self.machine
    }

    pub fn info(&self, renderer: &dyn Renderer) -> RendererInfo {
        let software_only = renderer.is_cpu() && self.machine.gpu == GpuProbe::None;
        RendererInfo { name: renderer.name().to_owned(), software_only }
    }

    /// Handles the probe result; returns the GPU renderer to switch to, if any.
    pub fn on_probe(&mut self, result: ProbeResult, window: &Arc<Window>) -> Option<Box<dyn Renderer>> {
        let mirror = self.mirror.take()?;
        let (probe, renderer) = match result {
            ProbeResult::Real(device) => {
                let description = device.description.clone();
                match GpuRenderer::from_device(device, window.clone()) {
                    Ok(gpu) => (GpuProbe::Real(description), Some(Box::new(gpu) as Box<dyn Renderer>)),
                    Err(e) => {
                        // Possibly a temporary problem of this window: keep the cache as it is.
                        eprintln!("GPU renderer for {description} failed ({e}), staying on the CPU renderer");
                        return None;
                    }
                }
            }
            ProbeResult::NotReal(description) => {
                eprintln!("no real GPU ({description}), staying on the CPU renderer");
                (GpuProbe::None, None)
            }
            ProbeResult::Failed(e) => {
                eprintln!("GPU probe failed ({e}), staying on the CPU renderer");
                (GpuProbe::None, None)
            }
        };
        if renderer.is_some() {
            self.pending_upload = Some(mirror.full_upload());
        }
        if self.machine.gpu != probe {
            self.machine.gpu = probe;
            save_in_background(self.machine.clone(), self.config_dir.clone());
        }
        renderer
    }

    /// Prepares the frame's texture delta for the active renderer: records it while a switch may still happen
    /// and puts a pending full upload in front of it.
    pub fn frame_textures(&mut self, delta: egui::TexturesDelta) -> egui::TexturesDelta {
        if let Some(mirror) = &mut self.mirror {
            mirror.apply(&delta);
        }
        match self.pending_upload.take() {
            Some(mut upload) => {
                upload.append(delta);
                upload
            }
            None => delta,
        }
    }
}

impl Drop for Selection {
    fn drop(&mut self) {
        if let Some(upload) = &mut self.pending_upload {
            upload.clear(); // never painted: the window is closing
        }
    }
}

fn spawn_probe(window: Arc<Window>, proxy: EventLoopProxy<UserEvent>) {
    let id = window.id();
    let spawned = std::thread::Builder::new().name("gpu-probe".into()).spawn(move || {
        let result = match GpuDevice::create(window) {
            Ok(device) if device.is_real => ProbeResult::Real(device),
            Ok(device) => ProbeResult::NotReal(device.description.clone()),
            Err(e) => ProbeResult::Failed(e),
        };
        // Fails only if the event loop is gone; the device is then dropped here.
        let _ = proxy.send_event(UserEvent::GpuProbed(id, result));
    });
    if let Err(e) = spawned {
        eprintln!("cannot start the GPU probe: {e}");
    }
}

/// Writes the machine cache off the UI thread.
fn save_in_background(machine: MachineCache, dir: PathBuf) {
    let _ = std::thread::Builder::new().name("save-machine".into()).spawn(move || {
        if let Err(e) = machine.save(&dir) {
            eprintln!("cannot save {}: {e}", filemar_core::machine::MACHINE_FILE);
        }
    });
}
