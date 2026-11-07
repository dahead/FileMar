//! Window management: opening windows (restored or new), closing them (the last one exits, or hides into the tray),
//! requests from the windows (new window, reopen closed window, tabs dropped outside their window) and the session
//! with every window's tabs and geometry.

use super::{Runner, WindowState};
use crate::app::{App, Request, TabBundle};
use egui::Pos2;
use filemar_core::session::{MAX_CLOSED_WINDOWS, WindowGeometry, WindowSession};
use std::sync::Arc;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId};

/// Raw handles of `window` for the platform layer.
fn native_window(window: &Window) -> Option<filemar_platform::dnd::NativeWindow> {
    use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
    let handle = window.window_handle().ok()?.as_raw();
    let display = window.display_handle().ok()?.as_raw();
    Some(filemar_platform::dnd::NativeWindow { window: handle, display })
}

/// New windows opened from a window are placed this far (physical pixels) below and right of it.
const CASCADE: i32 = 32;

impl Runner {
    pub(super) fn open_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        session: WindowSession,
        visible: bool,
    ) -> Result<WindowId, String> {
        let g = session.geometry;
        let mut attrs = Window::default_attributes()
            .with_title(filemar_core::APP_NAME)
            .with_inner_size(LogicalSize::new(g.width.max(480) as f64, g.height.max(320) as f64))
            .with_min_inner_size(LogicalSize::new(480.0, 320.0))
            // Own title bar (app::title_bar), so the tabs can live in it.
            .with_decorations(false)
            .with_visible(visible)
            .with_maximized(g.maximized);
        attrs = filemar_platform::window_attributes(attrs);
        if let (Some(x), Some(y)) = (g.x, g.y) {
            attrs = attrs.with_position(PhysicalPosition::new(x, y));
        }
        let window = Arc::new(event_loop.create_window(attrs).map_err(|e| format!("window: {e}"))?);
        let id = window.id();
        let ctx = egui::Context::default();
        let proxy = self.proxy.clone();
        ctx.set_request_repaint_callback(move |_| {
            let _ = proxy.send_event(super::UserEvent::Repaint(id));
        });
        let display = event_loop.owned_display_handle();
        let (renderer, selection) = self.renderers.create(&window, &display, &self.proxy)?;
        let mut app = App::new(session, self.fonts.clone());
        app.setup(&ctx, &self.shared);
        app.set_renderer(&ctx, self.renderers.info(renderer.as_ref()), &self.shared);
        let input = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let callback_proxy = self.proxy.clone();
        let events: filemar_platform::dnd::DndCallback = Arc::new(move |event| {
            let _ = callback_proxy.send_event(super::UserEvent::Dnd(id, event));
        });
        app.attach_dnd(native_window(&window).and_then(|w| self.shared.platform.attach_dnd(w, events)));
        let repaint_proxy = self.proxy.clone();
        let repaint: filemar_platform::chrome::Repaint = Arc::new(move || {
            let _ = repaint_proxy.send_event(super::UserEvent::Repaint(id));
        });
        app.chrome = native_window(&window).and_then(|w| self.shared.platform.attach_chrome(w, repaint.clone()));
        app.preview_host = native_window(&window).and_then(|w| self.shared.platform.attach_preview_host(w, repaint));
        let mut info = egui::ViewportInfo::default();
        egui_winit::update_viewport_info(&mut info, &ctx, &window, true);
        window.request_redraw();
        let modifiers = Default::default();
        self.list_window(&app.id);
        let state =
            WindowState { renderer, selection, input, info, ctx, app, repaint_at: None, visible, modifiers, window };
        self.windows.insert(id, state);
        self.order.push(id);
        self.shared.session_dirty = true;
        self.release_unused_gpu();
        Ok(id)
    }

    /// Opens a window with `bundle`'s tabs, placed near `near` (a window) or at `at` (screen position).
    pub(super) fn open_tabs_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        bundle: TabBundle,
        near: Option<WindowId>,
        at: Option<PhysicalPosition<i32>>,
    ) {
        self.open_tabs_window_id(event_loop, bundle, near, at);
    }

    /// [`Self::open_tabs_window`], returning the new window (`None` when it could not be created).
    pub(super) fn open_tabs_window_id(
        &mut self,
        event_loop: &ActiveEventLoop,
        bundle: TabBundle,
        near: Option<WindowId>,
        at: Option<PhysicalPosition<i32>>,
    ) -> Option<WindowId> {
        let mut geometry = WindowGeometry::default();
        if let Some(state) = near.and_then(|id| self.windows.get(&id)) {
            let size = state.window.inner_size().to_logical::<f64>(state.window.scale_factor());
            geometry.width = size.width as u32;
            geometry.height = size.height as u32;
            if let Ok(pos) = state.window.outer_position() {
                geometry.x = Some(pos.x + CASCADE);
                geometry.y = Some(pos.y + CASCADE);
            }
        }
        if let Some(at) = at {
            geometry.x = Some(at.x);
            geometry.y = Some(at.y);
        }
        let session = WindowSession {
            tabs: bundle.tabs,
            groups: bundle.groups,
            active_tab: bundle.active,
            geometry,
            ..Default::default()
        };
        self.open_window(event_loop, session, true).map_err(|e| eprintln!("cannot open a window: {e}")).ok()
    }

    /// Closes window `id`. The last window exits the app – or hides in the tray when it keeps running there.
    pub(super) fn close_window(&mut self, event_loop: &ActiveEventLoop, id: WindowId) {
        if self.windows.len() <= 1 {
            let settings = &self.shared.settings;
            if self.tray.is_some() && settings.keep_running_in_tray {
                self.hide_window(id);
            } else {
                self.try_exit(event_loop, Some(id));
            }
            return;
        }
        let Some(state) = self.forget_window(id) else { return };
        let mut closed = state.app.window_session();
        closed.closed_at = Some(chrono::Utc::now().timestamp());
        let list = &mut self.shared.session.closed_windows;
        list.push(closed);
        let excess = list.len().saturating_sub(MAX_CLOSED_WINDOWS);
        list.drain(..excess);
        self.shared.session_dirty = true;
        drop(state);
    }

    pub(super) fn hide_window(&mut self, id: WindowId) {
        if let Some(state) = self.windows.get_mut(&id) {
            state.window.set_visible(false);
            state.visible = false;
        }
    }

    /// Shows a hidden window again and brings it to the front.
    pub(super) fn show_window(&mut self, id: WindowId) {
        if let Some(state) = self.windows.get_mut(&id) {
            if !state.visible {
                state.window.set_visible(true);
                state.visible = true;
            }
            state.window.set_minimized(false);
            state.window.focus_window();
            state.window.request_redraw();
        }
    }

    /// Remembers position and size of a window that is neither maximized nor minimized.
    pub(super) fn track_geometry(&mut self, id: WindowId) {
        let Some(state) = self.windows.get_mut(&id) else { return };
        let w = &state.window;
        if w.is_maximized() || w.is_minimized() == Some(true) {
            return;
        }
        let size = w.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let logical = size.to_logical::<f64>(w.scale_factor());
        let g = &mut state.app.geometry;
        g.width = logical.width.round() as u32;
        g.height = logical.height.round() as u32;
        if let Ok(pos) = w.outer_position() {
            g.x = Some(pos.x);
            g.y = Some(pos.y);
        }
        self.shared.session_dirty = true;
    }

    /// Puts every window's state into the session (in focus order, most recent last).
    pub(super) fn collect_session(&mut self) {
        let mut windows = Vec::with_capacity(self.windows.len());
        for id in &self.order {
            if let Some(state) = self.windows.get_mut(id) {
                state.app.geometry.maximized = state.window.is_maximized();
                windows.push(state.app.window_session());
            }
        }
        self.shared.session.windows = windows;
    }

    /// Requests the window `source` made during its frame.
    pub(super) fn handle_requests(&mut self, event_loop: &ActiveEventLoop, source: WindowId) {
        for request in std::mem::take(&mut self.shared.requests) {
            match request {
                Request::NewWindow(bundle) => self.open_tabs_window(event_loop, bundle, Some(source), None),
                Request::ReopenClosedWindow => {
                    if let Some(mut session) = self.shared.session.closed_windows.pop() {
                        session.closed_at = None;
                        if let Err(e) = self.open_window(event_loop, session, true) {
                            eprintln!("cannot reopen the window: {e}");
                        }
                    }
                }
                Request::GiveTabs { bundle, window } => {
                    if self.window_by_session(&window).is_some() {
                        self.give_tabs_to(event_loop, source, bundle, &window);
                    } else if let Some(bundle) = self.give_to_peer(&window, bundle) {
                        self.give_tabs_to(event_loop, source, bundle, &window);
                    }
                }
                Request::MergeInto(window) => self.merge_into(event_loop, source, &window),
                Request::TabCmd { window, cmd } => self.send_tab_cmd(&window, cmd),
                Request::HoverTabs(hover) => self.hover_tabs(source, hover),
                Request::DropTabs { bundle, pointer } => {
                    self.set_tab_hover(None);
                    let screen = self.to_screen(source, pointer);
                    match screen.and_then(|p| self.window_at(p, Some(source))) {
                        Some((target, x)) => self.give_tabs(target, bundle, x),
                        None => {
                            if let Some(bundle) = self.drop_on_peer(screen, bundle) {
                                let at = screen.map(|p| PhysicalPosition::new(p.x as i32 - 80, p.y as i32 - 16));
                                self.open_tabs_window(event_loop, bundle, Some(source), at);
                            }
                        }
                    }
                }
                Request::MergeWindow(pointer) => {
                    self.set_tab_hover(None);
                    let screen = self.to_screen(source, pointer);
                    let target = screen.and_then(|p| self.window_at(p, Some(source)));
                    if let Some((target, x)) = target
                        && let Some(mut state) = self.forget_window(source)
                    {
                        self.give_tabs(target, state.app.take_all_tabs(), x);
                    } else if screen.is_some_and(|p| self.peer_at(p).is_some())
                        && let Some(mut state) = self.forget_window(source)
                    {
                        // Every tab moves to another process' window: this window closes.
                        let bundle = state.app.take_all_tabs();
                        if let Some(bundle) = self.drop_on_peer(screen, bundle) {
                            self.open_tabs_window(event_loop, bundle, None, None);
                        }
                    }
                }
                Request::Hide => self.hide_window(source),
                Request::CloseWindow(window) => {
                    if let Some(id) = self.window_by_session(&window) {
                        self.close_window(event_loop, id);
                    }
                }
                Request::ReleasePointer => {
                    if let Some(state) = self.windows.get_mut(&source) {
                        let events = &mut state.input.egui_input_mut().events;
                        let pos = state.ctx.pointer_latest_pos().unwrap_or_default();
                        let (button, modifiers) = (egui::PointerButton::Primary, egui::Modifiers::NONE);
                        events.push(egui::Event::PointerButton { pos, button, pressed: false, modifiers });
                        events.push(egui::Event::PointerGone);
                    }
                }
                Request::Exit => self.try_exit(event_loop, Some(source)),
                Request::RestartElevated => self.restart_elevated(event_loop),
                Request::InstallUpdate => self.install_update(event_loop),
                Request::ExitNow => {
                    self.shared.ops.cancel_all();
                    event_loop.exit();
                }
                Request::ExitWhenDone => self.exit_when_done = true,
            }
        }
    }

    /// Quits – unless file operations run: then a window asks what to do (`Request::ExitNow` / `ExitWhenDone`).
    pub(super) fn try_exit(&mut self, event_loop: &ActiveEventLoop, from: Option<WindowId>) {
        let running = self.shared.ops.active_count();
        if running == 0 {
            event_loop.exit();
            return;
        }
        let Some(id) = from.filter(|id| self.windows.contains_key(id)).or_else(|| self.order.last().copied()) else {
            event_loop.exit();
            return;
        };
        self.show_window(id);
        if let Some(state) = self.windows.get_mut(&id) {
            state.app.ask_exit(running);
            state.window.request_redraw();
        }
    }

    pub(super) fn give_tabs(&mut self, target: WindowId, bundle: TabBundle, x: f32) {
        if let Some(state) = self.windows.get_mut(&target) {
            state.app.receive_tabs(bundle, Some(x));
        }
        self.show_window(target);
        self.shared.session_dirty = true;
    }

    /// Screen position (physical pixels) of a point in window `id` (points). `None` where the window system does
    /// not tell window positions (Wayland).
    pub(super) fn to_screen(&self, id: WindowId, p: Pos2) -> Option<Pos2> {
        let state = self.windows.get(&id)?;
        let origin = state.window.inner_position().ok()?;
        let scale = state.window.scale_factor() as f32;
        Some(Pos2::new(origin.x as f32 + p.x * scale, origin.y as f32 + p.y * scale))
    }

    /// The visible window (other than `except`) under screen point `p`, with `p`'s x in its coordinates (points).
    pub(super) fn window_at(&self, p: Pos2, except: Option<WindowId>) -> Option<(WindowId, f32)> {
        // Most recently focused first: it is most likely on top.
        self.order.iter().rev().filter(|id| Some(**id) != except).find_map(|id| {
            let state = self.windows.get(id)?;
            if !state.visible {
                return None;
            }
            let origin = state.window.inner_position().ok()?;
            let size = state.window.inner_size();
            let inside = p.x >= origin.x as f32
                && p.y >= origin.y as f32
                && p.x < (origin.x + size.width as i32) as f32
                && p.y < (origin.y + size.height as i32) as f32;
            let scale = state.window.scale_factor() as f32;
            inside.then(|| (*id, (p.x - origin.x as f32) / scale))
        })
    }
}
