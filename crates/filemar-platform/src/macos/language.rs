//! The language the user reads: the first of the preferred languages in the system's settings.

use crate::types::Locale;
use objc2::rc::autoreleasepool;
use objc2_foundation::NSLocale;

pub(super) fn ui_language() -> Option<Locale> {
    autoreleasepool(|_| Locale::new(NSLocale::preferredLanguages().firstObject()?.to_string()))
}
