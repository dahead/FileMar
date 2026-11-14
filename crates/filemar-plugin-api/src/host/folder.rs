//! [`Host`]'s data of a folder in API 0.9: the marks of its items, the values of a field for its items and the
//! status bar text, each a call of its own that replaces its part.

use super::{Error, Host, check};
use crate::Value;
use crate::abi::{self, FmItemMark, FmItemValue, FmStr, FmValue};

impl Host {
    /// Sets the marks of the items of `folder` (a folder's full path, or the path of a container of nodes),
    /// replacing the marks the plugin set there before: `(item, mark id)` pairs, an item named by its full path
    /// (a node by its path) and listed once per mark. Callable from any thread.
    pub fn set_item_marks(&self, folder: &str, marks: &[(&str, &str)]) -> Result<(), Error> {
        let raw: Vec<FmItemMark> = marks
            .iter()
            .map(|(item, mark)| FmItemMark {
                size: size_of::<FmItemMark>(),
                item: FmStr::new(item),
                mark: FmStr::new(mark),
            })
            .collect();
        // SAFETY: valid table; the elements and their strings live for the call.
        check(unsafe { (self.api.set_item_marks)(self.api.host, FmStr::new(folder), raw.as_ptr(), raw.len()) })
    }

    /// Sets the values the items of `folder` have for the plugin's field `field`, replacing the values of that
    /// field there: `(item, value)` pairs. The field is a column of the folder while it has values. Callable from
    /// any thread.
    pub fn set_item_values(&self, folder: &str, field: &str, values: &[(&str, Value)]) -> Result<(), Error> {
        let raw: Vec<FmItemValue> = values
            .iter()
            .map(|(item, value)| {
                let (kind, number, text) = match value {
                    Value::None => (abi::VALUE_NONE, 0, FmStr::EMPTY),
                    Value::Text(text) => (abi::VALUE_TEXT, 0, FmStr::new(text)),
                    Value::Number(number) => (abi::VALUE_NUMBER, *number, FmStr::EMPTY),
                };
                FmItemValue {
                    size: size_of::<FmItemValue>(),
                    item: FmStr::new(item),
                    value: FmValue { size: size_of::<FmValue>(), kind, number, text },
                }
            })
            .collect();
        let (folder, field) = (FmStr::new(folder), FmStr::new(field));
        // SAFETY: valid table; the elements and their strings live for the call.
        check(unsafe { (self.api.set_item_values)(self.api.host, folder, field, raw.as_ptr(), raw.len()) })
    }

    /// Sets the text in the status bar while `folder` is shown; empty: none. Callable from any thread.
    pub fn set_folder_status(&self, folder: &str, text: &str) -> Result<(), Error> {
        // SAFETY: valid table; the strings are borrowed for the call.
        check(unsafe { (self.api.set_folder_status)(self.api.host, FmStr::new(folder), FmStr::new(text)) })
    }
}
