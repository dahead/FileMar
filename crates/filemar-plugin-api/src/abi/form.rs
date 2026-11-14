//! Dialogs and settings (API 0.9): one dialog ([`FmForm`]) drawn by filemar from its description – a title, a
//! text, buttons and any number of controls –, and one description of a control ([`FmControl`]) that dialogs and
//! the plugin's settings page share.
//!
//! A message is a form without controls, a question one with several buttons, an input one with a text control,
//! a choice one with a drop-down. The answer comes as [`super::EVENT_DIALOG`] ([`super::FmDialogEvent`]): the
//! button and the values of the controls.
//!
//! Checks: filemar refuses the default button while a required control is empty or a number is not a number in
//! its range, saying why next to the buttons and below the control. A plugin checks more itself: the changes of
//! its [`CONTROL_LIVE`] controls come as [`super::EVENT_DIALOG_CHANGED`], and `dialog_field_error` shows its
//! verdict below the control (an empty text clears it); the default button stays off while a control has an error.
//!
//! Settings ([`super::FmHostApi::define_setting`]): a control on the plugin's settings page (Settings → Plugins →
//! the plugin → Settings). filemar stores the values; the plugin reads them with `get_setting` and hears about
//! changes through [`super::EVENT_SETTING`].
//!
//! Stored secrets (`secret_set`, `secret_get`, `secret_delete`): a plugin keeps passwords in the user's credential
//! store – the Windows Credential Manager, the Secret Service on Linux (GNOME Keyring, KWallet, KeePassXC) –, never
//! in its storage folder. Its entries are named "filemar plugin <plugin id>: <key>" and belong to it alone.
//!
//! A plugin built for API 0.8 shows its dialogs with [`super::FmDialog`] and registers its settings with
//! [`super::FmSetting`].

use super::{FmStr, FmStrList};
use std::ffi::c_void;

/// [`FmForm::flags`]: the dialog stays open after a button other than the cancel button. filemar answers as always
/// and shows the dialog busy (its controls and buttons off, Cancel on) until the plugin calls `dialog_state`:
/// [`DIALOG_BUSY`] with a text ("Connecting …"), [`DIALOG_ERROR`] with the reason (the input is kept and can be
/// changed and sent again) or [`DIALOG_CLOSE`]. Cancel, Esc and the close button close it as always.
pub const FORM_KEEP_OPEN: u32 = 1 << 0;
/// All form flags this API version knows.
pub const FORM_ALL: u32 = FORM_KEEP_OPEN;

/// `dialog_state`: the dialog is busy; `text` says with what.
pub const DIALOG_BUSY: u32 = 1;
/// The dialog's last answer failed; `text` says why. It can be changed and sent again.
pub const DIALOG_ERROR: u32 = 2;
/// The plugin is done: the dialog closes (no further event).
pub const DIALOG_CLOSE: u32 = 3;

/// The longest value `secret_set` stores, in bytes (the Windows Credential Manager takes 2560).
pub const SECRET_MAX_BYTES: usize = 2048;

/// A modal dialog in the window the user works in ([`super::FmHostApi::show_form`]). Esc, the close button and the
/// cancel button cancel it: [`super::EVENT_DIALOG`] with the button -1 and no values.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmForm {
    pub size: usize,
    pub title: FmStr,
    /// The message, the question or what stands above the controls; may be empty.
    pub text: FmStr,
    /// `LOG_ERROR` / `LOG_WARN` show the text as an error / a warning; anything else as information.
    pub level: u32,
    /// Button texts: the first is the default, the last of several the cancel button. Empty: filemar's – OK, and
    /// Cancel when the dialog has controls.
    pub buttons: FmStrList,
    /// Its controls, `control_count` elements walked by their `size`; none: a message or a question.
    pub controls: *const FmControl,
    pub control_count: usize,
    /// `FORM_*` flags.
    pub flags: u32,
}

/// [`FmControl::kind`]: a one-line text field.
pub const CONTROL_TEXT: u32 = 1;
/// A password: shown masked, with a button that shows and hides it. filemar never logs it and never keeps it after
/// the answer.
pub const CONTROL_PASSWORD: u32 = 2;
/// A text of several lines (Enter starts a new line).
pub const CONTROL_MULTILINE: u32 = 3;
/// A number; the value is the number as text. [`FmControl::details`]: an [`FmControlRange`], or null for any
/// number.
pub const CONTROL_NUMBER: u32 = 4;
/// A check box with the label next to it; the value is `"true"` or `"false"`.
pub const CONTROL_CHECK: u32 = 5;
/// A drop-down; the value is one of its values. [`FmControl::details`]: an [`FmControlChoices`].
pub const CONTROL_CHOICE: u32 = 6;
/// A path of a file: a text field with a Browse button.
pub const CONTROL_FILE: u32 = 7;
/// A path of a folder: a text field with a Browse button.
pub const CONTROL_FOLDER: u32 = 8;
/// A text between the controls (the label); no value.
pub const CONTROL_NOTE: u32 = 9;
/// A heading (the label) above the controls that follow; no value.
pub const CONTROL_HEADING: u32 = 10;
/// An expander titled with the label (empty: "Advanced"): every control after it belongs to it and shows only
/// while it is open. filemar remembers whether it is open, per plugin and dialog title. No value; at most one per
/// dialog.
pub const CONTROL_ADVANCED: u32 = 11;
/// A text editor in a monospace font that takes the height the surface leaves (an SQL query, a script); the
/// value is its text. Only in a widget surface ([`super::FmWidgetContent`]).
pub const CONTROL_EDITOR: u32 = 12;
/// A button titled with the label: pressing it sends [`super::EVENT_SURFACE_BUTTON`] with the values of every
/// control; off while a control is wrong. No value. Only in a widget surface ([`super::FmWidgetContent`]).
pub const CONTROL_BUTTON: u32 = 13;

/// [`FmControl::flags`]: the control must not be empty (filemar checks it).
pub const CONTROL_REQUIRED: u32 = 1 << 0;
/// The control is shown but cannot be changed (its value is still answered).
pub const CONTROL_DISABLED: u32 = 1 << 1;
/// The plugin checks the control while the user edits it: its changes come as `EVENT_DIALOG_CHANGED` (a pause in
/// typing apart), and the plugin answers with `dialog_field_error`.
pub const CONTROL_LIVE: u32 = 1 << 2;
/// All control flags this API version knows.
pub const CONTROL_ALL: u32 = CONTROL_REQUIRED | CONTROL_DISABLED | CONTROL_LIVE;

/// One control: a control of a dialog ([`FmForm::controls`]) or a setting of the plugin
/// ([`super::FmHostApi::define_setting`]). What only one kind has is in that kind's `details`. An array element:
/// walked by its `size`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmControl {
    pub size: usize,
    /// Unique in the dialog (among the plugin's contributions for a setting; the id rules of contributions); the
    /// answer names the control's value with it. May be empty for a kind without a value.
    pub id: FmStr,
    /// `CONTROL_TEXT` … `CONTROL_ADVANCED`; in a surface also `CONTROL_EDITOR` and `CONTROL_BUTTON`.
    pub kind: u32,
    /// `CONTROL_*` flags.
    pub flags: u32,
    /// Shown above the control (next to a check box; the text of a note or heading); a setting's title.
    pub label: FmStr,
    /// The value to start with; a setting's value until the user changes it.
    pub value: FmStr,
    /// A light example of a valid input in an empty control (e.g. `"sftp.example.com"`), never the label.
    pub placeholder: FmStr,
    /// A short help text below the control; may be empty.
    pub hint: FmStr,
    /// What the control's kind needs besides ([`FmControlRange`], [`FmControlChoices`]); null for every other
    /// kind.
    pub details: *const c_void,
}

/// [`FmControl::details`] of a [`CONTROL_NUMBER`]: the numbers it takes.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmControlRange {
    pub size: usize,
    /// The smallest and the largest number, both included.
    pub min: f64,
    pub max: f64,
}

/// [`FmControl::details`] of a [`CONTROL_CHOICE`]: what the drop-down offers.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmControlChoices {
    pub size: usize,
    /// The values; at least one.
    pub values: FmStrList,
    /// What the user sees for each value; empty: the values, else as many as `values`.
    pub labels: FmStrList,
}
