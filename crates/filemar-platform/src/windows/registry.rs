//! Minimal registry access (current user, classes, the machine read only): read string values, list subkeys and value names, set/delete values.

use super::util::{WideString, from_wide_string};
use std::io;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
    RRF_NOEXPAND, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey,
    RegDeleteKeyValueW, RegDeleteTreeW, RegEnumKeyExW, RegEnumValueW, RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW,
    RegSetKeyValueW,
};
use windows::core::{PCWSTR, PWSTR};

fn check(err: WIN32_ERROR) -> io::Result<()> {
    if err == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(err.0 as i32)) }
}

/// An open registry key, closed on drop.
pub(super) struct Key(HKEY);

impl Key {
    pub(crate) fn open_user(path: &str) -> io::Result<Key> {
        let path = WideString::new(path)?;
        let mut key = HKEY::default();
        // SAFETY: `path` is a `WideString` and `key` is a valid out value; the key is closed by `Key`.
        check(unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_pcwstr(), None, KEY_READ, &mut key) })?;
        Ok(Key(key))
    }

    /// A key below `HKEY_LOCAL_MACHINE`, read only.
    pub(crate) fn open_machine(path: &str) -> io::Result<Key> {
        let path = WideString::new(path)?;
        let mut key = HKEY::default();
        // SAFETY: `path` is a `WideString` and `key` is a valid out value; the key is closed by `Key`.
        check(unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_pcwstr(), None, KEY_READ, &mut key) })?;
        Ok(Key(key))
    }

    /// A key below `HKEY_CLASSES_ROOT` (the user's and the machine's classes merged).
    pub(crate) fn open_classes(path: &str) -> io::Result<Key> {
        let path = WideString::new(path)?;
        let mut key = HKEY::default();
        // SAFETY: `path` is a `WideString` and `key` is a valid out value; the key is closed by `Key`.
        check(unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, path.as_pcwstr(), None, KEY_READ, &mut key) })?;
        Ok(Key(key))
    }

    pub(super) fn open_sub(&self, name: &str) -> io::Result<Key> {
        let name = WideString::new(name)?;
        let mut key = HKEY::default();
        // SAFETY: `self.0` is an open key, `name` is a `WideString` and `key` is a valid out value.
        check(unsafe { RegOpenKeyExW(self.0, name.as_pcwstr(), None, KEY_READ, &mut key) })?;
        Ok(Key(key))
    }

    /// A `REG_DWORD` value.
    pub(crate) fn dword(&self, value: &str) -> Option<u32> {
        let value = WideString::new(value).ok()?;
        let mut data = 0u32;
        let mut bytes = 4u32;
        let ptr = (&raw mut data).cast();
        let flags = RRF_RT_REG_DWORD;
        // SAFETY: `self.0` is an open key, `value` is a `WideString`, and `data` holds the four bytes `bytes`
        // announces.
        check(unsafe {
            RegGetValueW(self.0, PCWSTR::null(), value.as_pcwstr(), flags, None, Some(ptr), Some(&mut bytes))
        })
        .ok()?;
        Some(data)
    }

    /// A `REG_SZ` value, or a `REG_EXPAND_SZ` one with its `%VARIABLES%` expanded.
    pub(super) fn string(&self, value: &str) -> Option<String> {
        get_string(self.0, value)
    }

    pub(crate) fn subkeys(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut buf = [0u16; 256];
        for index in 0.. {
            let mut len = buf.len() as u32;
            // SAFETY: `self.0` is an open key; `len` announces the length of `buf` in characters.
            let err = unsafe {
                RegEnumKeyExW(self.0, index, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None)
            };
            if err != ERROR_SUCCESS {
                break;
            }
            names.push(from_wide_string(&buf[..len as usize]));
        }
        names
    }

    /// When the key (its values or subkeys) was last written.
    pub(crate) fn last_write(&self) -> Option<windows::Win32::Foundation::FILETIME> {
        let mut time = windows::Win32::Foundation::FILETIME::default();
        // SAFETY: only the last-write time is asked for.
        let err = unsafe {
            RegQueryInfoKeyW(self.0, None, None, None, None, None, None, None, None, None, None, Some(&mut time))
        };
        (err == ERROR_SUCCESS).then_some(time)
    }

    pub(crate) fn value_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut buf = vec![0u16; 32_768];
        for index in 0.. {
            let mut len = buf.len() as u32;
            // SAFETY: `self.0` is an open key; `len` announces the length of `buf` in characters.
            let err = unsafe {
                RegEnumValueW(self.0, index, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None)
            };
            if err != ERROR_SUCCESS {
                break;
            }
            names.push(from_wide_string(&buf[..len as usize]));
        }
        names
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key was opened by this wrapper and is closed only here.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

/// Reads both string types as stored (`RRF_NOEXPAND`: `RRF_RT_REG_EXPAND_SZ` is only valid with it) and
/// expands a `REG_EXPAND_SZ` itself, so the result does not depend on how `RegGetValueW` treats the type flags.
fn get_string(key: HKEY, value: &str) -> Option<String> {
    let value = WideString::new(value).ok()?;
    let mut bytes = 0u32;
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let name = value.as_pcwstr();
    let mut kind = REG_VALUE_TYPE::default();
    // SAFETY: `key` is open and `name` comes from a `WideString`; without a buffer the call only reports the size.
    check(unsafe { RegGetValueW(key, PCWSTR::null(), name, flags, None, None, Some(&mut bytes)) }).ok()?;
    let mut buf = vec![0u16; bytes as usize / 2 + 1];
    let ptr = buf.as_mut_ptr().cast();
    // SAFETY: `buf` is at least `bytes` bytes long, the size the call above reported and the most this call writes.
    check(unsafe { RegGetValueW(key, PCWSTR::null(), name, flags, Some(&mut kind), Some(ptr), Some(&mut bytes)) })
        .ok()?;
    if kind != REG_EXPAND_SZ {
        return Some(from_wide_string(&buf));
    }
    // SAFETY: `buf` is NUL-terminated; the first call asks for the size, the second fills a buffer of that size.
    unsafe {
        let source = PCWSTR(buf.as_ptr());
        let len = ExpandEnvironmentStringsW(source, None);
        let mut expanded = vec![0u16; len as usize + 1];
        (ExpandEnvironmentStringsW(source, Some(&mut expanded)) != 0).then(|| from_wide_string(&expanded))
    }
}

/// A `REG_BINARY` value below `HKEY_CURRENT_USER`.
pub(crate) fn user_binary(path: &str, value: &str) -> Option<Vec<u8>> {
    let key = Key::open_user(path).ok()?;
    let value = WideString::new(value).ok()?;
    let name = value.as_pcwstr();
    let mut bytes = 0u32;
    let flags = RRF_RT_REG_BINARY;
    // SAFETY: the key is open and `name` comes from a `WideString`; without a buffer the call only reports the size.
    check(unsafe { RegGetValueW(key.0, PCWSTR::null(), name, flags, None, None, Some(&mut bytes)) }).ok()?;
    let mut buf = vec![0u8; bytes as usize];
    let ptr = buf.as_mut_ptr().cast();
    // SAFETY: `buf` is `bytes` bytes long, the most this call writes.
    check(unsafe { RegGetValueW(key.0, PCWSTR::null(), name, flags, None, Some(ptr), Some(&mut bytes)) }).ok()?;
    buf.truncate(bytes as usize);
    Some(buf)
}

pub(crate) fn user_string(path: &str, value: &str) -> Option<String> {
    Key::open_user(path).ok()?.string(value)
}

/// A string value below `HKEY_CLASSES_ROOT`.
pub(crate) fn classes_string(path: &str, value: &str) -> Option<String> {
    Key::open_classes(path).ok()?.string(value)
}

/// Sets a `REG_SZ` value below `HKEY_CURRENT_USER` (the key is created if needed).
pub(crate) fn set_user_string(path: &str, value: &str, data: &str) -> io::Result<()> {
    let (path, value, data) = (WideString::new(path)?, WideString::new(value)?, WideString::new(data)?);
    let bytes = data.byte_len();
    // SAFETY: the three strings are `WideString`s, and `bytes` is the length of `data` with its NUL.
    check(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            path.as_pcwstr(),
            value.as_pcwstr(),
            REG_SZ.0,
            Some(data.as_pcwstr().0.cast()),
            bytes,
        )
    })
}

/// Deletes a value below `HKEY_CURRENT_USER`; a missing value is not an error.
pub(crate) fn delete_user_value(path: &str, value: &str) -> io::Result<()> {
    let (path, value) = (WideString::new(path)?, WideString::new(value)?);
    // SAFETY: both strings are `WideString`s.
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, path.as_pcwstr(), value.as_pcwstr()) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        err => check(err),
    }
}

/// Deletes a key with all its subkeys below `HKEY_CURRENT_USER`; a missing key is not an error.
pub(crate) fn delete_user_tree(path: &str) -> io::Result<()> {
    let path = WideString::new(path)?;
    // SAFETY: `path` is a `WideString`.
    match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, path.as_pcwstr()) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        err => check(err),
    }
}
