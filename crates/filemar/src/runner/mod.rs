//! Own event loop runner (no eframe): winit window + egui-winit input + a [`Renderer`].

mod renderer_switch;

pub use renderer_switch::RendererInfo;

use crate::app::App;
use crate::render::Renderer;
use filemar_core::machine::MachineCache;
use filemar_core::settings::RendererChoice;
use renderer_switch::{Selection, UserEvent};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

/// What the runner needs besides the app.
pub struct Startup {
    pub renderer: RendererChoice,
    pub machine: MachineCache,
    pub config_dir: PathBuf,
}

/// Everything that belongs to the open window. Dropped in `exiting`, while the display connection
/// still exists (dropping it after `run_app` returned crashed on Linux).
struct WindowState {
    // Field order matters: the renderer holds a surface of the window and must be dropped first.
    renderer: Box<dyn Renderer>,
    selection: Selection,
    input: egui_winit::State,
    info: egui::ViewportInfo,
    window: Arc<Window>,
}

struct Runner {
    app: App,
    ctx: egui::Context,
    proxy: EventLoopProxy<UserEvent>,
    startup: Option<Startup>,
    window: Option<WindowState>,
    repaint_at: Option<Instant>,
    error: Option<String>,
    started: Instant,
}

pub fn run(app: App, startup: Startup) -> Result<(), String> {
    let event_loop = EventLoop::<UserEvent>::with_user_event().build().map_err(|e| format!("event loop: {e}"))?;
    let ctx = egui::Context::default();
    let proxy = event_loop.create_proxy();
    let repaint_proxy = proxy.clone();
    ctx.set_request_repaint_callback(move |_| {
        let _ = repaint_proxy.send_event(UserEvent::Repaint);
    });
    let mut runner = Runner {
        app,
        ctx,
        proxy,
        startup: Some(startup),
        window: None,
        repaint_at: None,
        error: None,
        started: Instant::now(),
    };
    event_loop.run_app(&mut runner).map_err(|e| format!("event loop: {e}"))?;
    runner.error.map_or(Ok(()), Err)
}

impl Runner {
    fn open_window(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let Some(startup) = self.startup.take() else { return Ok(()) };
        let attrs = Window::default_attributes()
            .with_title(filemar_core::APP_NAME)
            .with_inner_size(LogicalSize::new(1200.0, 800.0))
            .with_min_inner_size(LogicalSize::new(480.0, 320.0))
            // Own title bar (app::title_bar), so the tabs can live in it.
            .with_decorations(false);
        let window = Arc::new(event_loop.create_window(attrs).map_err(|e| format!("window: {e}"))?);
        let mut selection = Selection::new(startup.renderer, startup.machine, startup.config_dir);
        let renderer = selection.create(&window, &self.proxy)?;
        self.app.setup(&self.ctx);
        self.app.set_renderer(&self.ctx, selection.info(renderer.as_ref()));
        let input = egui_winit::State::new(
            self.ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let mut info = egui::ViewportInfo::default();
        egui_winit::update_viewport_info(&mut info, &self.ctx, &window, true);
        window.request_redraw();
        self.window = Some(WindowState { renderer, selection, input, info, window });
        Ok(())
    }

    fn paint(&mut self, event_loop: &ActiveEventLoop) {
        let Some(state) = &mut self.window else { return };
        egui_winit::update_viewport_info(&mut state.info, &self.ctx, &state.window, false);
        let mut raw_input = state.input.take_egui_input(&state.window);
        raw_input.viewports.insert(egui::ViewportId::ROOT, state.info.clone());
        state.info.events.clear();

        let app = &mut self.app;
        let mut output = self.ctx.run_ui(raw_input, |ui| app.ui(ui));
        state.input.handle_platform_output(&state.window, output.platform_output);
        let primitives = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let textures = state.selection.frame_textures(output.textures_delta);
        state.renderer.paint(&primitives, textures, output.pixels_per_point);

        let Some(viewport) = output.viewport_output.remove(&egui::ViewportId::ROOT) else { return };
        if viewport.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close)) {
            event_loop.exit();
            return;
        }
        // Window commands from the UI: drag, resize, minimize, maximize, full screen, title, cursor.
        let mut actions = Vec::new();
        egui_winit::process_viewport_commands(
            &self.ctx,
            &mut state.info,
            viewport.commands,
            &state.window,
            &mut actions,
        );
        if viewport.repaint_delay.is_zero() {
            state.window.request_redraw();
        } else if viewport.repaint_delay < Duration::from_secs(3600) {
            self.repaint_at = Some(Instant::now() + viewport.repaint_delay);
        }
    }

    fn on_gpu_probed(&mut self, result: renderer_switch::ProbeResult) {
        let Some(state) = &mut self.window else { return };
        if let Some(gpu) = state.selection.on_probe(result, &state.window) {
            // The new renderer is complete before the old one is dropped: no frame without a renderer.
            state.renderer = gpu;
            state.window.request_redraw();
            eprintln!("switched to {} after {} ms", state.renderer.name(), self.started.elapsed().as_millis());
        }
        self.app.set_renderer(&self.ctx, state.selection.info(state.renderer.as_ref()));
    }
}

impl ApplicationHandler<UserEvent> for Runner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none()
            && let Err(e) = self.open_window(event_loop)
        {
            self.error = Some(e);
            event_loop.exit();
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Repaint => {
                if let Some(state) = &self.window {
                    state.window.request_redraw();
                }
            }
            UserEvent::GpuProbed(result) => self.on_gpu_probed(result),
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
