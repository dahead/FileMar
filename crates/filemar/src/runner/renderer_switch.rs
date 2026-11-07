//! Automatic renderer selection (`PLAN.md` §1.1): a window starts on the CPU renderer; one background thread per
//! process creates the GPU device, and every window switches to it only for a real GPU. All windows share that one
//! device ([`Renderers`]); each window only gets its own surface and egui-wgpu renderer. Once the GPU is known to be
//! real, new windows start directly on it. The result is cached per machine (`machine.toml`), so a machine without
//! a real GPU skips the probe on later starts.

use crate::render::{self, GpuDevice, GpuRenderer, Renderer, mirror::TextureMirror};
use filemar_core::machine::{GpuProbe, MachineCache};
use filemar_core::settings::RendererChoice;
use std::path::PathBuf;
use std::sync::Arc;
use winit::event_loop::{EventLoopProxy, OwnedDisplayHandle};
use winit::window::{Window, WindowId};

/// Events sent to the event loop from other threads.
pub enum UserEvent {
    /// `ctx.request_repaint()` was called for the window.
    Repaint(WindowId),
    /// The background GPU probe finished.
    GpuProbed(ProbeResult),
    /// Background work shown in every window changed (update state).
    RepaintAll,
    /// Command line of a later instance (single instance).
    Args(Vec<String>),
    Tray(filemar_platform::TrayEvent),
    /// Native drag & drop event of the window.
    Dnd(WindowId, filemar_platform::dnd::DndEvent),
    /// The system's accent color was read (background, at start).
    Accent(Option<filemar_platform::AccentColors>),
    /// Tab exchange with other filemar processes.
    Peer(super::peers::PeerEvent),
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

/// The process-wide GPU state.
enum Gpu {
    /// Not probed yet.
    Unknown,
    Probing,
    Ready(Arc<GpuDevice>),
    /// No real GPU (or it failed): every window stays on the CPU renderer.
    Unavailable,
}

/// Renderer selection for all windows: the setting, the machine cache and the one shared GPU device.
pub struct Renderers {
    choice: RendererChoice,
    machine: MachineCache,
    config_dir: PathBuf,
    gpu: Gpu,
}

impl Renderers {
    pub fn new(choice: RendererChoice, machine: MachineCache, config_dir: PathBuf) -> Self {
        Self { choice, machine, config_dir, gpu: Gpu::Unknown }
    }

    /// Creates the first renderer for a new window; the returned [`Selection`] waits for the GPU probe if one runs.
    pub fn create(
        &mut self,
        window: &Arc<Window>,
        display: &OwnedDisplayHandle,
        proxy: &EventLoopProxy<UserEvent>,
    ) -> Result<(Box<dyn Renderer>, Selection), String> {
        let fixed = Selection { mirror: None, pending_upload: None };
        match self.choice {
            RendererChoice::Cpu => Ok((render::create_cpu(window.clone())?, fixed)),
            RendererChoice::Gpu => {
                if let Gpu::Unknown = self.gpu {
                    self.gpu = match GpuDevice::create(display.clone()) {
                        Ok(device) => Gpu::Ready(Arc::new(device)),
                        Err(e) => {
                            eprintln!("GPU renderer unavailable ({e}), using the CPU renderer");
                            Gpu::Unavailable
                        }
                    };
                }
                Ok((self.gpu_or_cpu(window)?, fixed))
            }
            RendererChoice::Automatic => match self.gpu {
                Gpu::Ready(_) | Gpu::Unavailable => Ok((self.gpu_or_cpu(window)?, fixed)),
                Gpu::Probing => Ok((render::create_cpu(window.clone())?, Selection::waiting())),
                Gpu::Unknown if self.machine.gpu == GpuProbe::None => {
                    self.gpu = Gpu::Unavailable;
                    Ok((render::create_cpu(window.clone())?, fixed))
                }
                Gpu::Unknown => {
                    self.gpu = Gpu::Probing;
                    spawn_probe(display.clone(), proxy.clone());
                    Ok((render::create_cpu(window.clone())?, Selection::waiting()))
                }
            },
        }
    }

    /// A GPU renderer on the shared device, or the CPU renderer when there is none or the surface fails.
    fn gpu_or_cpu(&self, window: &Arc<Window>) -> Result<Box<dyn Renderer>, String> {
        if let Gpu::Ready(device) = &self.gpu {
            match GpuRenderer::from_device(device, window.clone()) {
                Ok(gpu) => return Ok(Box::new(gpu)),
                Err(e) => eprintln!("GPU renderer failed ({e}), using the CPU renderer"),
            }
        }
        render::create_cpu(window.clone())
    }

    /// Drops the shared device (at exit, while the display connection still exists).
    pub fn release(&mut self) {
        self.gpu = Gpu::Unavailable;
    }

    /// Drops the shared device when no window renders with it (none can present with it, e.g. a compositor without
    /// GPU buffers): the driver libraries and the device's memory go, and later windows stay on the CPU renderer.
    pub fn release_unused(&mut self, gpu_windows: usize) {
        if gpu_windows == 0 && matches!(self.gpu, Gpu::Ready(_)) {
            eprintln!("no window can present with the GPU, releasing it");
            self.gpu = Gpu::Unavailable;
        }
    }

    pub fn info(&self, renderer: &dyn Renderer) -> RendererInfo {
        let software_only = renderer.is_cpu() && self.machine.gpu == GpuProbe::None;
        RendererInfo { name: renderer.name().to_owned(), software_only }
    }

    /// Handles the probe result; returns the shared device when the windows should switch to it.
    pub fn on_probe(&mut self, result: ProbeResult) -> Option<Arc<GpuDevice>> {
        let (probe, device) = match result {
            ProbeResult::Real(device) => (GpuProbe::Real(device.description.clone()), Some(Arc::new(device))),
            ProbeResult::NotReal(description) => {
                eprintln!("no real GPU ({description}), staying on the CPU renderer");
                (GpuProbe::None, None)
            }
            ProbeResult::Failed(e) => {
                eprintln!("GPU probe failed ({e}), staying on the CPU renderer");
                (GpuProbe::None, None)
            }
        };
        self.gpu = device.clone().map_or(Gpu::Unavailable, Gpu::Ready);
        if self.machine.gpu != probe {
            self.machine.gpu = probe;
            save_in_background(self.machine.clone(), self.config_dir.clone());
        }
        device
    }
}

/// Renderer switch state of one window.
pub struct Selection {
    /// Present while the window waits for the GPU probe (a switch may still happen).
    mirror: Option<TextureMirror>,
    /// Full texture upload for a renderer that was just switched to; merged into the next frame's delta.
    pending_upload: Option<egui::TexturesDelta>,
}

impl Selection {
    fn waiting() -> Self {
        Self { mirror: Some(TextureMirror::default()), pending_upload: None }
    }

    /// The probe finished: returns the GPU renderer to switch to (`device` is `None` without a real GPU).
    pub fn switch(&mut self, device: Option<&Arc<GpuDevice>>, window: &Arc<Window>) -> Option<Box<dyn Renderer>> {
        let mirror = self.mirror.take()?;
        match GpuRenderer::from_device(device?, window.clone()) {
            Ok(gpu) => {
                self.pending_upload = Some(mirror.full_upload());
                Some(Box::new(gpu))
            }
            Err(e) => {
                eprintln!("GPU renderer failed ({e}), staying on the CPU renderer");
                None
            }
        }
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

fn spawn_probe(display: OwnedDisplayHandle, proxy: EventLoopProxy<UserEvent>) {
    let spawned = std::thread::Builder::new().name("gpu-probe".into()).spawn(move || {
        let result = match GpuDevice::create(display) {
            Ok(device) if device.is_real => ProbeResult::Real(device),
            Ok(device) => ProbeResult::NotReal(device.description.clone()),
            Err(e) => ProbeResult::Failed(e),
        };
        // Fails only if the event loop is gone; the device is then dropped here.
        let _ = proxy.send_event(UserEvent::GpuProbed(result));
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
