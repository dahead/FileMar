//! Property lists, the format macOS keeps tags in and its tools answer in, and the archives
//! its programs keep objects in, both read into [`Plist`] through Foundation.

use objc2::ClassType;
use objc2::rc::autoreleasepool;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::{
    NSArray, NSData, NSDate, NSDictionary, NSKeyedUnarchiver, NSNull, NSNumber, NSPropertyListMutabilityOptions,
    NSPropertyListSerialization, NSSet, NSString, NSURL, NSUUID,
};
use std::collections::HashMap;

/// A value of a property list, as far as filemar reads them.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Plist {
    Text(String),
    Number(u64),
    List(Vec<Plist>),
    Table(HashMap<String, Plist>),
    Data(Vec<u8>),
    /// A date, and what only archives hold (an identifier, a URL).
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

    /// The value whose objects `archive` holds, as `NSKeyedArchiver` writes them; `None` when it is no archive or holds
    /// objects of classes a list or table does not have.
    pub(super) fn unarchive(archive: &[u8]) -> Option<Plist> {
        let classes: [&AnyClass; 9] = [
            NSArray::<AnyObject>::class(),
            NSData::class(),
            NSDate::class(),
            NSDictionary::<AnyObject, AnyObject>::class(),
            NSNull::class(),
            NSNumber::class(),
            NSString::class(),
            NSURL::class(),
            NSUUID::class(),
        ];
        autoreleasepool(|_| {
            let classes = NSSet::from_slice(&classes);
            // SAFETY: the classes are those of plain values, which can be read from an archive safely.
            let value = unsafe {
                NSKeyedUnarchiver::unarchivedObjectOfClasses_fromData_error(&classes, &NSData::with_bytes(archive))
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
        } else if let Some(data) = value.downcast_ref::<NSData>() {
            Plist::Data(data.to_vec())
        } else {
            Plist::Other
        }
    }

    pub(super) fn text(&self) -> Option<&str> {
        match self {
            Plist::Text(text) => Some(text),
            Plist::Number(_) | Plist::List(_) | Plist::Table(_) | Plist::Data(_) | Plist::Other => None,
        }
    }

    pub(super) fn number(&self) -> Option<u64> {
        match self {
            Plist::Number(number) => Some(*number),
            Plist::Text(_) | Plist::List(_) | Plist::Table(_) | Plist::Data(_) | Plist::Other => None,
        }
    }

    pub(super) fn data(&self) -> Option<&[u8]> {
        match self {
            Plist::Data(data) => Some(data),
            Plist::Text(_) | Plist::Number(_) | Plist::List(_) | Plist::Table(_) | Plist::Other => None,
        }
    }

    /// The values of a list; none for anything else.
    pub(super) fn items(&self) -> &[Plist] {
        match self {
            Plist::List(items) => items,
            Plist::Text(_) | Plist::Number(_) | Plist::Table(_) | Plist::Data(_) | Plist::Other => &[],
        }
    }

    /// The value a table has under `key`.
    pub(super) fn get(&self, key: &str) -> Option<&Plist> {
        match self {
            Plist::Table(table) => table.get(key),
            Plist::Text(_) | Plist::Number(_) | Plist::List(_) | Plist::Data(_) | Plist::Other => None,
        }
    }
}
