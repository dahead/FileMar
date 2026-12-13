//! The text field entity: it joins the text model ([`EditBuffer`]), what the last paint left behind ([`Painted`]),
//! the multi-line state ([`Area`]) and the owner's [`FieldOptions`], and turns keys ([`super::keys`]), the pointer
//! and the clipboard into changes of the model. Every change of the text emits [`InputEvent::Changed`].

use super::area::Area;
use super::buffer::{CaretMove, EditBuffer};
use super::event::InputEvent;
use super::history::Edit;
use super::keys::{self, KeyAction};
use super::menu::FieldAction;
use super::options::FieldOptions;
use super::painted::{Painted, PaintedLine};
use super::shape::Shape;
use crate::widgets::menu::{MenuEvent, PopupMenu};
use filemar_fs::path::NameShape;
use gpui::{
    App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, Subscription, Window,
};
use std::ops::Range;

pub(crate) struct TextInput {
    focus: FocusHandle,
    placeholder: SharedString,
    buffer: EditBuffer,
    painted: Painted,
    /// One line, or several ([`TextInput::multiline`]).
    shape: Shape,
    options: FieldOptions,
    /// A name being renamed ([`TextInput::set_name`]): whether it has an extension to keep apart.
    name_shape: Option<NameShape>,
    /// The left button went down in the field and selects while it moves.
    selecting: bool,
    /// The context menu, while it is open.
    menu: Option<FieldMenu>,
}

/// The field's open context menu: the menu, where it opened (window position) and the subscription that hears it
/// close.
pub(super) struct FieldMenu {
    pub(super) popup: Entity<PopupMenu>,
    pub(super) at: Point<Pixels>,
    _closed: Subscription,
}

/// What the field's elements and input handler read.
pub(super) struct FieldParts<'a> {
    pub(super) buffer: &'a EditBuffer,
    pub(super) painted: &'a Painted,
    pub(super) shape: &'a Shape,
    pub(super) placeholder: &'a SharedString,
    pub(super) options: FieldOptions,
    pub(super) focus: &'a FocusHandle,
}

impl EventEmitter<InputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextInput {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // A Tab stop: dialogs move through their fields and controls with Tab (`focus::dialog_keys`).
        let focus = cx.focus_handle().tab_stop(true);
        // The field's own menu taking the keyboard is no leaving: an edit behind it stays open.
        cx.on_blur(&focus, window, |this, _, cx| {
            if this.menu.is_none() {
                cx.emit(InputEvent::Blur);
            }
        })
        .detach();
        TextInput {
            focus,
            placeholder: SharedString::default(),
            buffer: EditBuffer::default(),
            painted: Painted::default(),
            shape: Shape::Line(PaintedLine::default()),
            options: FieldOptions::default(),
            name_shape: None,
            selecting: false,
            menu: None,
        }
    }

    pub(crate) fn with_placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// A field of several lines, `rows` of them visible: Enter starts a new line and Ctrl+Enter submits; lines do
    /// not wrap, they move sideways together to keep the caret in view, and the field scrolls vertically.
    pub(crate) fn multiline(mut self, rows: usize) -> Self {
        self.shape = Shape::Area(Area::new(rows));
        self
    }

    /// Lines visible without scrolling (1 for a one-line field).
    pub(crate) fn rows(&self) -> usize {
        self.shape.rows()
    }

    /// How the field behaves towards its owner (forwarded keys, masked, the owner pastes).
    pub(crate) fn options_mut(&mut self) -> &mut FieldOptions {
        &mut self.options
    }

    pub(crate) fn text(&self) -> &str {
        self.buffer.text()
    }

    pub(crate) fn set_placeholder(&mut self, text: impl Into<SharedString>) {
        self.placeholder = text.into();
    }

    /// Replaces the text; the caret goes to the end. Emits no [`InputEvent::Changed`].
    pub(crate) fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.buffer.set_text(text.into());
        cx.notify();
    }

    /// Selects `range` (byte offsets, clamped to character boundaries), e.g. the name without the extension.
    pub(crate) fn select(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.buffer.select(range);
        cx.notify();
    }

    /// A name to rename: sets it and selects the name without its extension; further [`Self::next_name_part`] calls
    /// (F2) cycle the selection (`path::rename_selection`).
    pub(crate) fn set_name(&mut self, name: impl Into<String>, shape: NameShape, cx: &mut Context<Self>) {
        self.set_text(name, cx);
        self.name_shape = Some(shape);
        let range = filemar_fs::path::rename_selection(self.buffer.text(), shape, None);
        self.select(range, cx);
    }

    /// F2 while a name set by [`Self::set_name`] is edited: selects the next part of the name, the typed text
    /// stays. Nothing for other fields.
    pub(crate) fn next_name_part(&mut self, cx: &mut Context<Self>) {
        let Some(shape) = self.name_shape else { return };
        let range = filemar_fs::path::rename_selection(self.buffer.text(), shape, Some(self.buffer.selected()));
        self.select(range, cx);
    }

    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        self.select(0..self.buffer.text().len(), cx);
    }

    /// The selected bytes (empty at the caret).
    pub(crate) fn selection(&self) -> Range<usize> {
        self.buffer.selected()
    }

    /// Puts `text` in place of `range` (byte offsets, clamped to character boundaries) as one undo step, the caret
    /// after it; for owners that paste themselves (`owner_pastes`).
    pub(crate) fn insert_pasted(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        let range = self.buffer.char_floor(range.start)..self.buffer.char_floor(range.end.max(range.start));
        self.buffer.edit(Edit::Other, range, text);
        self.edited(cx);
    }

    /// Gives `input` the keyboard focus.
    pub(crate) fn focus(input: &gpui::Entity<TextInput>, window: &mut Window, cx: &mut App) {
        let focus = input.read(cx).focus.clone();
        window.focus(&focus, cx);
    }

    pub(crate) fn is_focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    pub(super) fn parts(&self) -> FieldParts<'_> {
        FieldParts {
            buffer: &self.buffer,
            painted: &self.painted,
            shape: &self.shape,
            placeholder: &self.placeholder,
            options: self.options,
            focus: &self.focus,
        }
    }

    pub(super) fn parts_mut(&mut self) -> (&mut EditBuffer, &mut Painted, &mut Shape) {
        (&mut self.buffer, &mut self.painted, &mut self.shape)
    }

    /// The text changed: Up / Down aim at the new column, the owner hears of it, the field redraws.
    pub(super) fn edited(&mut self, cx: &mut Context<Self>) {
        self.shape.forget_goal();
        cx.emit(InputEvent::Changed);
        cx.notify();
    }

    /// The caret moved: Up / Down aim at the new column, the field redraws.
    fn moved(&mut self, cx: &mut Context<Self>) {
        self.shape.forget_goal();
        cx.notify();
    }

    pub(super) fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let action = keys::key_action(e, &self.buffer, self.options, self.shape.area().map(Area::rows));
        if self.apply(action, window, cx) {
            cx.stop_propagation();
        }
    }

    /// Carries out what a key does; false when the key is not the field's.
    fn apply(&mut self, action: KeyAction, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match action {
            KeyAction::Pass => return false,
            KeyAction::Caret { to, how } => {
                self.buffer.caret_to(to, how);
                self.moved(cx);
            }
            KeyAction::Lines { by, how } => {
                // Only a field of several lines maps keys to line moves.
                let Some(area) = self.shape.area() else { return true };
                let (to, goal) = area.line_move(&self.buffer, by, window);
                self.buffer.caret_to(to, how);
                self.moved(cx);
                if let Some(area) = self.shape.area_mut() {
                    area.set_goal(goal);
                }
            }
            KeyAction::Delete { to, kind } => {
                if self.buffer.delete_to(to, kind) {
                    self.edited(cx);
                }
            }
            KeyAction::Cut => {
                self.copy(cx);
                if self.buffer.delete_to(self.buffer.caret(), Edit::Other) {
                    self.edited(cx);
                }
            }
            KeyAction::SelectAll => self.select_all(cx),
            KeyAction::Copy => self.copy(cx),
            KeyAction::History(step) => {
                if self.buffer.undo(step) {
                    cx.emit(InputEvent::Changed);
                    cx.notify();
                }
            }
            KeyAction::Paste => self.paste(cx),
            KeyAction::NewLine => {
                self.buffer.edit(Edit::Typing, self.buffer.selected(), "\n");
                self.edited(cx);
            }
            KeyAction::Event(event) => cx.emit(event),
        }
        true
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if self.buffer.has_selection() && !self.options.masked {
            cx.write_to_clipboard(ClipboardItem::new_string(self.buffer.text()[self.buffer.selected()].to_owned()));
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if self.options.owner_pastes {
            cx.emit(InputEvent::Paste);
            return;
        }
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = self.shape.clean_paste(&text);
            self.buffer.edit(Edit::Other, self.buffer.selected(), &text);
            self.edited(cx);
        }
    }

    fn index_at(&self, position: Point<Pixels>, window: &Window) -> usize {
        self.shape.index_at(&self.buffer, &self.painted, position, window)
    }

    pub(super) fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let at = self.index_at(e.position, window);
        if e.click_count >= 2 {
            let start = self.buffer.word_start(self.buffer.next_boundary(at).min(self.buffer.text().len()));
            let end = self.buffer.word_end(start);
            self.select(start..end, cx);
            return;
        }
        self.selecting = true;
        self.buffer.caret_to(at, CaretMove::of(e.modifiers));
        self.moved(cx);
    }

    /// A right click: the caret goes there unless it hit the selection, and the field's context menu opens.
    pub(super) fn right_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        window.focus(&self.focus, cx);
        let at = self.index_at(e.position, window);
        let selected = self.buffer.selected();
        if !(self.buffer.has_selection() && selected.start <= at && at <= selected.end) {
            self.buffer.caret_to(at, CaretMove::Move);
            self.moved(cx);
        }
        let field = cx.entity().downgrade();
        let run = move |action: FieldAction, window: &mut Window, cx: &mut App| {
            let _ = field.update(cx, |this, cx| {
                let key = action.key_action(&this.buffer);
                this.apply(key, window, cx);
            });
        };
        let entries = super::menu::entries(&self.buffer, self.options, run);
        let popup = PopupMenu::open(entries, window, cx);
        let closed = cx.subscribe_in(&popup, window, |this, _, _: &MenuEvent, window, cx| this.menu_closed(window, cx));
        self.menu = Some(FieldMenu { popup, at: e.position, _closed: closed });
        cx.notify();
    }

    /// The context menu closed: the keyboard comes back to the field unless the click that closed it gave it to
    /// something else, which the owner then hears as the field losing it.
    fn menu_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else { return };
        let menu_had_it = window.focused(cx).is_none_or(|f| f == menu.popup.focus_handle(cx));
        if menu_had_it || self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        } else {
            cx.emit(InputEvent::Blur);
        }
        cx.notify();
    }

    pub(super) fn menu(&self) -> Option<&FieldMenu> {
        self.menu.as_ref()
    }

    pub(super) fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.selecting = false;
    }

    pub(super) fn mouse_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.selecting && e.pressed_button == Some(MouseButton::Left) {
            let at = self.index_at(e.position, window);
            self.buffer.select_to(at);
            self.moved(cx);
        }
    }
}
