//! Forms (API 0.9): reading and checking the fields of a `DIALOG_FORM`, and the plugin's errors for them.

use super::{context, id, optional_id, status, text, texts};
use crate::protocol::{Action, FormField};
use filemar_core::secret::Secret;
use filemar_plugin_api::abi::{
    self, DIALOG_BUSY, DIALOG_CLOSE, FIELD_ADVANCED, FIELD_CHECK, FIELD_CHOICE, FIELD_DISABLED, FIELD_HEADING,
    FIELD_LIVE, FIELD_NOTE, FIELD_REQUIRED, FIELD_TEXT, FmFormField, FmStatus, FmStr,
};
use std::collections::HashSet;
use std::ffi::c_void;

/// Most fields of one form.
const MAX_FIELDS: usize = 200;

/// Whether a field of `kind` has a value (and so needs an id).
pub(crate) fn has_value(kind: u32) -> bool {
    !matches!(kind, FIELD_NOTE | FIELD_HEADING | FIELD_ADVANCED)
}

/// Reads the fields of a form: every field of a kind with a value has an id of its own, a choice has choices (its
/// value one of them), a check box's value is `"true"` or `"false"`, and there is at most one expander.
///
/// # Safety
/// `ptr` must be null or point to `count` fields that start with their `size`, with strings and lists valid for
/// the call.
pub(super) unsafe fn read_fields(ptr: *const FmFormField, count: usize) -> Result<Vec<FormField>, FmStatus> {
    if count == 0 || count > MAX_FIELDS {
        return Err(FmStatus::INVALID_ARGUMENT);
    }
    // SAFETY: forwarded.
    let raw = unsafe { abi::elements(ptr, count) }.ok_or(FmStatus::INVALID_ARGUMENT)?;
    let (mut ids, mut expanders, mut fields) = (HashSet::new(), 0, Vec::with_capacity(count));
    for f in raw {
        if !(FIELD_TEXT..=FIELD_ADVANCED).contains(&f.kind) {
            return Err(FmStatus::UNSUPPORTED);
        }
        // SAFETY: strings and lists valid for the call (caller).
        let (id, label, value, placeholder, hint, choices, labels) = unsafe {
            (
                optional_id(f.id)?,
                text(f.label)?,
                text(f.value)?,
                text(f.placeholder)?,
                text(f.hint)?,
                texts(f.choices)?,
                texts(f.choice_labels)?,
            )
        };
        let valued = has_value(f.kind);
        if (valued && id.is_empty()) || (!id.is_empty() && !ids.insert(id)) {
            return Err(FmStatus::INVALID_ARGUMENT);
        }
        expanders += usize::from(f.kind == FIELD_ADVANCED);
        if expanders > 1 || (!labels.is_empty() && labels.len() != choices.len()) {
            return Err(FmStatus::INVALID_ARGUMENT);
        }
        let mut field = FormField {
            id: id.to_owned(),
            kind: f.kind,
            required: f.flags & FIELD_REQUIRED != 0 && valued,
            enabled: f.flags & FIELD_DISABLED == 0,
            live: f.flags & FIELD_LIVE != 0 && valued,
            label: label.to_owned(),
            value: Secret::from(value),
            placeholder: placeholder.to_owned(),
            hint: hint.to_owned(),
            choices: Vec::new(),
            min: if f.min.is_finite() { f.min } else { 0.0 },
            max: if f.max.is_finite() { f.max } else { 0.0 },
        };
        match f.kind {
            FIELD_CHOICE => {
                if choices.is_empty() {
                    return Err(FmStatus::INVALID_ARGUMENT);
                }
                if !choices.iter().any(|c| *c == *field.value) {
                    field.value = Secret::from(choices[0].as_str());
                }
                let labels = if labels.is_empty() { choices.clone() } else { labels };
                field.choices = choices.into_iter().zip(labels).collect();
            }
            FIELD_CHECK => field.value = Secret::from(if &*field.value == "true" { "true" } else { "false" }),
            _ if !valued => field.value = Secret::default(),
            _ => {}
        }
        fields.push(field);
    }
    Ok(fields)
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
