//! The window's side of file drag & drop: publishing the drag of the frame (started in the file list, or files
//! from outside reported by the platform), carrying out the drop on the target the frame found (a copy or move
//! operation), answering the platform's drop target with the effect, dragging files out of the window when the
//! pointer leaves it, and the badge next to the pointer ("Move to Documents").

use super::{App, Request, Shared};
use crate::drop::{self, Drag, FileDrag};
use crate::theme::{self, metrics as m};
use egui::{Align2, Context, Id, LayerId, Order, Pos2, vec2};
use filemar_core::file_ops::OpKind;
use filemar_platform::dnd::{DndEvent, DndWindow, DragKeys, DropEffect, DropEffects};
use std::path::PathBuf;
use std::sync::Arc;

/// Files from outside over the window.
struct External {
    pos: Pos2,
    paths: Arc<[PathBuf]>,
    keys: Option<DragKeys>,
}

struct PendingDrop {
    pos: Pos2,
    paths: Arc<[PathBuf]>,
    effect: Option<DropEffect>,
}

/// Extracted ZIP items (or the error) and the folder they were dropped on.
type LateDrop = (Result<Vec<PathBuf>, String>, PathBuf);

#[derive(Default)]
pub(super) struct DndState {
    /// The platform's drag & drop connection of this window.
    window: Option<Box<dyn DndWindow>>,
    external: Option<External>,
    pending_drop: Option<PendingDrop>,
    /// Effect last given to the platform.
    answered: DropEffect,
    volumes: Option<Arc<Vec<PathBuf>>>,
    /// Files are being dragged out of the window by the system.
    dragging_out: bool,
    /// The system refused to take the current drag over (it stays inside the window).
    out_refused: bool,
    /// ZIP items dropped before their extraction finished: (extracted files or error, target folder).
    late_drops: Arc<std::sync::Mutex<Vec<LateDrop>>>,
}

impl App {
    /// The platform's drag & drop connection (set by the runner once the window exists).
    pub fn attach_dnd(&mut self, window: Option<Box<dyn DndWindow>>) {
        self.dnd.window = window;
    }

    /// A drag & drop event of the platform; positions are already in window points.
    pub fn on_dnd(&mut self, event: DndEvent, to_points: impl Fn(filemar_platform::dnd::DropPos) -> Pos2) {
        match event {
            DndEvent::Over { pos, paths, keys } => {
                let paths = if paths.is_empty() {
                    self.dnd.external.as_ref().map_or(paths, |e| e.paths.clone())
                } else {
                    paths
                };
                self.dnd.external = Some(External { pos: to_points(pos), paths, keys });
            }
            DndEvent::Leave => self.dnd.external = None,
            DndEvent::Drop { pos, paths, effect } => {
                self.dnd.external = None;
                self.dnd.pending_drop = Some(PendingDrop { pos: to_points(pos), paths, effect });
            }
            DndEvent::DragEnded(_) => self.dnd.dragging_out = false,
            // Tab drags between windows are the runner's (`runner::tab_drag`).
            DndEvent::TabsOver { .. } | DndEvent::TabsDrop { .. } => {}
        }
    }

    /// Hands the current tab drag to the system; false where the app follows it itself.
    pub(super) fn start_native_tab_drag(&self) -> bool {
        self.dnd.window.as_ref().is_some_and(|w| w.start_tab_drag().is_ok())
    }

    /// Start of the frame: publishes the drag of this frame for the drop targets.
    pub(super) fn dnd_begin(&mut self, ctx: &Context, shared: &Shared) {
        let volumes = match &self.dnd.volumes {
            Some(v) => v.clone(),
            None => {
                let v = Arc::new(shared.locations.get().map(|l| drop::volumes(l)).unwrap_or_default());
                if shared.locations.get().is_some() {
                    self.dnd.volumes = Some(v.clone());
                }
                v
            }
        };
        let case = shared.platform.path_case();
        let mods = ctx.input(|i| i.modifiers);
        let own_keys = DragKeys { ctrl: mods.command || mods.ctrl, shift: mods.shift, alt: mods.alt };
        // X11: winit's own drop target delivers dropped files through egui.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() && self.dnd.pending_drop.is_none() {
            let pos = ctx.pointer_latest_pos().unwrap_or_else(|| ctx.content_rect().center());
            self.dnd.pending_drop = Some(PendingDrop { pos, paths: dropped.into(), effect: None });
        }
        let drag = if let Some(d) = &self.dnd.pending_drop {
            Some(Drag::new(d.paths.clone(), d.pos, own_keys, false, volumes, case))
        } else if let Some(payload) = self.internal_payload(ctx) {
            let pos = ctx.pointer_latest_pos().unwrap_or(Pos2::new(-1.0, -1.0));
            Some(
                Drag::new(payload.paths.clone(), pos, own_keys, true, volumes, case)
                    .with_prepared(payload.prepared.clone()),
            )
        } else {
            self.dnd.external.as_ref().map(|e| {
                let keys = e.keys.unwrap_or_default();
                Drag::new(e.paths.clone(), e.pos, keys, false, volumes, case)
            })
        };
        drop::begin_frame(ctx, drag);
    }

    fn internal_payload(&mut self, ctx: &Context) -> Option<Arc<FileDrag>> {
        let payload = egui::DragAndDrop::payload::<FileDrag>(ctx);
        if payload.is_none() {
            self.dnd.out_refused = false;
        }
        payload
    }

    /// End of the frame: carries out a drop, answers the platform, drags out of the window, draws the badge.
    pub(super) fn dnd_end(&mut self, ctx: &Context, shared: &mut Shared) {
        self.finish_late_drops(shared);
        let Some(drag) = drop::current(ctx) else {
            self.answer(DropEffect::None);
            return;
        };
        let target = drop::take_target(ctx);
        let effect = target.as_ref().map_or(DropEffect::None, |t| t.effect);
        if let Some(pending) = self.dnd.pending_drop.take() {
            self.answer(DropEffect::None);
            // The target decides whether the drop is possible; the effect the source agreed on wins.
            let effect = match pending.effect {
                _ if effect == DropEffect::None => DropEffect::None,
                Some(agreed @ (DropEffect::Copy | DropEffect::Move)) => agreed,
                Some(_) => DropEffect::None,
                None => effect,
            };
            if let Some(t) = target {
                self.drop_files(drag.paths.to_vec(), t.folder, effect, shared);
            }
            return;
        }
        if drag.internal {
            let released = ctx.input(|i| i.pointer.primary_released());
            if released {
                egui::DragAndDrop::clear_payload(ctx);
                if let Some(t) = target {
                    self.drop_internal(ctx, &drag, t.folder, effect, shared);
                }
                return;
            }
            if !ctx.content_rect().contains(drag.pos) && self.drag_out(ctx, &drag, shared) {
                return;
            }
        } else {
            self.answer(effect);
        }
        if let Some(t) = &target {
            paint_badge(ctx, &drag, effect, &t.folder, shared);
        }
    }

    fn answer(&mut self, effect: DropEffect) {
        if self.dnd.answered != effect {
            self.dnd.answered = effect;
            if let Some(w) = &self.dnd.window {
                w.set_drop_effect(effect);
            }
        }
    }

    /// The pointer left the window during a drag: the system takes the drag over (to other applications and
    /// other filemar windows). Returns false where that is not possible (the drag stays inside the window).
    fn drag_out(&mut self, ctx: &Context, drag: &Drag, shared: &mut Shared) -> bool {
        if self.dnd.dragging_out || self.dnd.out_refused {
            return false;
        }
        let Some(window) = &self.dnd.window else { return false };
        // ZIP items leave as their extracted copies, once these are ready (copy only).
        let (paths, allowed) = match drag.prepared.as_ref().map(|p| p.get()) {
            None => (drag.paths.to_vec(), DropEffects::COPY_MOVE),
            Some(Some(Ok(paths))) => (paths.clone(), DropEffects { copy: true, move_: false, link: false }),
            Some(Some(Err(_))) => {
                self.dnd.out_refused = true;
                return false;
            }
            Some(None) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
                return false;
            }
        };
        match window.start_drag(&paths, allowed) {
            Ok(()) => {
                self.dnd.dragging_out = true;
                egui::DragAndDrop::clear_payload(ctx);
                // The system owns the pointer now; egui never sees the button go up.
                shared.requests.push(Request::ReleasePointer);
                true
            }
            Err(e) => {
                if e.kind() != std::io::ErrorKind::Unsupported {
                    eprintln!("cannot drag files out: {e}");
                }
                // Do not try again with every pointer move.
                self.dnd.out_refused = true;
                false
            }
        }
    }

    /// A drop of a drag started in this window; ZIP items are copied from their extracted files (waiting for them
    /// in the background if the extraction is still running).
    fn drop_internal(&mut self, ctx: &Context, drag: &Drag, folder: PathBuf, effect: DropEffect, shared: &mut Shared) {
        let Some(prepared) = &drag.prepared else {
            self.drop_files(drag.paths.to_vec(), folder, effect, shared);
            return;
        };
        if effect == DropEffect::None {
            return;
        }
        match prepared.get() {
            Some(result) => {
                let result = result.clone();
                self.dnd.late_drops.lock().unwrap_or_else(|e| e.into_inner()).push((result, folder));
                self.finish_late_drops(shared);
            }
            None => {
                let (cell, done, ctx) = (prepared.clone(), self.dnd.late_drops.clone(), ctx.clone());
                let _ = std::thread::Builder::new().name("zip-drop".into()).spawn(move || {
                    let result = cell.wait().clone();
                    done.lock().unwrap_or_else(|e| e.into_inner()).push((result, folder));
                    ctx.request_repaint();
                });
            }
        }
    }

    /// Copies ZIP items whose extraction finished after their drop.
    fn finish_late_drops(&mut self, shared: &mut Shared) {
        let ready = std::mem::take(&mut *self.dnd.late_drops.lock().unwrap_or_else(|e| e.into_inner()));
        for (result, folder) in ready {
            match result {
                Ok(paths) => self.drop_files(paths, folder, DropEffect::Copy, shared),
                Err(e) => {
                    if let Some(list) = self.list_mut() {
                        list.show_message(filemar_core::tf!("Cannot extract from the ZIP file: {}", e), true);
                    }
                }
            }
        }
    }

    /// Runs the drop: a copy or move operation into `folder`.
    fn drop_files(&mut self, paths: Vec<PathBuf>, folder: PathBuf, effect: DropEffect, shared: &mut Shared) {
        let kind = match effect {
            DropEffect::Copy => OpKind::Copy,
            DropEffect::Move => OpKind::Move,
            DropEffect::None | DropEffect::Link => return,
        };
        shared.ops.start(kind, paths, Some(folder), &self.id);
    }
}

/// "Move to Documents · 3 items" next to the pointer.
fn paint_badge(ctx: &Context, drag: &Drag, effect: DropEffect, folder: &std::path::Path, shared: &Shared) {
    let Some(label) = drop::effect_label(effect, folder) else { return };
    let n = drag.paths.len();
    let text = if n == 1 { label } else { filemar_core::tf!("{}  ·  {} items", label, n) };
    let palette = theme::palette_ctx(shared.settings.theme, ctx);
    let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("drag_badge")));
    let font = egui::TextStyle::Small.resolve(&ctx.global_style());
    let galley = painter.layout_no_wrap(text, font, palette.text);
    let pos = drag.pos + vec2(16.0, 20.0);
    let rect = Align2::LEFT_TOP.anchor_size(pos, galley.size() + vec2(16.0, 8.0));
    painter.rect_filled(rect, m::RADIUS_CONTROL, palette.popup);
    painter.rect_stroke(rect, m::RADIUS_CONTROL, egui::Stroke::new(1.0, palette.divider), egui::StrokeKind::Inside);
    painter.galley(rect.min + vec2(8.0, 4.0), galley, palette.text);
}
