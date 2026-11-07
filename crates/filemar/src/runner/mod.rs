//! Own event loop runner (no eframe): any number of winit windows, each with its own egui context, egui-winit
//! input, [`Renderer`] and [`App`]; the state shared by all windows is [`Shared`]. Window management (open, close,
//! moving tabs between windows, the session) is in [`windows`], the tray icon and other instances in [`outside`].

mod outside;
mod peers;
mod renderer_switch;
mod tab_drag;
mod theme_shots;
mod transfer;
mod windows;

pub use peers::PeerWindow;
pub use renderer_switch::RendererInfo;

use crate::app::{App, Shared};
use crate::render::Renderer;
use filemar_core::machine::MachineCache;
use filemar_core::session::WindowSession;
use filemar_core::settings::RendererChoice;
use filemar_platform::TrayHandle;
use filemar_platform::instance::Primary;
use renderer_switch::{Renderers, Selection, UserEvent};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

/// The session is written at most this often while it keeps changing (window dragged, many navigations).
const SESSION_SAVE_INTERVAL: Duration = Duration::from_millis(1000);

/// What the runner needs besides the shared state.
pub struct Startup {
    pub renderer: RendererChoice,
    pub machine: MachineCache,
    pub config_dir: PathBuf,
    pub fonts: Option<egui::FontDefinitions>,
    /// Windows to open at start, and whether they are visible (start minimized to the tray).
    pub windows: Vec<(WindowSession, bool)>,
    /// This process is the single instance: later instances hand their command line to it.
    pub instance: Option<Primary>,
    /// Self-test mode (`FILEMAR_BENCH`).
    pub bench: Option<crate::bench::Bench>,
    /// What the command line asks to show, once the windows are open.
    pub launch: filemar_core::launch::Target,
}

/// Everything that belongs to one open window. Dropped while the display connection still exists (dropping it
/// after `run_app` returned crashed on Linux).
struct WindowState {
    // Field order matters: the renderer holds a surface of the window and must be dropped first.
    renderer: Box<dyn Renderer>,
    selection: Selection,
    input: egui_winit::State,
    info: egui::ViewportInfo,
    ctx: egui::Context,
    app: App,
    repaint_at: Option<Instant>,
    visible: bool,
    /// Modifier keys held (for AltGr text, see [`altgr_text`]).
    modifiers: winit::keyboard::ModifiersState,
    window: Arc<Window>,
}

struct Runner {
    shared: Shared,
    windows: HashMap<WindowId, WindowState>,
    /// Window ids, most recently focused last.
    order: Vec<WindowId>,
    proxy: EventLoopProxy<UserEvent>,
    renderers: Renderers,
    fonts: Option<egui::FontDefinitions>,
    /// Windows to open once the event loop runs.
    pending: Vec<(WindowSession, bool)>,
    /// The command line's target, shown after the pending windows opened.
    launch: Option<filemar_core::launch::Target>,
    instance: Option<Primary>,
    /// Tab exchange with other filemar processes.
    peers: Option<peers::Peers>,
    tray: Option<Box<dyn TrayHandle>>,
    last_session_save: Instant,
    error: Option<String>,
    started: Instant,
    /// The window showing a gap for tabs dragged from another window.
    tab_hover: Option<WindowId>,
    /// Quit once no file operation runs (the user chose "Exit when finished").
    exit_when_done: bool,
    /// Self-test, measured in the first window.
    bench: Option<(crate::bench::Bench, Option<WindowId>)>,
    /// Theme screenshots (`FILEMAR_THEME_SHOTS`), taken of the first window.
    shots: Option<(theme_shots::ThemeShots, Option<WindowId>)>,
}

pub fn run(shared: Shared, startup: Startup) -> Result<(), String> {
    let event_loop = EventLoop::<UserEvent>::with_user_event().build().map_err(|e| format!("event loop: {e}"))?;
    let proxy = event_loop.create_proxy();
    let mut runner = Runner {
        shared,
        windows: HashMap::new(),
        order: Vec::new(),
        proxy,
        renderers: Renderers::new(startup.renderer, startup.machine, startup.config_dir),
        fonts: startup.fonts,
        pending: startup.windows,
        launch: Some(startup.launch),
        instance: startup.instance,
        peers: None,
        tray: None,
        last_session_save: Instant::now(),
        error: None,
        started: Instant::now(),
        tab_hover: None,
        exit_when_done: false,
        bench: startup.bench.map(|b| (b, None)),
        shots: theme_shots::folder().map(|dir| (theme_shots::ThemeShots::new(dir), None)),
    };
    event_loop.run_app(&mut runner).map_err(|e| format!("event loop: {e}"))?;
    runner.error.map_or(Ok(()), Err)
}

impl Runner {
    fn paint(&mut self, event_loop: &ActiveEventLoop, id: WindowId) {
        let frame_start = Instant::now();
        let Some(state) = self.windows.get_mut(&id) else { return };
        egui_winit::update_viewport_info(&mut state.info, &state.ctx, &state.window, false);
        if let Some((bench, Some(window))) = &mut self.bench
            && *window == id
        {
            state.input.egui_input_mut().events.extend(bench.take_input());
        }
        let mut raw_input = state.input.take_egui_input(&state.window);
        raw_input.viewports.insert(egui::ViewportId::ROOT, state.info.clone());
        // Tab between the two lists: egui would move its widget focus on Tab before the app sees the key.
        if state.app.takes_tab(&state.ctx) {
            raw_input.events.retain(|e| match e {
                egui::Event::Key { key: egui::Key::Tab, pressed, modifiers, .. }
                    if !modifiers.ctrl && !modifiers.alt =>
                {
                    if *pressed {
                        state.app.tab_pressed = true;
                    }
                    false
                }
                _ => true,
            });
        }
        state.info.events.clear();

        let settings_version = self.shared.settings_version;
        let (app, shared) = (&mut state.app, &mut self.shared);
        let mut output = state.ctx.run_ui(raw_input, |ui| app.ui(ui, shared));
        state.input.handle_platform_output(&state.window, output.platform_output);
        let primitives = state.ctx.tessellate(output.shapes, output.pixels_per_point);
        let textures = state.selection.frame_textures(output.textures_delta);
        state.renderer.paint(&primitives, textures, output.pixels_per_point);
        crate::trace::first_frame();
        if let Some((shots, window)) = &mut self.shots
            && *window.get_or_insert(id) == id
        {
            match shots.after_frame(state.renderer.as_mut(), &mut self.shared) {
                theme_shots::Step::Continue => state.window.request_redraw(),
                theme_shots::Step::Done => event_loop.exit(),
            }
        }
        if let Some((bench, window)) = &mut self.bench
            && *window.get_or_insert(id) == id
        {
            let frame_ms = frame_start.elapsed().as_secs_f64() * 1000.0;
            if bench.after_frame(&state.ctx, &mut state.app, &mut self.shared, state.renderer.as_mut(), frame_ms) {
                state.window.request_redraw();
            }
        }

        let mut close = false;
        if let Some(viewport) = output.viewport_output.remove(&egui::ViewportId::ROOT) {
            close = viewport.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close));
            // Window commands from the UI: drag, resize, minimize, maximize, full screen, title, cursor.
            let mut actions = Vec::new();
            egui_winit::process_viewport_commands(
                &state.ctx,
                &mut state.info,
                viewport.commands,
                &state.window,
                &mut actions,
            );
            // `RequestPaste` (paste from a menu, e.g. in a terminal): the clipboard text arrives as a paste event.
            if actions.iter().any(|a| matches!(a, egui_winit::ActionRequested::Paste))
                && let Some(text) = state.input.clipboard_text()
            {
                state.input.egui_input_mut().events.push(egui::Event::Paste(text.replace("\r\n", "\n")));
                state.window.request_redraw();
            }
            if viewport.repaint_delay.is_zero() {
                state.window.request_redraw();
            } else if viewport.repaint_delay < Duration::from_secs(3600) {
                state.repaint_at = Some(Instant::now() + viewport.repaint_delay);
            }
        }
        // Another window follows a changed setting (theme, hidden items) in its next frame.
        if self.shared.settings_version != settings_version {
            self.redraw_all();
            self.sync_tray();
        }
        self.handle_requests(event_loop, id);
        if close {
            self.close_window(event_loop, id);
        }
    }

    fn redraw_all(&self) {
        for state in self.windows.values() {
            state.window.request_redraw();
        }
    }

    fn on_gpu_probed(&mut self, result: renderer_switch::ProbeResult) {
        let device = self.renderers.on_probe(result);
        for state in self.windows.values_mut() {
            if let Some(gpu) = state.selection.switch(device.as_ref(), &state.window) {
                // The new renderer is complete before the old one is dropped: no frame without a renderer.
                state.renderer = gpu;
                state.window.request_redraw();
                eprintln!("switched to {} after {} ms", state.renderer.name(), self.started.elapsed().as_millis());
            }
            let info = self.renderers.info(state.renderer.as_ref());
            state.app.set_renderer(&state.ctx, info, &self.shared);
        }
        self.release_unused_gpu();
    }

    /// Drops the shared GPU device once no window renders with it (see [`Renderers::release_unused`]). Without any
    /// window (between closing one and opening the next) the device stays.
    pub(super) fn release_unused_gpu(&mut self) {
        if self.windows.is_empty() {
            return;
        }
        let gpu_windows = self.windows.values().filter(|s| !s.renderer.is_cpu()).count();
        self.renderers.release_unused(gpu_windows);
    }

    /// Writes the session when it changed, at most every [`SESSION_SAVE_INTERVAL`]; returns when to check again.
    fn save_session_if_due(&mut self) -> Option<Instant> {
        if !self.shared.session_dirty {
            return None;
        }
        let due = self.last_session_save + SESSION_SAVE_INTERVAL;
        if Instant::now() < due {
            return Some(due);
        }
        self.collect_session();
        self.shared.save_session();
        self.last_session_save = Instant::now();
        None
    }
}

impl ApplicationHandler<UserEvent> for Runner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !self.windows.is_empty() || self.pending.is_empty() {
            return;
        }
        for (session, visible) in std::mem::take(&mut self.pending) {
            if let Err(e) = self.open_window(event_loop, session, visible) {
                self.error = Some(e);
                event_loop.exit();
                return;
            }
        }
        if let Some(target) = self.launch.take().filter(|t| *t != filemar_core::launch::Target::None) {
            self.on_launch(event_loop, target, false);
        }
        self.start_outside_connections();
        let (platform, proxy) = (self.shared.platform, self.proxy.clone());
        let _ = std::thread::Builder::new().name("accent".into()).spawn(move || {
            let _ = proxy.send_event(UserEvent::Accent(platform.accent_colors()));
        });
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Repaint(id) => {
                if let Some(state) = self.windows.get(&id) {
                    state.window.request_redraw();
                }
            }
            UserEvent::RepaintAll => self.redraw_all(),
            UserEvent::GpuProbed(result) => self.on_gpu_probed(result),
            UserEvent::Args(args) => self.on_args(event_loop, args),
            UserEvent::Tray(event) => self.on_tray(event_loop, event),
            UserEvent::Accent(Some(accent)) => {
                let rgb = |c: [u8; 3]| egui::Color32::from_rgb(c[0], c[1], c[2]);
                if crate::theme::palettes::set_system_accent(rgb(accent.light), rgb(accent.dark)) {
                    // Every window applies its theme again in its next frame.
                    self.shared.settings_version += 1;
                    self.redraw_all();
                }
            }
            UserEvent::Accent(None) => {}
            UserEvent::Peer(event) => self.on_peer(event_loop, event),
            UserEvent::Dnd(id, event) => {
                let Some(event) = self.tab_dnd(event_loop, id, event) else { return };
                if let Some(state) = self.windows.get_mut(&id) {
                    let scale = state.window.scale_factor() as f32 * state.ctx.zoom_factor();
                    let zoom = state.ctx.zoom_factor();
                    state.app.on_dnd(event, |p| {
                        let s = if p.physical { scale } else { zoom };
                        egui::Pos2::new(p.x / s, p.y / s)
                    });
                    state.window.request_redraw();
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(state) = self.windows.get_mut(&id) else { return };
        // Ctrl+C/X/V (and Shift+Del on Windows) become clipboard events only while a text field has the keyboard;
        // otherwise they stay key presses for the file commands (cut, copy, paste, delete permanently).
        if matches!(event, WindowEvent::KeyboardInput { .. }) {
            let text = state.app.keyboard_is_text(&state.ctx);
            state.input.set_clipboard_shortcuts(text);
        }
        let response = state.input.on_window_event(&state.window, &event);
        if let WindowEvent::ModifiersChanged(m) = &event {
            state.modifiers = m.state();
        }
        altgr_text(&mut state.input, state.modifiers, &event);
        match event {
            WindowEvent::CloseRequested => self.close_window(event_loop, id),
            WindowEvent::RedrawRequested => self.paint(event_loop, id),
            WindowEvent::Resized(size) => {
                state.renderer.resize(size.width, size.height);
                state.window.request_redraw();
                self.track_geometry(id);
            }
            WindowEvent::Moved(_) => self.track_geometry(id),
            WindowEvent::Focused(true) => {
                self.order.retain(|w| *w != id);
                self.order.push(id);
                // Coming from another process' window: its windows may have changed.
                if let Some(peers) = &self.peers {
                    peers.refresh();
                }
                if response.repaint {
                    state.window.request_redraw();
                }
            }
            _ if response.repaint => state.window.request_redraw(),
            _ => {}
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        let watch = crate::trace::ExitWatch::start();
        // The windows disappear at once; saving and cleaning up happen behind them.
        for state in self.windows.values() {
            state.window.set_visible(false);
        }
        watch.step("windows hidden");
        self.collect_session();
        self.shared.finish();
        watch.step("session and settings saved");
        self.tray = None;
        // Dropping the windows ends their shells (each session's I/O thread kills its process).
        self.windows.clear();
        if let Some(peers) = self.peers.take() {
            peers.leave(&self.shared.config_dir);
            watch.step("other filemar processes told");
        }
        watch.step("windows closed");
        self.renderers.release();
        watch.step("renderers released");
        crate::bench::exited();
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.exit_when_done && self.shared.ops.active_count() == 0 {
            event_loop.exit();
            return;
        }
        let now = Instant::now();
        let mut next = self.save_session_if_due();
        for state in self.windows.values_mut() {
            match state.repaint_at {
                Some(at) if now >= at => {
                    state.repaint_at = None;
                    state.window.request_redraw();
                }
                Some(at) => next = Some(next.map_or(at, |n: Instant| n.min(at))),
                None => {}
            }
        }
        event_loop.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}

/// Windows reports AltGr as Ctrl+Alt, and egui-winit drops typed text while Ctrl is held, so characters like
/// `@ \ { } [ ] | ~` of many keyboard layouts would never reach text fields or terminals. Text typed with Ctrl+Alt
/// that is printable and not a letter or digit is such a character: pass it on as text.
fn altgr_text(input: &mut egui_winit::State, m: winit::keyboard::ModifiersState, event: &WindowEvent) {
    let WindowEvent::KeyboardInput { event: key, .. } = event else { return };
    let Some(text) = key.text.as_deref() else { return };
    let printable = !text.is_empty() && text.chars().all(|c| !c.is_control() && !c.is_ascii_alphanumeric());
    if key.state.is_pressed() && m.control_key() && m.alt_key() && printable {
        input.egui_input_mut().events.push(egui::Event::Text(text.to_owned()));
    }
}
