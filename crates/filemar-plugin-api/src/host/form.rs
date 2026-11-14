//! Forms (API 0.9): the fields of [`crate::Dialog::Form`] and their raw form for [`crate::Host::show_dialog`], and
//! the plugin's own checks of them.

use super::{Error, Host, check};
use crate::DialogId;
use crate::abi::{self, FmFormField, FmStr, FmStrList};

/// What a form shown with `keep_open` does now ([`crate::Host::dialog_state`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogState<'a> {
    /// Busy with the answer ("Connecting …"): fields and buttons are off, Cancel stays on.
    Busy(&'a str),
    /// The answer failed: the reason shows, the input is kept and can be sent again.
    Error(&'a str),
    /// Done: the form closes.
    Close,
}

impl Host {
    /// Tells a form shown with `keep_open` what happens with its answer; nothing happens once it is closed.
    pub fn dialog_state(&self, dialog: DialogId, state: DialogState<'_>) -> Result<(), Error> {
        let (state, text) = match state {
            DialogState::Busy(text) => (abi::DIALOG_BUSY, text),
            DialogState::Error(text) => (abi::DIALOG_ERROR, text),
            DialogState::Close => (abi::DIALOG_CLOSE, ""),
        };
        // SAFETY: valid table; the string is borrowed for the call.
        check(unsafe { (self.api.dialog_state)(self.api.host, dialog.0, state, FmStr::new(text)) })
    }

    /// Shows `text` below field `field` of the open form `dialog` as its error (empty: clears it); filemar keeps the
    /// default button off while a field has an error. Usually the answer to [`crate::Event::DialogChanged`].
    pub fn dialog_field_error(&self, dialog: DialogId, field: &str, text: &str) -> Result<(), Error> {
        // SAFETY: valid table; the strings are borrowed for the call.
        check(unsafe { (self.api.dialog_field_error)(self.api.host, dialog.0, FmStr::new(field), FmStr::new(text)) })
    }
}

/// What a [`FormField`] is.
#[derive(Clone, Copy, Debug, Default)]
pub enum FormFieldKind<'a> {
    /// A one-line text field.
    #[default]
    Text,
    /// A password: masked, with a button that shows it; filemar never logs it and never keeps it.
    Password,
    /// A text of several lines.
    Multiline,
    /// A number from `min` to `max` (both 0: any number); the value is the number as text.
    Number { min: f64, max: f64 },
    /// A check box with the label next to it; the value is `"true"` or `"false"`.
    Check,
    /// A drop-down of `(value, label)` pairs; the value is one of the values.
    Choice(&'a [(&'a str, &'a str)]),
    /// A path of a file, with a Browse button.
    File,
    /// A path of a folder, with a Browse button.
    Folder,
    /// A text between the fields (the label); no value.
    Note,
    /// A heading (the label) above the fields that follow; no value.
    Heading,
    /// An expander titled with the label (empty: "Advanced"): every field after it shows only while it is open,
    /// and filemar remembers whether it is open. No value; at most one per form.
    Advanced,
}

/// A field of a form; see [`crate::abi::FmFormField`].
#[derive(Clone, Copy, Debug)]
pub struct FormField<'a> {
    /// Unique in the form; the answer names the field's value with it. May be empty for notes, headings and the
    /// expander.
    pub id: &'a str,
    pub kind: FormFieldKind<'a>,
    /// Above the field (next to a check box; the text of a note or heading).
    pub label: &'a str,
    /// The value to start with.
    pub value: &'a str,
    /// A light example of a valid input in an empty field, never the label.
    pub placeholder: &'a str,
    /// Short help below the field.
    pub hint: &'a str,
    /// filemar refuses the form while the field is empty.
    pub required: bool,
    /// `false`: shown but not changeable.
    pub enabled: bool,
    /// The plugin checks the field while the user edits it: [`crate::Event::DialogChanged`] brings its changes,
    /// [`crate::Host::dialog_field_error`] shows the verdict.
    pub live: bool,
}

impl Default for FormField<'_> {
    fn default() -> Self {
        FormField {
            id: "",
            kind: FormFieldKind::Text,
            label: "",
            value: "",
            placeholder: "",
            hint: "",
            required: false,
            enabled: true,
            live: false,
        }
    }
}

/// The raw fields of a form and the string lists they point into; keep it alive while the raw fields are used.
pub(super) struct RawFields {
    /// Per field: the values and the labels of its choices.
    _lists: Vec<(Vec<FmStr>, Vec<FmStr>)>,
    pub fields: Vec<FmFormField>,
}

impl RawFields {
    pub fn new(fields: &[FormField<'_>]) -> RawFields {
        let lists: Vec<(Vec<FmStr>, Vec<FmStr>)> = fields
            .iter()
            .map(|f| match f.kind {
                FormFieldKind::Choice(choices) => (
                    choices.iter().map(|(v, _)| FmStr::new(v)).collect(),
                    choices.iter().map(|(_, l)| FmStr::new(l)).collect(),
                ),
                _ => (Vec::new(), Vec::new()),
            })
            .collect();
        let raw = fields
            .iter()
            .zip(&lists)
            .map(|(f, (values, labels))| {
                let (kind, min, max) = match f.kind {
                    FormFieldKind::Text => (abi::FORM_TEXT, 0.0, 0.0),
                    FormFieldKind::Password => (abi::FORM_PASSWORD, 0.0, 0.0),
                    FormFieldKind::Multiline => (abi::FORM_MULTILINE, 0.0, 0.0),
                    FormFieldKind::Number { min, max } => (abi::FORM_NUMBER, min, max),
                    FormFieldKind::Check => (abi::FORM_CHECK, 0.0, 0.0),
                    FormFieldKind::Choice(_) => (abi::FORM_CHOICE, 0.0, 0.0),
                    FormFieldKind::File => (abi::FORM_FILE, 0.0, 0.0),
                    FormFieldKind::Folder => (abi::FORM_FOLDER, 0.0, 0.0),
                    FormFieldKind::Note => (abi::FORM_NOTE, 0.0, 0.0),
                    FormFieldKind::Heading => (abi::FORM_HEADING, 0.0, 0.0),
                    FormFieldKind::Advanced => (abi::FORM_ADVANCED, 0.0, 0.0),
                };
                let flags = if f.required { abi::FORM_REQUIRED } else { 0 }
                    | if f.enabled { 0 } else { abi::FORM_DISABLED }
                    | if f.live { abi::FORM_LIVE } else { 0 };
                // The lists' heap buffers do not move when `lists` is moved into the result.
                FmFormField {
                    size: size_of::<FmFormField>(),
                    id: FmStr::new(f.id),
                    kind,
                    flags,
                    label: FmStr::new(f.label),
                    value: FmStr::new(f.value),
                    placeholder: FmStr::new(f.placeholder),
                    hint: FmStr::new(f.hint),
                    choices: FmStrList::new(values),
                    choice_labels: FmStrList::new(labels),
                    min,
                    max,
                }
            })
            .collect();
        RawFields { _lists: lists, fields: raw }
    }
}
