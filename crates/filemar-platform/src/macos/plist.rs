//! Property lists, the format macOS keeps tags in and its tools answer in, read into [`Plist`] through Foundation.

use objc2::rc::autoreleasepool;
use objc2::runtime::AnyObject;
use objc2_foundation::{
    NSArray, NSData, NSDictionary, NSNumber, NSPropertyListMutabilityOptions, NSPropertyListSerialization, NSString,
};
use std::collections::HashMap;

/// A value of a property list, as far as filemar reads them.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Plist {
    Text(String),
    Number(u64),
    List(Vec<Plist>),
    Table(HashMap<String, Plist>),
    /// A date or data.
    Other,
}

impl Plist {
    /// The value written in `bytes`, in any of the formats; `None` when they are no property list.
    pub(super) fn parse(bytes: &[u8]) -> Option<Plist> {
        autoreleasepool(|_| {
            let data = NSData::with_bytes(bytes);
            // SAFETY: a null format is allowed (the format found is not asked for).
            let value = unsafe {
                NSPropertyListSerialization::propertyListWithData_options_format_error(
                    &data,
                    NSPropertyListMutabilityOptions::empty(),
                    std::ptr::null_mut(),
                )
            };
            value.ok().map(|value| Plist::of(&value))
        })
    }

    fn of(value: &AnyObject) -> Plist {
        if let Some(text) = value.downcast_ref::<NSString>() {
            Plist::Text(text.to_string())
        } else if let Some(number) = value.downcast_ref::<NSNumber>() {
            Plist::Number(number.as_u64())
        } else if let Some(list) = value.downcast_ref::<NSArray>() {
            Plist::List(list.iter().map(|item| Plist::of(&item)).collect())
        } else if let Some(table) = value.downcast_ref::<NSDictionary>() {
            let (keys, values) = table.to_vecs();
            let named = keys.iter().zip(&values);
            Plist::Table(
                named.filter_map(|(k, v)| Some((k.downcast_ref::<NSString>()?.to_string(), Plist::of(v)))).collect(),
            )
        } else {
            Plist::Other
        }
    }

    pub(super) fn text(&self) -> Option<&str> {
        match self {
            Plist::Text(text) => Some(text),
            Plist::Number(_) | Plist::List(_) | Plist::Table(_) | Plist::Other => None,
        }
    }

    pub(super) fn number(&self) -> Option<u64> {
        match self {
            Plist::Number(number) => Some(*number),
            Plist::Text(_) | Plist::List(_) | Plist::Table(_) | Plist::Other => None,
        }
    }

    /// The values of a list; none for anything else.
    pub(super) fn items(&self) -> &[Plist] {
        match self {
            Plist::List(items) => items,
            Plist::Text(_) | Plist::Number(_) | Plist::Table(_) | Plist::Other => &[],
        }
    }

    /// The value a table has under `key`.
    pub(super) fn get(&self, key: &str) -> Option<&Plist> {
        match self {
            Plist::Table(table) => table.get(key),
            Plist::Text(_) | Plist::Number(_) | Plist::List(_) | Plist::Other => None,
        }
    }
}
