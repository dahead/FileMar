//! filemar's own checks of a plugin's form fields (API 0.9): a required field must not be empty, a number field
//! holds a number in its range. The plugin's own checks come on top ([`super::plugin_form`]).

use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_plugin_api::abi::{CONTROL_CHECK, CONTROL_CHOICE, CONTROL_NUMBER};
use filemar_plugin_host::client::FormField;

/// Why `value` is no valid value of the field `def`; `None`: it is one. A disabled field is never wrong.
pub fn field_error(def: &FormField, value: &str) -> Option<String> {
    if !def.enabled || matches!(def.kind, CONTROL_CHECK | CONTROL_CHOICE) {
        return None;
    }
    let text = value.trim();
    if text.is_empty() {
        return def.required.then(|| t("Fill in this field.").to_owned());
    }
    if def.kind != CONTROL_NUMBER {
        return None;
    }
    let Ok(n) = text.parse::<f64>() else { return Some(t("Enter a number.").to_owned()) };
    let ranged = def.min != 0.0 || def.max != 0.0;
    (ranged && !(def.min..=def.max).contains(&n)).then(|| tf!("Enter a number from {} to {}.", def.min, def.max))
}

/// The reason next to the disabled default button: the field's label and what is wrong with it.
pub fn reason(label: &str, error: &str) -> String {
    if label.is_empty() { error.to_owned() } else { tf!("{}: {}", label, error) }
}

#[cfg(test)]
mod tests {
    use super::field_error;
    use filemar_plugin_api::abi::{CONTROL_CHECK, CONTROL_NUMBER, CONTROL_PASSWORD, CONTROL_TEXT};
    use filemar_plugin_host::client::FormField;

    fn field(kind: u32, required: bool) -> FormField {
        FormField { kind, required, enabled: true, ..FormField::default() }
    }

    #[test]
    fn a_required_field_must_not_be_empty() {
        assert!(field_error(&field(CONTROL_TEXT, true), "  ").is_some());
        assert!(field_error(&field(CONTROL_PASSWORD, true), "x").is_none());
        assert!(field_error(&field(CONTROL_TEXT, false), "").is_none());
        // A check box always has a value.
        assert!(field_error(&field(CONTROL_CHECK, true), "false").is_none());
    }

    #[test]
    fn a_number_must_be_one_in_its_range() {
        let port = FormField { min: 1.0, max: 65535.0, ..field(CONTROL_NUMBER, false) };
        assert!(field_error(&port, "22").is_none());
        assert!(field_error(&port, " 2.5 ").is_none());
        assert!(field_error(&port, "0").is_some());
        assert!(field_error(&port, "twenty").is_some());
        assert!(field_error(&port, "").is_none(), "empty and not required");
        let any = field(CONTROL_NUMBER, false);
        assert!(field_error(&any, "-1e9").is_none(), "both 0: any number");
    }

    #[test]
    fn a_disabled_field_is_never_wrong() {
        let disabled = FormField { enabled: false, ..field(CONTROL_TEXT, true) };
        assert!(field_error(&disabled, "").is_none());
    }
}
