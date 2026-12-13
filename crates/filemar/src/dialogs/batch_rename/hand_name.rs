//! A new name typed by hand in the batch rename preview: F2 or a double click on the new name opens a field in the
//! row (the name without its extension selected, F2 selects the next part), Enter or leaving the field takes the
//! name, Esc drops it. The item then keeps that name while the recipe changes, until ↺ gives it back to the recipe.

use super::dialog::BatchRename;
use crate::widgets::{InputEvent, TextInput};
use filemar_fs::path::NameShape;
use filemar_fs::rename::{NameChoice, NameOrigin};
use gpui::{AppContext as _, Context, Entity, Subscription, Window};

/// The field open in a row of the preview.
pub(super) struct NameEdit {
    index: usize,
    input: Entity<TextInput>,
    _sub: Subscription,
}

impl NameEdit {
    pub(super) fn index(&self) -> usize {
        self.index
    }

    pub(super) fn input(&self) -> &Entity<TextInput> {
        &self.input
    }
}

/// How the field was left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditEnd {
    /// Enter: the name is taken, the preview gets the keyboard back.
    Submit,
    /// The keyboard went elsewhere: the name is taken.
    Left,
    /// Esc: the name is dropped, the preview gets the keyboard back.
    Cancel,
}

impl BatchRename {
    /// Opens the field in the row `index` with the new name it shows.
    pub(super) fn begin_edit(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.running() {
            return;
        }
        let (Some(item), Some(preview)) = (self.plan().item(index), self.plan().previews().get(index)) else { return };
        let (name, shape) = (preview.new.clone(), NameShape::of(item.source.kind));
        let input = cx.new(|cx| TextInput::new(window, cx));
        input.update(cx, |i, cx| i.set_name(name, shape, cx));
        let sub = cx.subscribe_in(&input, window, |this, _, e: &InputEvent, window, cx| match e {
            InputEvent::Submit => this.end_edit(EditEnd::Submit, window, cx),
            InputEvent::Cancel => this.end_edit(EditEnd::Cancel, window, cx),
            // Switching to another window keeps the field open; it has the keyboard again when the window returns.
            InputEvent::Blur if window.is_window_active() => this.end_edit(EditEnd::Left, window, cx),
            _ => {}
        });
        TextInput::focus(&input, window, cx);
        self.set_selected(index);
        *self.name_edit_mut() = Some(NameEdit { index, input, _sub: sub });
        cx.notify();
    }

    /// F2 while the field is open: selects the next part of the name.
    pub(super) fn next_name_part(&mut self, cx: &mut Context<Self>) {
        if let Some(edit) = self.name_edit() {
            edit.input.update(cx, |i, cx| i.next_name_part(cx));
        }
    }

    fn end_edit(&mut self, end: EditEnd, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.name_edit_mut().take() else { return };
        if end != EditEnd::Cancel {
            let text = edit.input.read(cx).text().to_owned();
            let preview = &self.plan().previews()[edit.index];
            // Enter on the name the recipe gave leaves the item with the recipe.
            if !(preview.origin == NameOrigin::Recipe && preview.new == text) {
                self.plan_mut().set_name(edit.index, NameChoice::ByHand(text));
            }
        }
        if end != EditEnd::Left {
            window.focus(self.table_focus(), cx);
        }
        cx.notify();
    }

    /// ↺: the item at `index` takes its name from the recipe again.
    pub(super) fn reset_name(&mut self, index: usize, cx: &mut Context<Self>) {
        self.plan_mut().set_name(index, NameChoice::Recipe);
        cx.notify();
    }
}
