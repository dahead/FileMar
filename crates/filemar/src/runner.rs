//! Own event loop runner (no eframe): winit window + egui-winit input + a [`Renderer`].

use crate::app::App;
use crate::render::{self, Renderer, RendererKind};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

/// Wakes the event loop when another thread calls `ctx.request_repaint()`.
struct RepaintRequest;

/// Everything that belongs to the open window. Dropped in `exiting`, while the display connection
/// still exists (dropping it after `run_app` returned crashed on Linux).
struct WindowState {
    // Field order matters: the renderer holds a surface of the window and must be dropped first.
    renderer: Box<dyn Renderer>,
    /// Texture changes the renderer has not applied yet (a skipped frame must not lose e.g. the font texture).
    pending_textures: egui::TexturesDelta,
    input: egui_winit::State,
    window: Arc<Window>,
}

struct Runner {
    app: App,
    ctx: egui::Context,
    requested: RendererKind,
    window: Option<WindowState>,
    repaint_at: Option<Instant>,
    error: Option<String>,
}

pub fn run(requested: RendererKind) -> Result<(), String> {
    let event_loop = EventLoop::<RepaintRequest>::with_user_event().build().map_err(|e| format!("event loop: {e}"))?;
    let ctx = egui::Context::default();
    let proxy = event_loop.create_proxy();
    ctx.set_request_repaint_callback(move |_| {
        let _ = proxy.send_event(RepaintRequest);
    });
    let mut runner = Runner { app: App::new(), ctx, requested, window: None, repaint_at: None, error: None };
    event_loop.run_app(&mut runner).map_err(|e| format!("event loop: {e}"))?;
    runner.error.map_or(Ok(()), Err)
}

impl Runner {
    fn open_window(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let attrs = Window::default_attributes()
            .with_title(filemar_core::APP_NAME)
            .with_inner_size(LogicalSize::new(1200.0, 800.0));
        let window = Arc::new(event_loop.create_window(attrs).map_err(|e| format!("window: {e}"))?);
        let renderer = render::create(self.requested, window.clone())?;
        self.app.set_renderer(renderer.name());
        let input = egui_winit::State::new(
            self.ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        window.request_redraw();
        self.window = Some(WindowState { renderer, pending_textures: Default::default(), input, window });
        Ok(())
    }

    fn paint(&mut self, event_loop: &ActiveEventLoop) {
        let Some(state) = &mut self.window else { return };
        let raw_input = state.input.take_egui_input(&state.window);
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(raw_input, |ui| app.ui(ui));
        state.input.handle_platform_output(&state.window, output.platform_output);
        let primitives = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        state.pending_textures.append(std::mem::take(&mut output.textures_delta));
        if state.renderer.paint(&primitives, &state.pending_textures, output.pixels_per_point) {
            state.pending_textures.clear();
        }

        let Some(viewport) = output.viewport_output.get(&egui::ViewportId::ROOT) else { return };
        if viewport.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close)) {
            event_loop.exit();
        } else if viewport.repaint_delay.is_zero() {
            state.window.request_redraw();
        } else if viewport.repaint_delay < Duration::from_secs(3600) {
            self.repaint_at = Some(Instant::now() + viewport.repaint_delay);
        }
    }
}

impl ApplicationHandler<RepaintRequest> for Runner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none()
            && let Err(e) = self.open_window(event_loop)
        {
            self.error = Some(e);
            event_loop.exit();
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: RepaintRequest) {
        if let Some(state) = &self.window {
            state.window.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(state) = &mut self.window else { return };
        let response = state.input.on_window_event(&state.window, &event);
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.paint(event_loop),
            WindowEvent::Resized(size) => {
                state.renderer.resize(size.width, size.height);
                state.window.request_redraw();
            }
            _ if response.repaint => state.window.request_redraw(),
            _ => {}
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(state) = &mut self.window {
            state.pending_textures.clear(); // dropping unapplied deltas is a debug assertion in epaint
        }
        self.window = None;
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        match self.repaint_at {
            Some(at) if Instant::now() >= at => {
                self.repaint_at = None;
                if let Some(state) = &self.window {
                    state.window.request_redraw();
                }
                event_loop.set_control_flow(ControlFlow::Wait);
            }
            Some(at) => event_loop.set_control_flow(ControlFlow::WaitUntil(at)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }
}
