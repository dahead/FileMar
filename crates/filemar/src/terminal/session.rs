//! One embedded shell as a GPUI entity: the [`Shell`] and what its view shows ([`TermView`]), joined by the input
//! handlers – keys, mouse, wheel, clipboard – which ask the view what an event does and write the result to the
//! shell. Output wakes a task that redraws once per burst and tells the window when the title or exit state changed.

use super::input::{self, KeyAction};
use super::io::Wake;
use super::shell::Shell;
use super::view::{Drag, Press, TermView};
use crate::widgets::drag;
use filemar_core::launch::ShellId;
use filemar_fs::path::LocalPath;
use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, KeyDownEvent,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollWheelEvent, Task, Window,
};
use std::sync::Arc;

/// What a session tells the window: its title changed or its shell ended (the strip and tabs follow).
pub(crate) enum TermEvent {
    Changed,
}

filemar_fs::serial_type!(
    /// A terminal session's id, unique in the process: the key a parked session is taken back by.
    pub(crate) TermSessionId
);

pub(crate) struct TermSession {
    id: TermSessionId,
    shell: Shell,
    view: TermView,
    focus: FocusHandle,
    /// Title and exit state last reported to the window.
    reported: (String, bool),
    _pump: Task<()>,
}

impl EventEmitter<TermEvent> for TermSession {}

impl TermSession {
    fn new(shell_id: Option<ShellId>, dir: Option<LocalPath>, cx: &mut Context<Self>) -> TermSession {
        use futures::StreamExt as _;
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
        let wake: Wake = Arc::new(move || {
            let _ = tx.unbounded_send(());
        });
        // Output wakes this task; wake-ups that piled up while a frame was drawn are merged into one redraw.
        let pump = cx.spawn(async move |this, cx| {
            while rx.next().await.is_some() {
                while rx.try_recv().is_ok() {}
                if this.update(cx, |s, cx| s.output_arrived(cx)).is_err() {
                    break;
                }
            }
        });
        TermSession {
            id: TermSessionId::new(),
            shell: Shell::new(shell_id, dir, wake),
            view: TermView::default(),
            focus: cx.focus_handle(),
            reported: (String::new(), false),
            _pump: pump,
        }
    }

    /// A new session entity for `shell_id` (`None`: the default shell) in `dir` (`None`: no folder known, the shell
    /// reports that it cannot start).
    pub(crate) fn create(shell_id: Option<ShellId>, dir: Option<LocalPath>, cx: &mut App) -> Entity<TermSession> {
        cx.new(|cx| TermSession::new(shell_id, dir, cx))
    }

    fn output_arrived(&mut self, cx: &mut Context<Self>) {
        let now = (self.shell.title(), self.shell.exited());
        if now != self.reported {
            self.reported = now;
            cx.emit(TermEvent::Changed);
        }
        cx.notify();
    }

    pub(crate) fn id(&self) -> TermSessionId {
        self.id
    }

    pub(crate) fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    pub(crate) fn shell(&self) -> &Shell {
        &self.shell
    }

    pub(crate) fn shell_mut(&mut self) -> &mut Shell {
        &mut self.shell
    }

    pub(crate) fn view(&self) -> &TermView {
        &self.view
    }

    pub(super) fn view_mut(&mut self) -> &mut TermView {
        &mut self.view
    }

    pub(super) fn parts_mut(&mut self) -> (&mut Shell, &mut TermView) {
        (&mut self.shell, &mut self.view)
    }

    /// Sends typed input: follows the output again and ends the selection (like Windows Terminal).
    pub(super) fn typed(&mut self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        self.view.follow_output();
        self.shell.write(bytes);
    }

    pub(crate) fn copy(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.view.selected_text(&self.shell.term()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub(crate) fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else { return };
        let mut out = Vec::new();
        filemar_term::encode_paste(&text, &self.shell.modes(), &mut out);
        self.typed(out);
        cx.notify();
    }

    /// Ends the shell and starts a new one of the same kind in its folder (when it is shown next).
    pub(crate) fn restart(&mut self, cx: &mut Context<Self>) {
        self.shell.restart();
        self.view = TermView::default();
        cx.notify();
    }

    /// Empties the history (Clear scrollback).
    pub(crate) fn clear_history(&mut self, cx: &mut Context<Self>) {
        self.view.clear();
        self.shell.term().clear_history();
        cx.notify();
    }

    pub(super) fn key_down(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match input::key_action(&e.keystroke, self.view.has_selection(), &self.shell.modes(), cx) {
            KeyAction::Pass => return, // a window shortcut bubbles up; text arrives through the input handler
            KeyAction::Copy => self.copy(cx),
            KeyAction::Paste => self.paste(cx),
            KeyAction::Page(direction) => self.view.page(direction, &self.shell.term()),
            KeyAction::Send(bytes) => self.typed(bytes),
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let press = self.view.press(e, &self.shell.term());
        match press {
            Press::Report(bytes) => {
                self.shell.write(bytes);
                cx.stop_propagation();
            }
            Press::Select => cx.notify(),
            // The right button without mouse reporting: the area's context menu.
            Press::Ignored => {}
        }
    }

    /// Pointer moves while a button is held (anywhere in the window): selection or reported motion.
    fn drag_to(&mut self, at: Point<Pixels>, _: &mut Window, cx: &mut Context<Self>) {
        let drag = self.view.drag(at, &self.shell.term());
        match drag {
            Drag::Report(bytes) => self.shell.write(bytes),
            Drag::Selected => cx.notify(),
            Drag::Unchanged => {}
        }
    }

    /// The button went up (anywhere in the window).
    fn drag_end(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let bytes = self.view.release(&self.shell.term());
        self.shell.write(bytes);
        cx.notify();
    }

    /// Hovering without a button: reported to programs that track all motion (mode 1003).
    pub(super) fn mouse_move(&mut self, e: &MouseMoveEvent, _: &mut Window, _: &mut Context<Self>) {
        let bytes = self.view.hover(e, &self.shell.term());
        self.shell.write(bytes);
    }

    /// While a button is held: follows the pointer outside the view, too.
    pub(super) fn drag_tracker(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.view.tracking().then(|| drag::tracker(cx, Self::drag_to, Self::drag_end))
    }

    /// Wheel: reported to the program, arrow keys in full-screen programs without mouse support, else the history.
    pub(super) fn scroll_wheel(&mut self, e: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(bytes) = self.view.wheel(e, &self.shell.term()) else { return };
        self.shell.write(bytes);
        cx.stop_propagation();
        cx.notify();
    }
}
