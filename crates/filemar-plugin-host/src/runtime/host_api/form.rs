//! Forms (API 0.9): reading and checking the fields of a `DIALOG_FORM`.

use super::{optional_id, text, texts};
use crate::protocol::FormField;
use filemar_plugin_api::abi::{
    self, FIELD_ADVANCED, FIELD_CHECK, FIELD_CHOICE, FIELD_DISABLED, FIELD_HEADING, FIELD_NOTE, FIELD_REQUIRED,
    FIELD_TEXT, FmFormField, FmStatus,
};
use std::collections::HashSet;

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
            label: label.to_owned(),
            value: value.to_owned(),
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
                if !choices.contains(&field.value) {
                    field.value = choices[0].clone();
                }
                let labels = if labels.is_empty() { choices.clone() } else { labels };
                field.choices = choices.into_iter().zip(labels).collect();
            }
            FIELD_CHECK => field.value = if field.value == "true" { "true" } else { "false" }.to_owned(),
            _ if !valued => field.value.clear(),
            _ => {}
        }
        fields.push(field);
    }
    Ok(fields)
}
