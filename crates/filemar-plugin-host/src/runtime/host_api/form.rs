//! Dialogs and settings of API 0.9: reading and checking a form and its controls, a setting described as a
//! control, and the plugin's errors for the controls of an open dialog.

use super::{context, id, optional_id, read, status, text, texts, write_out};
use crate::protocol::{Action, Contribution, DIALOG_FORM, Dialog, FormField, Setting};
use filemar_core::secret::Secret;
use filemar_plugin_api::abi::{
    self, CONTROL_ADVANCED, CONTROL_ALL, CONTROL_BUTTON, CONTROL_CHECK, CONTROL_CHOICE, CONTROL_DISABLED,
    CONTROL_HEADING, CONTROL_LIVE, CONTROL_NOTE, CONTROL_NUMBER, CONTROL_REQUIRED, CONTROL_TEXT, DIALOG_BUSY,
    DIALOG_CLOSE, DIALOG_MESSAGE, DIALOG_QUESTION, FORM_ALL, FORM_KEEP_OPEN, FmControl, FmControlChoices,
    FmControlRange, FmForm, FmStatus, FmStr, LOG_ERROR, LOG_WARN, SETTING_BOOL, SETTING_CHOICE, SETTING_NUMBER,
    SETTING_TEXT,
};
use std::collections::HashSet;
use std::ffi::c_void;

/// Most controls of one dialog.
const MAX_CONTROLS: usize = 200;

/// Whether a control of `kind` has a value (and so needs an id; a button needs one too).
pub(crate) fn has_value(kind: u32) -> bool {
    !matches!(kind, CONTROL_NOTE | CONTROL_HEADING | CONTROL_ADVANCED | CONTROL_BUTTON)
}

/// Reads one control: a kind and flags this version knows (the editor and the button only in a surface), a choice
/// with choices (its value one of them), a check box whose value is `"true"` or `"false"`, a number with a range
/// that is one. In a surface every control with a value is live.
///
/// # Safety
/// The control's strings and its details must be valid for the call.
unsafe fn read_control(c: &FmControl, surface: bool) -> Result<FormField, FmStatus> {
    let last = if surface { CONTROL_BUTTON } else { CONTROL_ADVANCED };
    if !(CONTROL_TEXT..=last).contains(&c.kind) || c.flags & !CONTROL_ALL != 0 {
        return Err(FmStatus::UNSUPPORTED);
    }
    let valued = has_value(c.kind);
    // SAFETY: strings valid for the call (caller).
    let mut control = unsafe {
        FormField {
            id: optional_id(c.id)?.to_owned(),
            kind: c.kind,
            required: c.flags & CONTROL_REQUIRED != 0 && valued,
            enabled: c.flags & CONTROL_DISABLED == 0,
            live: (surface || c.flags & CONTROL_LIVE != 0) && valued,
            label: text(c.label)?.to_owned(),
            value: Secret::from(text(c.value)?),
            placeholder: text(c.placeholder)?.to_owned(),
            hint: text(c.hint)?.to_owned(),
            choices: Vec::new(),
            min: 0.0,
            max: 0.0,
        }
    };
    if (valued || c.kind == CONTROL_BUTTON) && control.id.is_empty() {
        return Err(FmStatus::INVALID_ARGUMENT);
    }
    match c.kind {
        CONTROL_NUMBER if !c.details.is_null() => {
            // SAFETY: the details of a number are a range (ABI contract).
            let range = unsafe { read(c.details.cast::<FmControlRange>()) }?;
            if !(range.min.is_finite() && range.max.is_finite() && range.min <= range.max) {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            (control.min, control.max) = (range.min, range.max);
        }
        CONTROL_CHOICE => {
            // SAFETY: the details of a drop-down are its choices (ABI contract); null is refused by `read`.
            let (values, labels) = unsafe {
                let choices = read(c.details.cast::<FmControlChoices>())?;
                (texts(choices.values)?, texts(choices.labels)?)
            };
            if values.is_empty() || !(labels.is_empty() || labels.len() == values.len()) {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            if !values.iter().any(|v| *v == *control.value) {
                control.value = Secret::from(values[0].as_str());
            }
            let labels = if labels.is_empty() { values.clone() } else { labels };
            control.choices = values.into_iter().zip(labels).collect();
        }
        CONTROL_CHECK => control.value = Secret::from(if &*control.value == "true" { "true" } else { "false" }),
        _ if !valued => control.value = Secret::default(),
        _ => {}
    }
    Ok(control)
}

/// Reads the controls of a dialog or (`surface`) a widget surface: every control with a value has an id of its
/// own, and there is at most one expander.
///
/// # Safety
/// `ptr` must be null or point to `count` controls that start with their `size`, with strings and details valid
/// for the call.
pub(super) unsafe fn read_controls(
    ptr: *const FmControl,
    count: usize,
    surface: bool,
) -> Result<Vec<FormField>, FmStatus> {
    if count > MAX_CONTROLS {
        return Err(FmStatus::INVALID_ARGUMENT);
    }
    // SAFETY: forwarded.
    let raw = unsafe { abi::elements(ptr, count) }.ok_or(FmStatus::INVALID_ARGUMENT)?;
    let (mut ids, mut expanders, mut controls) = (HashSet::new(), 0, Vec::with_capacity(count));
    for c in raw {
        // SAFETY: forwarded.
        let control = unsafe { read_control(&c, surface) }?;
        expanders += usize::from(c.kind == CONTROL_ADVANCED);
        if expanders > 1 || (!control.id.is_empty() && !ids.insert(control.id.clone())) {
            return Err(FmStatus::INVALID_ARGUMENT);
        }
        controls.push(control);
    }
    Ok(controls)
}

pub(super) unsafe extern "C" fn show_form(host: *mut c_void, form: *const FmForm, dialog: *mut u64) -> FmStatus {
    // SAFETY: our pointer and a struct valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let (ctx, f) = (context(host), read(form)?);
            // The answer carries the controls' values: a plugin that takes its events as API 0.8 cannot read it.
            if ctx.api_minor < 9 || f.flags & !FORM_ALL != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let (fields, buttons) = (read_controls(f.controls, f.control_count, false)?, texts(f.buttons)?);
            // filemar draws a dialog without controls as a message, or as a question when it has a cancel button.
            let kind = match (fields.is_empty(), buttons.len()) {
                (false, _) => DIALOG_FORM,
                (true, 0 | 1) => DIALOG_MESSAGE,
                (true, _) => DIALOG_QUESTION,
            };
            let shown = Dialog {
                kind,
                title: text(f.title)?.to_owned(),
                text: text(f.text)?.to_owned(),
                buttons,
                error: matches!(f.level, LOG_ERROR | LOG_WARN),
                keep_open: f.flags & FORM_KEEP_OPEN != 0 && !fields.is_empty(),
                fields,
                ..Dialog::default()
            };
            let id = ctx.shared.new_id();
            ctx.act(Action::Dialog { id, dialog: shown });
            write_out(dialog, id);
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn define_setting(host: *mut c_void, setting: *const FmControl) -> FmStatus {
    // SAFETY: our pointer and a struct valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let c = read(setting)?;
            // The settings page shows these kinds; a setting is always there to be changed.
            let kind = match c.kind {
                CONTROL_CHECK => SETTING_BOOL,
                CONTROL_TEXT => SETTING_TEXT,
                CONTROL_NUMBER => SETTING_NUMBER,
                CONTROL_CHOICE => SETTING_CHOICE,
                _ => return Err(FmStatus::UNSUPPORTED),
            };
            if c.flags != 0 {
                return Err(FmStatus::UNSUPPORTED);
            }
            let control = read_control(&c, false)?;
            let setting = Setting {
                id: id(c.id)?.to_owned(),
                kind,
                title: control.label,
                description: control.hint,
                default: control.value.as_str().to_owned(),
                choices: control.choices,
                min: control.min,
                max: control.max,
            };
            context(host).contribute(&[], Contribution::Setting(setting))
        })()
    })
}

pub(super) unsafe extern "C" fn dialog_field_error(
    host: *mut c_void,
    dialog: u64,
    field: FmStr,
    error: FmStr,
) -> FmStatus {
    // SAFETY: our pointer and borrowed strings (ABI contract).
    status(unsafe {
        (|| {
            let ctx = context(host);
            if dialog == 0 {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let (field, text) = (id(field)?.to_owned(), text(error)?.to_owned());
            ctx.act(Action::DialogFieldError { id: dialog, field, text });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn dialog_state(host: *mut c_void, dialog: u64, state: u32, text: FmStr) -> FmStatus {
    // SAFETY: our pointer and a borrowed string (ABI contract).
    status(unsafe {
        (|| {
            let ctx = context(host);
            if dialog == 0 || !(DIALOG_BUSY..=DIALOG_CLOSE).contains(&state) {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let text = super::text(text)?.to_owned();
            ctx.act(Action::DialogState { id: dialog, state, text });
            Ok(())
        })()
    })
}
