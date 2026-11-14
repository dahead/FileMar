//! A plugin's form (API 0.9), part of [`PluginDialog`]: the fields it describes – text, password (masked, "Show"
//! reveals it), several lines, number, check box, drop-down, file or folder path with Browse, notes, headings and
//! an "Advanced" expander that remembers whether it is open. Drawn by [`super::plugin_form_view`].
//!
//! Checks: filemar's own ([`super::plugin_form_check`]) and the plugin's errors for its live fields; the default
//! button is refused while a field is wrong. A field shows its error once it was edited or left, or after the
//! default button was tried. A live field's changes go to the plugin after a pause in typing
//! ([`m::PLUGIN_FORM_LIVE_PAUSE_MS`]), a check box's or drop-down's at once.

use super::plugin_dialog::PluginDialog;
use super::plugin_form_check::{field_error, reason};
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::dropdown::DropdownSlot;
use crate::widgets::text_area::{AreaEvent, TextArea};
use crate::widgets::{InputEvent, TextInput};
use filemar_core::secret::Secret;
use filemar_plugin_api::abi::{
    CONTROL_ADVANCED, CONTROL_CHECK, CONTROL_CHOICE, CONTROL_HEADING, CONTROL_MULTILINE, CONTROL_NOTE, CONTROL_PASSWORD,
};
use filemar_plugin_host::client::FormField;
use gpui::{
    App, AppContext as _, BorrowAppContext as _, Context, Entity, FocusHandle, Focusable as _, PathPromptOptions,
    ScrollHandle, Window,
};
use std::time::Duration;

/// What the user edits a field with.
pub(super) enum Control {
    Line(Entity<TextInput>),
    Area(Entity<TextArea>),
    Check(bool),
    /// The index of the chosen entry.
    Choice(usize),
    /// Notes, headings and the expander.
    Label,
}

pub(super) struct Field {
    pub def: FormField,
    pub control: Control,
    /// A password shown in clear text ("Show").
    pub revealed: bool,
    /// Edited or left: its error shows.
    touched: bool,
    /// The plugin's error for it (empty: none).
    plugin_error: String,
    /// Counts its changes; a live change goes out when no newer one came during the pause.
    edits: u64,
}

pub struct Form {
    pub(super) fields: Vec<Field>,
    /// Whether the expander is open, and the key it is remembered under.
    pub(super) advanced_open: bool,
    advanced_key: String,
    /// The default button was tried: every error shows.
    tried: bool,
    pub(super) menus: DropdownSlot,
    /// The fields scroll when the form is taller than [`m::PLUGIN_FORM_MAX_HEIGHT`].
    pub(super) scroll: ScrollHandle,
}

impl Form {
    /// The fields of a form shown by `plugin` under `title`.
    pub fn new(
        fields: Vec<FormField>,
        plugin: &str,
        title: &str,
        window: &mut Window,
        cx: &mut Context<PluginDialog>,
    ) -> Form {
        let advanced_key = format!("{plugin}/{title}");
        let advanced_open = Shared::get(cx).settings.plugin_forms_advanced.contains(&advanced_key);
        let fields = fields
            .into_iter()
            .enumerate()
            .map(|(i, def)| {
                let control = match def.kind {
                    CONTROL_NOTE | CONTROL_HEADING | CONTROL_ADVANCED => Control::Label,
                    CONTROL_CHECK => Control::Check(&*def.value == "true"),
                    CONTROL_CHOICE => {
                        Control::Choice(def.choices.iter().position(|(v, _)| *v == *def.value).unwrap_or(0))
                    }
                    CONTROL_MULTILINE => Control::Area(area(i, &def, cx)),
                    _ => Control::Line(line(i, &def, window, cx)),
                };
                // The value lives in the control from now on; the copy here is overwritten (it may be a password).
                let def = FormField { value: Secret::default(), ..def };
                Field { def, control, revealed: false, touched: false, plugin_error: String::new(), edits: 0 }
            })
            .collect();
        Form {
            fields,
            advanced_open,
            advanced_key,
            tried: false,
            menus: DropdownSlot::default(),
            scroll: ScrollHandle::new(),
        }
    }

    /// The number of fields.
    pub fn len(&self) -> usize {
        self.fields.len()
    }

    /// The focus a form starts with: its first field that takes text.
    pub fn first_focus(&self, cx: &App) -> Option<FocusHandle> {
        self.visible().map(|i| &self.fields[i]).find_map(|f| match &f.control {
            Control::Line(input) if f.def.enabled => Some(input.read(cx).focus_handle(cx)),
            Control::Area(area) if f.def.enabled => Some(area.read(cx).focus_handle(cx)),
            _ => None,
        })
    }

    /// The indices of the fields shown now: those after the expander only while it is open.
    pub(super) fn visible(&self) -> impl Iterator<Item = usize> + '_ {
        let open = self.advanced_open;
        let mut past = false;
        self.fields.iter().enumerate().filter_map(move |(i, f)| {
            let shown = !past || open;
            past |= f.def.kind == CONTROL_ADVANCED;
            shown.then_some(i)
        })
    }

    /// The value of field `i` (overwritten when dropped: it may be a password); `None` for notes, headings and the
    /// expander.
    fn value(&self, i: usize, cx: &App) -> Option<Secret> {
        let f = &self.fields[i];
        Some(match &f.control {
            Control::Line(input) => input.read(cx).text().into(),
            Control::Area(area) => area.read(cx).text().into(),
            Control::Check(on) => if *on { "true" } else { "false" }.into(),
            Control::Choice(c) => f.def.choices.get(*c).map(|(v, _)| v.as_str()).unwrap_or_default().into(),
            Control::Label => return None,
        })
    }

    /// Every field's id and value (also the hidden and the disabled ones).
    pub fn values(&self, cx: &App) -> Vec<(String, Secret)> {
        (0..self.fields.len()).filter_map(|i| Some((self.fields[i].def.id.clone(), self.value(i, cx)?))).collect()
    }

    /// What is wrong with field `i`: filemar's check first, then the plugin's error.
    fn error(&self, i: usize, cx: &App) -> Option<String> {
        let f = &self.fields[i];
        let value = self.value(i, cx)?;
        let plugin = || (f.def.enabled && !f.plugin_error.is_empty()).then(|| f.plugin_error.clone());
        field_error(&f.def, &value).or_else(plugin)
    }

    /// The error shown below field `i` (once it was edited or left, or the default button was tried).
    pub(super) fn shown_error(&self, i: usize, cx: &App) -> Option<String> {
        if self.fields[i].touched || self.tried { self.error(i, cx) } else { None }
    }

    /// Why the default button is off: the first wrong field and its error; `None`: the form can be answered.
    pub fn problem(&self, cx: &App) -> Option<String> {
        (0..self.fields.len()).find_map(|i| self.error(i, cx).map(|e| reason(&self.fields[i].def.label, &e)))
    }

    /// The default button was tried while the form is wrong: every error shows.
    pub fn tried(&mut self) {
        self.tried = true;
    }

    /// The plugin's error for the field `id` (empty: none); false when the form has no such field.
    pub fn set_plugin_error(&mut self, id: &str, text: &str) -> bool {
        let Some(f) = self.fields.iter_mut().find(|f| !f.def.id.is_empty() && f.def.id == id) else { return false };
        text.clone_into(&mut f.plugin_error);
        f.touched = true;
        true
    }

    pub(super) fn toggle_advanced(&mut self, cx: &mut App) {
        self.advanced_open = !self.advanced_open;
        let (key, open) = (self.advanced_key.clone(), self.advanced_open);
        cx.update_global::<Shared, _>(|s, _| {
            let changed = if open {
                s.settings.plugin_forms_advanced.insert(key)
            } else {
                s.settings.plugin_forms_advanced.remove(&key)
            };
            if changed {
                s.save_settings();
            }
        });
    }
}

impl PluginDialog {
    /// Field `i` changed: its error shows from now on, and a live field's value goes to the plugin – a check box or
    /// drop-down at once, typing after a pause.
    pub(super) fn field_changed(&mut self, i: usize, cx: &mut Context<Self>) {
        self.clear_failure();
        let f = &mut form(self).fields[i];
        f.touched = true;
        f.edits += 1;
        let (live, edits, typed) = (f.def.live, f.edits, matches!(f.control, Control::Line(_) | Control::Area(_)));
        if live && typed {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(m::PLUGIN_FORM_LIVE_PAUSE_MS)).await;
                let _ = this.update(cx, |this, cx| {
                    if form(this).fields.get(i).is_some_and(|f| f.edits == edits) {
                        this.send_change(i, cx);
                    }
                });
            })
            .detach();
        } else if live {
            self.send_change(i, cx);
        }
        cx.notify();
    }

    fn send_change(&mut self, i: usize, cx: &mut Context<Self>) {
        let f = form(self);
        let (Some(value), id) = (f.value(i, cx), f.fields[i].def.id.clone()) else { return };
        if let Some(on_change) = &self.on_change {
            on_change(&id, &value, cx);
        }
    }

    /// Field `i` lost the focus: its error shows from now on.
    fn field_left(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(f) = form(self).fields.get_mut(i)
            && !f.touched
        {
            f.touched = true;
            cx.notify();
        }
    }
}

/// A one-line field (field `i`); Enter answers with the default button, Esc cancels.
fn line(i: usize, def: &FormField, window: &mut Window, cx: &mut Context<PluginDialog>) -> Entity<TextInput> {
    let input = cx.new(|cx| {
        let mut input = TextInput::new(window, cx).with_placeholder(def.placeholder.clone());
        if def.kind == CONTROL_PASSWORD {
            input.make_secret();
        }
        input.set_text(def.value.to_string(), cx);
        input
    });
    cx.subscribe(&input, move |this, _, e: &InputEvent, cx| match e {
        InputEvent::Submit => this.answer(Some(0), cx),
        InputEvent::Cancel => this.answer(None, cx),
        InputEvent::Changed => this.field_changed(i, cx),
        InputEvent::Blur => this.field_left(i, cx),
        InputEvent::Key(_) => {}
    })
    .detach();
    input
}

/// A field of several lines (field `i`); Tab moves on instead of typing a tab.
fn area(i: usize, def: &FormField, cx: &mut Context<PluginDialog>) -> Entity<TextArea> {
    let area = cx.new(|cx| {
        let mut area = TextArea::new(def.value.to_string(), cx);
        area.set_read_only(!def.enabled, cx);
        area.tab_moves_focus = true;
        area
    });
    cx.subscribe(&area, move |this, _, _: &AreaEvent, cx| this.field_changed(i, cx)).detach();
    area
}

/// The form of `this` (only called for dialogs that have one).
pub(super) fn form(this: &mut PluginDialog) -> &mut Form {
    this.form.as_mut().expect("a form dialog has a form")
}

/// Asks for a file or folder and puts the chosen path into field `i`.
pub(super) fn browse(i: usize, folder: bool, cx: &mut Context<PluginDialog>) {
    let options = PathPromptOptions { files: !folder, directories: folder, multiple: false, prompt: None };
    let chosen = cx.prompt_for_paths(options);
    cx.spawn(async move |this, cx| {
        let Ok(Ok(Some(paths))) = chosen.await else { return };
        let Some(path) = paths.into_iter().next() else { return };
        let _ = this.update(cx, |this, cx| {
            if let Some(Control::Line(input)) = form(this).fields.get(i).map(|f| &f.control) {
                input.update(cx, |input, cx| input.set_text(path.to_string_lossy(), cx));
            }
            this.field_changed(i, cx);
        });
    })
    .detach();
}
