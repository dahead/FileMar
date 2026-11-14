//! Dialogs and settings of API 0.9: one dialog ([`Form`]) with any number of controls ([`Control`]), the plugin's
//! own checks of them, and settings described as controls.

use super::{Error, Host, Level, check, strs};
use crate::DialogId;
use crate::abi::{self, FmControl, FmControlChoices, FmControlRange, FmForm, FmStr, FmStrList};

/// What a dialog shown with `keep_open` does now ([`crate::Host::dialog_state`]).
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
    /// Shows a dialog in the window the user works in; the answer comes as [`crate::Event::Dialog`] with the
    /// returned id: the button and the values of the controls.
    pub fn show_form(&self, form: &Form<'_>) -> Result<DialogId, Error> {
        let (buttons, controls) = (strs(form.buttons), RawControls::new(form.controls));
        let raw = FmForm {
            size: size_of::<FmForm>(),
            title: FmStr::new(form.title),
            text: FmStr::new(form.text),
            level: form.level.raw(),
            buttons: FmStrList::new(&buttons),
            controls: controls.controls.as_ptr(),
            control_count: controls.controls.len(),
            flags: if form.keep_open { abi::FORM_KEEP_OPEN } else { 0 },
        };
        let mut dialog = 0;
        // SAFETY: valid table; `raw`, the lists, the controls with their details and `dialog` live for the call.
        check(unsafe { (self.api.show_form)(self.api.host, &raw, &mut dialog) })?;
        Ok(DialogId(dialog))
    }

    /// A setting on the plugin's settings page, described as a control: a text, a number, a check box or a
    /// drop-down. Its label is the setting's title, its hint the help below it, its value the default.
    pub fn define_setting(&self, setting: &Control<'_>) -> Result<(), Error> {
        let controls = RawControls::new(std::slice::from_ref(setting));
        // SAFETY: valid table; the control and its details live for the call.
        check(unsafe { (self.api.define_setting)(self.api.host, controls.controls.as_ptr()) })
    }

    /// Tells a dialog shown with `keep_open` what happens with its answer; nothing happens once it is closed.
    pub fn dialog_state(&self, dialog: DialogId, state: DialogState<'_>) -> Result<(), Error> {
        let (state, text) = match state {
            DialogState::Busy(text) => (abi::DIALOG_BUSY, text),
            DialogState::Error(text) => (abi::DIALOG_ERROR, text),
            DialogState::Close => (abi::DIALOG_CLOSE, ""),
        };
        // SAFETY: valid table; the string is borrowed for the call.
        check(unsafe { (self.api.dialog_state)(self.api.host, dialog.0, state, FmStr::new(text)) })
    }

    /// Shows `text` below the control `field` of the open dialog `dialog` as its error (empty: clears it); filemar
    /// keeps the default button off while a control has an error. Usually the answer to [`crate::Event::DialogChanged`].
    pub fn dialog_field_error(&self, dialog: DialogId, field: &str, text: &str) -> Result<(), Error> {
        // SAFETY: valid table; the strings are borrowed for the call.
        check(unsafe { (self.api.dialog_field_error)(self.api.host, dialog.0, FmStr::new(field), FmStr::new(text)) })
    }
}

/// A dialog; see [`crate::abi::FmForm`]. A message is one without controls, a question one with several buttons.
#[derive(Clone, Copy, Debug, Default)]
pub struct Form<'a> {
    pub title: &'a str,
    /// The message, the question or what stands above the controls.
    pub text: &'a str,
    /// Shows the text as information, a warning or an error.
    pub level: Level,
    /// The first is the default, the last of several the cancel button; empty: OK, and Cancel when the dialog
    /// has controls.
    pub buttons: &'a [&'a str],
    pub controls: &'a [Control<'a>],
    /// The dialog stays open after a button other than the cancel button, busy until [`Host::dialog_state`] says
    /// otherwise.
    pub keep_open: bool,
}

/// What a [`Control`] is, with what only that kind has.
#[derive(Clone, Copy, Debug, Default)]
pub enum ControlKind<'a> {
    /// A one-line text field.
    #[default]
    Text,
    /// A password: masked, with a button that shows it; filemar never logs it and never keeps it.
    Password,
    /// A text of several lines.
    Multiline,
    /// A number, from the first to the last of `range` (`None`: any number); the value is the number as text.
    Number { range: Option<(f64, f64)> },
    /// A check box with the label next to it; the value is `"true"` or `"false"`.
    Check,
    /// A drop-down of `(value, label)` pairs; the value is one of the values.
    Choice(&'a [(&'a str, &'a str)]),
    /// A path of a file, with a Browse button.
    File,
    /// A path of a folder, with a Browse button.
    Folder,
    /// A text between the controls (the label); no value.
    Note,
    /// A heading (the label) above the controls that follow; no value.
    Heading,
    /// An expander titled with the label (empty: "Advanced"): every control after it shows only while it is open,
    /// and filemar remembers whether it is open. No value; at most one per dialog.
    Advanced,
    /// A text editor in a monospace font that takes the height left (an SQL query); the value is its text. Only in
    /// a surface ([`crate::SurfaceContent::Widgets`]).
    Editor,
    /// A button titled with the label: [`crate::Event::SurfaceButton`] brings the values of every control. No
    /// value. Only in a surface.
    Button,
}

/// A control of a dialog ([`Form::controls`]) or a setting ([`Host::define_setting`]); see
/// [`crate::abi::FmControl`].
#[derive(Clone, Copy, Debug)]
pub struct Control<'a> {
    /// Unique in the dialog; the answer names the control's value with it. May be empty for notes, headings and
    /// the expander.
    pub id: &'a str,
    pub kind: ControlKind<'a>,
    /// Above the control (next to a check box; the text of a note or heading); a setting's title.
    pub label: &'a str,
    /// The value to start with; a setting's value until the user changes it.
    pub value: &'a str,
    /// A light example of a valid input in an empty control, never the label.
    pub placeholder: &'a str,
    /// Short help below the control.
    pub hint: &'a str,
    /// filemar refuses the dialog while the control is empty.
    pub required: bool,
    /// `false`: shown but not changeable.
    pub enabled: bool,
    /// The plugin checks the control while the user edits it: [`crate::Event::DialogChanged`] brings its changes,
    /// [`crate::Host::dialog_field_error`] shows the verdict.
    pub live: bool,
}

impl Default for Control<'_> {
    fn default() -> Self {
        Control {
            id: "",
            kind: ControlKind::Text,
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

/// What a control's kind has besides, as the ABI takes it.
enum RawDetails {
    None,
    Range(FmControlRange),
    Choices { _values: Vec<FmStr>, _labels: Vec<FmStr>, raw: FmControlChoices },
}

/// The raw controls of a dialog or a surface and the details they point to; keep it alive while the raw controls
/// are used.
pub(crate) struct RawControls {
    /// The pointers in `controls` go into this vector's buffer, which stays where it is when this moves.
    _details: Vec<RawDetails>,
    pub(crate) controls: Vec<FmControl>,
}

impl RawControls {
    pub(crate) fn new(controls: &[Control<'_>]) -> RawControls {
        let details: Vec<RawDetails> = controls
            .iter()
            .map(|c| {
                match c.kind {
                    ControlKind::Number { range: Some((min, max)) } => {
                        RawDetails::Range(FmControlRange { size: size_of::<FmControlRange>(), min, max })
                    }
                    ControlKind::Choice(choices) => {
                        let values: Vec<FmStr> = choices.iter().map(|(v, _)| FmStr::new(v)).collect();
                        let labels: Vec<FmStr> = choices.iter().map(|(_, l)| FmStr::new(l)).collect();
                        // The lists' heap buffers do not move when the vectors move into the details.
                        let raw = FmControlChoices {
                            size: size_of::<FmControlChoices>(),
                            values: FmStrList::new(&values),
                            labels: FmStrList::new(&labels),
                        };
                        RawDetails::Choices { _values: values, _labels: labels, raw }
                    }
                    _ => RawDetails::None,
                }
            })
            .collect();
        let raw = controls
            .iter()
            .zip(&details)
            .map(|(c, details)| {
                let kind = match c.kind {
                    ControlKind::Text => abi::CONTROL_TEXT,
                    ControlKind::Password => abi::CONTROL_PASSWORD,
                    ControlKind::Multiline => abi::CONTROL_MULTILINE,
                    ControlKind::Number { .. } => abi::CONTROL_NUMBER,
                    ControlKind::Check => abi::CONTROL_CHECK,
                    ControlKind::Choice(_) => abi::CONTROL_CHOICE,
                    ControlKind::File => abi::CONTROL_FILE,
                    ControlKind::Folder => abi::CONTROL_FOLDER,
                    ControlKind::Note => abi::CONTROL_NOTE,
                    ControlKind::Heading => abi::CONTROL_HEADING,
                    ControlKind::Advanced => abi::CONTROL_ADVANCED,
                    ControlKind::Editor => abi::CONTROL_EDITOR,
                    ControlKind::Button => abi::CONTROL_BUTTON,
                };
                let flags = if c.required { abi::CONTROL_REQUIRED } else { 0 }
                    | if c.enabled { 0 } else { abi::CONTROL_DISABLED }
                    | if c.live { abi::CONTROL_LIVE } else { 0 };
                FmControl {
                    size: size_of::<FmControl>(),
                    id: FmStr::new(c.id),
                    kind,
                    flags,
                    label: FmStr::new(c.label),
                    value: FmStr::new(c.value),
                    placeholder: FmStr::new(c.placeholder),
                    hint: FmStr::new(c.hint),
                    details: match details {
                        RawDetails::None => std::ptr::null(),
                        RawDetails::Range(range) => std::ptr::from_ref(range).cast(),
                        RawDetails::Choices { raw, .. } => std::ptr::from_ref(raw).cast(),
                    },
                }
            })
            .collect();
        RawControls { _details: details, controls: raw }
    }
}
