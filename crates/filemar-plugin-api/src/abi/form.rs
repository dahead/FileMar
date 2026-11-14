//! Forms (API 0.9): a dialog with any number of fields ([`DIALOG_FORM`]), drawn by filemar from their description.
//! The values come back with the dialog's answer (`EVENT_DIALOG`: [`super::FmEvent::fields`] and
//! [`super::FmEvent::values`]).
//!
//! Checks: filemar refuses the default button while a required field is empty or a number is not a number in its
//! range, saying why next to the buttons and below the field. A plugin checks more itself: the changes of its
//! [`FIELD_LIVE`] fields come as `EVENT_DIALOG_CHANGED`, and `dialog_field_error` shows its verdict below the field
//! (an empty text clears it); the default button stays off while a field has an error.
//!
//! Stored secrets (`secret_set`, `secret_get`, `secret_delete`): a plugin keeps passwords in the user's credential
//! store – the Windows Credential Manager, the Secret Service on Linux (GNOME Keyring, KWallet, KeePassXC) –, never
//! in its storage folder. Its entries are named "filemar plugin <plugin id>: <key>" and belong to it alone.

use super::{FmStr, FmStrList};

/// [`super::FmDialog::kind`] (API 0.9): a form with the fields of [`super::FmDialog::fields`], `text` above them and
/// `buttons` below (the first the default, the last of several the cancel button; empty: OK and Cancel).
pub const DIALOG_FORM: u32 = 5;

/// [`super::FmDialog::flags`] of a form (API 0.9): the form stays open after a button other than the cancel button.
/// filemar answers as always and shows the form busy (its fields and buttons off, Cancel on) until the plugin calls
/// `dialog_state`: [`DIALOG_BUSY`] with a text ("Connecting …"), [`DIALOG_ERROR`] with the reason (the input is kept
/// and can be changed and sent again) or [`DIALOG_CLOSE`]. Cancel, Esc and the close button close it as always.
pub const DIALOG_KEEP_OPEN: u32 = 1 << 0;

/// `dialog_state`: the form is busy; `text` says with what.
pub const DIALOG_BUSY: u32 = 1;
/// The form's last answer failed; `text` says why. The form can be changed and sent again.
pub const DIALOG_ERROR: u32 = 2;
/// The plugin is done: the form closes (no further event).
pub const DIALOG_CLOSE: u32 = 3;

/// The longest value `secret_set` stores, in bytes (the Windows Credential Manager takes 2560).
pub const SECRET_MAX_BYTES: usize = 2048;

/// [`FmFormField::kind`]: a one-line text field.
pub const FIELD_TEXT: u32 = 1;
/// A password: shown masked, with a button that shows and hides it. filemar never logs it and never keeps it after
/// the answer.
pub const FIELD_PASSWORD: u32 = 2;
/// A text of several lines (Enter starts a new line).
pub const FIELD_MULTILINE: u32 = 3;
/// A number from `min` to `max` (both 0: any number); the value is the number as text.
pub const FIELD_NUMBER: u32 = 4;
/// A check box with `label` next to it; the value is `"true"` or `"false"`.
pub const FIELD_CHECK: u32 = 5;
/// A drop-down of `choices` (the values) shown as `choice_labels`; the value is one of `choices`.
pub const FIELD_CHOICE: u32 = 6;
/// A path of a file: a text field with a Browse button.
pub const FIELD_FILE: u32 = 7;
/// A path of a folder: a text field with a Browse button.
pub const FIELD_FOLDER: u32 = 8;
/// A text between the fields (`label`); no value.
pub const FIELD_NOTE: u32 = 9;
/// A heading (`label`) above the fields that follow; no value.
pub const FIELD_HEADING: u32 = 10;
/// An expander titled `label` (empty: "Advanced"): every field after it belongs to it and shows only while it is
/// open. filemar remembers whether it is open, per plugin and dialog title. No value; at most one per form.
pub const FIELD_ADVANCED: u32 = 11;

/// [`FmFormField::flags`]: the field must not be empty (filemar checks it).
pub const FIELD_REQUIRED: u32 = 1 << 0;
/// The field is shown but cannot be changed (its value is still answered).
pub const FIELD_DISABLED: u32 = 1 << 1;
/// The plugin checks the field while the user edits it: its changes come as `EVENT_DIALOG_CHANGED` (a pause in
/// typing apart), and the plugin answers with `dialog_field_error`.
pub const FIELD_LIVE: u32 = 1 << 2;

/// A field of a form. An array element: walked by its `size`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmFormField {
    pub size: usize,
    /// Unique in the form (the id rules of contributions); may be empty for notes, headings and the expander.
    pub id: FmStr,
    /// `FIELD_*`.
    pub kind: u32,
    /// `FIELD_REQUIRED` | `FIELD_DISABLED`.
    pub flags: u32,
    /// Shown above the field (next to a check box; the text of a note or heading).
    pub label: FmStr,
    /// The value to start with.
    pub value: FmStr,
    /// A light example of a valid input in an empty field (e.g. `"sftp.example.com"`), never the label.
    pub placeholder: FmStr,
    /// A short help text below the field; may be empty.
    pub hint: FmStr,
    /// [`FIELD_CHOICE`]: the values.
    pub choices: FmStrList,
    /// [`FIELD_CHOICE`]: what the user sees for each value; empty: the values.
    pub choice_labels: FmStrList,
    /// [`FIELD_NUMBER`]: the range (both 0: any number).
    pub min: f64,
    pub max: f64,
}
