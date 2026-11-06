//! CPU rendering runner: winit window + egui-winit input + CPU rasterizer + softbuffer
//! presentation (GDI on Windows, X11/Wayland shared memory on Linux). No GPU, no DirectX/OpenGL.

use crate::app::{Config, SpikeApp};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId, WindowLevel};

type Surface = softbuffer::Surface<Rc<Window>, Rc<Window>>;

/// Wakes the event loop when another thread calls `ctx.request_repaint()`.
struct RepaintRequest;

struct Runner {
    app: SpikeApp,
    ctx: egui::Context,
    viewport: egui::ViewportBuilder,
    window: Option<Rc<Window>>,
    surface: Option<Surface>,
    state: Option<egui_winit::State>,
    renderer: EguiSoftwareRender,
    /// CPU time of the previous frame (ui + tessellation + rasterizing + present), in ms.
    last_frame_ms: f32,
    repaint_at: Option<Instant>,
}

pub fn run(config: Config, viewport: egui::ViewportBuilder) {
    let event_loop = EventLoop::<RepaintRequest>::with_user_event().build().expect("event loop");
    let ctx = egui::Context::default();
    let proxy: EventLoopProxy<RepaintRequest> = event_loop.create_proxy();
    ctx.set_request_repaint_callback(move |_| {
        let _ = proxy.send_event(RepaintRequest);
    });
    let mut runner = Runner {
        app: SpikeApp::new(ctx.clone(), config),
        ctx,
        viewport,
        window: None,
        surface: None,
        state: None,
        // softbuffer pixels are 0x00RRGGBB, i.e. B, G, R, X in memory.
        renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra),
        last_frame_ms: 0.0,
        repaint_at: None,
    };
    event_loop.run_app(&mut runner).expect("event loop failed");
}

impl Runner {
    fn paint(&mut self, event_loop: &ActiveEventLoop) {
        let (Some(window), Some(surface), Some(state)) = (&self.window, &mut self.surface, &mut self.state) else {
            return;
        };
        let start = Instant::now();
        let raw_input = state.take_egui_input(window);
        let last_ms = self.last_frame_ms;
        let app = &mut self.app;
        let output = self.ctx.run_ui(raw_input, |ui| app.show(ui, last_ms, || "CPU rasterizer + softbuffer".into()));
        state.handle_platform_output(window, output.platform_output);
        let primitives = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let size = window.inner_size();
        if let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) {
            surface.resize(w, h).expect("resize surface");
            let mut buffer = surface.buffer_mut().expect("buffer");
            buffer.fill(0);
            // SAFETY: u32 and [u8; 4] have the same size and alignment requirements are met (4 >= 1).
            let pixels: &mut [[u8; 4]] =
                unsafe { std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast(), buffer.len()) };
            let mut target = BufferMutRef::new(pixels, size.width as usize, size.height as usize);
            self.renderer.render(&mut target, &primitives, &output.textures_delta, output.pixels_per_point);
            buffer.present().expect("present");
        }
        self.last_frame_ms = start.elapsed().as_secs_f32() * 1000.0;
        if let Some(vp) = output.viewport_output.get(&egui::ViewportId::ROOT) {
            if vp.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close)) {
                event_loop.exit();
                return;
            }
            if vp.repaint_delay.is_zero() {
                window.request_redraw();
            } else if vp.repaint_delay < Duration::from_secs(3600) {
                self.repaint_at = Some(Instant::now() + vp.repaint_delay);
            }
        }
    }
}

impl ApplicationHandler<RepaintRequest> for Runner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let size = self.viewport.inner_size.unwrap_or(egui::vec2(1200.0, 800.0));
        let mut attrs = Window::default_attributes()
            .with_title(self.viewport.title.clone().unwrap_or_default())
            .with_inner_size(LogicalSize::new(size.x, size.y));
        if self.viewport.window_level == Some(egui::WindowLevel::AlwaysOnTop) {
            attrs = attrs.with_window_level(WindowLevel::AlwaysOnTop);
        }
        let window = Rc::new(event_loop.create_window(attrs).expect("create window"));
        let context = softbuffer::Context::new(window.clone()).expect("softbuffer context");
        self.surface = Some(Surface::new(&context, window.clone()).expect("softbuffer surface"));
        self.state = Some(egui_winit::State::new(
            self.ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        ));
        window.request_redraw();
        self.window = Some(window);
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: RepaintRequest) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let (Some(window), Some(state)) = (&self.window, &mut self.state) else { return };
        let response = state.on_window_event(window, &event);
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.paint(event_loop),
            WindowEvent::Resized(_) => window.request_redraw(),
            _ if response.repaint => window.request_redraw(),
            _ => {}
        }
    }

    /// Releases surface, egui state and window while the display connection still exists.
    /// Dropping them after `run_app` returned crashed on Linux (X11/Wayland connection already closed).
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.surface = None;
        self.state = None;
        self.window = None;
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        match self.repaint_at {
            Some(at) if Instant::now() >= at => {
                self.repaint_at = None;
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
                event_loop.set_control_flow(ControlFlow::Wait);
            }
            Some(at) => event_loop.set_control_flow(ControlFlow::WaitUntil(at)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }
}
