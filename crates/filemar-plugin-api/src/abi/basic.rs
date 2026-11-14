//! The basic types of the ABI: borrowed strings, lists of strings and call results.

use std::str::Utf8Error;

/// A borrowed UTF-8 string: pointer and length in bytes, not NUL-terminated. `ptr` may be null when `len` is 0.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmStr {
    pub ptr: *const u8,
    pub len: usize,
}

impl FmStr {
    /// The empty string.
    pub const EMPTY: FmStr = FmStr { ptr: std::ptr::null(), len: 0 };

    /// Borrows `s`; the result is valid as long as `s` is.
    pub const fn new(s: &str) -> FmStr {
        FmStr { ptr: s.as_ptr(), len: s.len() }
    }

    /// The string, checked for UTF-8.
    ///
    /// # Safety
    /// `ptr` must point to `len` readable bytes that stay valid and unchanged for `'a` (or `len` must be 0).
    pub unsafe fn as_str<'a>(self) -> Result<&'a str, Utf8Error> {
        if self.len == 0 || self.ptr.is_null() {
            return Ok("");
        }
        // SAFETY: the caller guarantees `len` readable bytes at `ptr` for `'a`.
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(self.ptr, self.len) })
    }
}

/// A borrowed list of strings. `items` may be null when `len` is 0.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmStrList {
    pub items: *const FmStr,
    pub len: usize,
}

impl FmStrList {
    /// The empty list.
    pub const EMPTY: FmStrList = FmStrList { items: std::ptr::null(), len: 0 };

    /// Borrows `items`; the result is valid as long as `items` (and the strings they point to) are.
    pub const fn new(items: &[FmStr]) -> FmStrList {
        FmStrList { items: items.as_ptr(), len: items.len() }
    }

    /// The items.
    ///
    /// # Safety
    /// `items` must point to `len` initialized [`FmStr`]s that stay valid for `'a` (or `len` must be 0).
    pub unsafe fn as_slice<'a>(self) -> &'a [FmStr] {
        if self.len == 0 || self.items.is_null() {
            return &[];
        }
        // SAFETY: the caller guarantees `len` initialized items at `items` for `'a`.
        unsafe { std::slice::from_raw_parts(self.items, self.len) }
    }
}

/// Result of a call. Unknown values mean failure.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FmStatus(pub i32);

impl FmStatus {
    pub const OK: FmStatus = FmStatus(0);
    /// A pointer was null, a string not UTF-8, an id malformed or a `size` too small.
    pub const INVALID_ARGUMENT: FmStatus = FmStatus(1);
    /// The id is already registered by this plugin.
    pub const DUPLICATE_ID: FmStatus = FmStatus(2);
    /// No contribution with this id.
    pub const NOT_FOUND: FmStatus = FmStatus(3);
    /// The host does not support this (e.g. an unknown flag).
    pub const UNSUPPORTED: FmStatus = FmStatus(4);
    /// Anything else; the plugin or the host logged the reason.
    pub const FAILED: FmStatus = FmStatus(5);
    /// API 0.9: the call would wait for the thread that made it.
    pub const DEADLOCK: FmStatus = FmStatus(6);
    /// API 0.9: filemar cancelled the job the call served.
    pub const CANCELLED: FmStatus = FmStatus(7);
}
