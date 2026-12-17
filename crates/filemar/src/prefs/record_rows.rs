//! The parts every list editor of the settings pages shares (custom commands, own shells, folder programs, saved
//! searches): text fields typed into a record known by its id, moving, removing with "Undo", and the rows of a
//! program list (name, program, arguments, Remove).

use super::dialog::{SettingsDialog, SettingsEvent};
use super::parts::Parts;
use super::parts::list_editor::ListEditor;
use super::rows::Rows;
use crate::app_state::settings_store::SettingsStore;
use crate::widgets::controls::{help_text, link, small_button};
use crate::widgets::modal;
use crate::widgets::{InputEvent, TextInput, text_field};
use filemar_core::copy_path::PathStyle;
use filemar_core::folder_apps::FolderApp;
use filemar_core::launch::CustomShell;
use filemar_core::program::{ArgTemplate, Placeholder, Program, ProgramCall};
use filemar_core::records::{Identified, RecordList};
use filemar_core::settings::Settings;
use filemar_core::step::Step;
use filemar_i18n::{t, tf};
use filemar_ui_base::theme::metrics as m;
use gpui::{
    App, AppContext as _, Context, Entity, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};
use std::borrow::Cow;

/// A list of records edited on a settings page, by the settings list it is and the page's state of it.
pub(crate) trait EditedList: Identified + Clone + 'static {
    /// The list in the settings.
    fn list(s: &mut Settings) -> &mut Vec<Self>;

    /// The page's state of the list.
    fn editor(parts: &Parts) -> &ListEditor<Self>;

    fn editor_mut(parts: &mut Parts) -> &mut ListEditor<Self>;

    /// The record's name, in "Removed …".
    fn name(&self) -> &str;
}

/// A record whose text fields are typed into.
pub(crate) trait EditedRecord: EditedList {
    /// A text field of the record.
    type Field: Copy + 'static;

    /// The text fields, in the order shown.
    const FIELDS: &'static [Self::Field];

    /// What an empty field shows.
    fn placeholder(field: Self::Field) -> &'static str;

    /// The field's text: the typed value in its canonical spelling.
    fn text(&self, field: Self::Field) -> Cow<'_, str>;

    fn set_text(&mut self, field: Self::Field, text: String);
}

/// The text fields of `record` in [`EditedRecord::FIELDS`]' order, made when first asked for; what is typed reaches
/// the record of this id once typing pauses.
pub(super) fn fields<T: EditedRecord>(
    d: &mut SettingsDialog,
    record: &T,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> Vec<Entity<TextInput>> {
    let id = record.id();
    if let Some(inputs) = T::editor(d.parts()).fields_of(id) {
        return inputs;
    }
    let (mut inputs, mut subs) = (Vec::new(), Vec::new());
    for &field in T::FIELDS {
        let input =
            cx.new(|cx| TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(T::placeholder(field)));
        let text = record.text(field).into_owned();
        input.update(cx, |f, cx| f.set_text(text, cx));
        subs.push(cx.subscribe(&input, move |d, input, e: &InputEvent, cx| match e {
            InputEvent::Changed => {
                let text = input.read(cx).text().to_owned();
                d.change_typed(cx, move |s| {
                    if let Some(record) = T::list(s).by_id_mut(id) {
                        record.set_text(field, text);
                    }
                });
            }
            InputEvent::Cancel => cx.emit(SettingsEvent::Close),
            _ => {}
        }));
        inputs.push(input);
    }
    T::editor_mut(d.parts_mut()).add_fields(id, inputs.clone(), subs);
    inputs
}

/// Adds `record` at the end of the list.
pub(super) fn add<T: EditedList>(record: T, cx: &mut App) {
    SettingsStore::update(cx, |s| T::list(s).push(record));
}

/// Moves record `id` one place up or down.
pub(super) fn step<T: EditedList>(id: T::Id, step: Step, cx: &mut App) {
    SettingsStore::update(cx, |s| _ = T::list(s).step(id, step));
}

/// Moves record `id` to place `to`.
pub(super) fn move_to<T: EditedList>(id: T::Id, to: usize, cx: &mut App) {
    SettingsStore::update(cx, |s| T::list(s).move_to(id, to));
}

/// Removes record `id` (what was typed into it is kept first), offered for "Undo".
pub(super) fn remove<T: EditedList>(d: &mut SettingsDialog, id: T::Id, cx: &mut App) {
    d.flush_typed(cx);
    let mut taken = None;
    SettingsStore::update(cx, |s| taken = T::list(s).take(id));
    if let Some(taken) = taken {
        T::editor_mut(d.parts_mut()).removed_one(taken);
    }
}

/// "Removed …  Undo" for the record removed last; `undo` is the link's element id.
pub(super) fn undo_line<T: EditedList>(
    d: &SettingsDialog,
    r: &mut Rows,
    undo: &'static str,
    cx: &mut Context<SettingsDialog>,
) {
    let Some(removed) = T::editor(d.parts()).removed() else { return };
    let p = r.p();
    let text = tf!("prefs.removed", removed.record().name());
    let link = link(undo, t("common.undo"), p).on_click(cx.listener(|this, _, _, cx| {
        if let Some(taken) = T::editor_mut(this.parts_mut()).take_removed() {
            SettingsStore::update(cx, |s| T::list(s).put_back(taken));
        }
        cx.notify();
    }));
    r.add(div().flex().items_center().gap(px(m::SETTINGS_SPACE_M)).child(help_text(text, p)).child(link));
}

/// A text field of a program in a list: its name, the program, its arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProgramField {
    Name,
    Program,
    Arguments,
}

/// The fields of a program record, in the order shown.
const PROGRAM_FIELDS: &[ProgramField] = &[ProgramField::Name, ProgramField::Program, ProgramField::Arguments];

impl EditedList for CustomShell {
    fn list(s: &mut Settings) -> &mut Vec<CustomShell> {
        &mut s.terminal.custom_shells
    }

    fn editor(parts: &Parts) -> &ListEditor<CustomShell> {
        &parts.custom_shells
    }

    fn editor_mut(parts: &mut Parts) -> &mut ListEditor<CustomShell> {
        &mut parts.custom_shells
    }

    fn name(&self) -> &str {
        &self.name
    }
}

impl EditedRecord for CustomShell {
    type Field = ProgramField;

    const FIELDS: &'static [ProgramField] = PROGRAM_FIELDS;

    fn placeholder(field: ProgramField) -> &'static str {
        match field {
            ProgramField::Name => t("common.name"),
            ProgramField::Program => t("prefs.program"),
            ProgramField::Arguments => t("prefs.arguments"),
        }
    }

    fn text(&self, field: ProgramField) -> Cow<'_, str> {
        program_text(&self.name, &self.call, field)
    }

    fn set_text(&mut self, field: ProgramField, text: String) {
        set_program_text(&mut self.name, &mut self.call, field, text);
    }
}

impl EditedList for FolderApp {
    fn list(s: &mut Settings) -> &mut Vec<FolderApp> {
        &mut s.tools.folder_apps
    }

    fn editor(parts: &Parts) -> &ListEditor<FolderApp> {
        parts.folder_apps.editor()
    }

    fn editor_mut(parts: &mut Parts) -> &mut ListEditor<FolderApp> {
        parts.folder_apps.editor_mut()
    }

    fn name(&self) -> &str {
        &self.name
    }
}

impl EditedRecord for FolderApp {
    type Field = ProgramField;

    const FIELDS: &'static [ProgramField] = PROGRAM_FIELDS;

    fn placeholder(field: ProgramField) -> &'static str {
        match field {
            ProgramField::Name => t("common.name"),
            ProgramField::Program => t("prefs.program"),
            ProgramField::Arguments => Placeholder::Path.token(),
        }
    }

    fn text(&self, field: ProgramField) -> Cow<'_, str> {
        program_text(&self.name, &self.call, field)
    }

    fn set_text(&mut self, field: ProgramField, text: String) {
        set_program_text(&mut self.name, &mut self.call, field, text);
    }
}

/// A text field of a program list's record.
fn program_text<'a>(name: &'a str, call: &ProgramCall, field: ProgramField) -> Cow<'a, str> {
    match field {
        ProgramField::Name => Cow::Borrowed(name),
        ProgramField::Program => Cow::Owned(call.program.as_ref().map(Program::to_string).unwrap_or_default()),
        ProgramField::Arguments => Cow::Owned(call.args.to_string()),
    }
}

/// Reads what was typed into a program list's record.
fn set_program_text(name: &mut String, call: &mut ProgramCall, field: ProgramField, text: String) {
    match field {
        ProgramField::Name => *name = text,
        ProgramField::Program => call.program = Program::new(&text),
        ProgramField::Arguments => call.args = ArgTemplate::parse(&text, PathStyle::native()),
    }
}

/// The rows of a program list: name (`side` wide), program, arguments (`side` wide) and Remove per record, then
/// "Removed …  Undo". `id` names the list in element ids.
pub(super) fn program_rows<T: EditedRecord<Field = ProgramField>>(
    d: &mut SettingsDialog,
    r: &mut Rows,
    records: &[T],
    id: &'static str,
    side: f32,
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    let p = r.p();
    for (i, record) in records.iter().enumerate() {
        let inputs = fields(d, record, window, cx);
        let key = record.id();
        let remove = small_button((id, i), t("prefs.remove"), true, p)
            .on_click(cx.listener(move |this, _, _, cx| remove::<T>(this, key, cx)));
        let mut row = div().flex().items_center().gap(px(m::SETTINGS_SPACE_M));
        for (&field, input) in T::FIELDS.iter().zip(&inputs) {
            let cell = match field {
                ProgramField::Program => div().flex_1().min_w_0(),
                ProgramField::Name | ProgramField::Arguments => div().w(px(side)),
            };
            row = row.child(cell.child(text_field(input, p, window, cx)));
        }
        r.add(row.child(remove));
    }
    undo_line::<T>(d, r, id, cx);
}
