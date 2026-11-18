//! Minimal registry access (current user, classes, the machine read only): read string values, list subkeys and value names, set/delete values.

use super::util::{from_wide_string, wide};
use std::io;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
    RRF_NOEXPAND, RRF_RT_REG_BINARY, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegDeleteKeyValueW,
    RegDeleteTreeW, RegEnumKeyExW, RegEnumValueW, RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW, RegSetKeyValueW,
};
use windows::core::{PCWSTR, PWSTR};

fn check(err: WIN32_ERROR) -> io::Result<()> {
    if err == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(err.0 as i32)) }
}

/// An open registry key, closed on drop.
pub struct Key(HKEY);

impl Key {
    pub fn open_user(path: &str) -> io::Result<Key> {
        let path = wide(path);
        let mut key = HKEY::default();
        check(unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()), None, KEY_READ, &mut key) })?;
        Ok(Key(key))
    }

    /// A key below `HKEY_LOCAL_MACHINE`, read only.
    pub fn open_machine(path: &str) -> io::Result<Key> {
        let path = wide(path);
        let mut key = HKEY::default();
        check(unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(path.as_ptr()), None, KEY_READ, &mut key) })?;
        Ok(Key(key))
    }

    /// A key below `HKEY_CLASSES_ROOT` (the user's and the machine's classes merged).
    pub fn open_classes(path: &str) -> io::Result<Key> {
        let path = wide(path);
        let mut key = HKEY::default();
        check(unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, PCWSTR(path.as_ptr()), None, KEY_READ, &mut key) })?;
        Ok(Key(key))
    }

    pub fn open_sub(&self, name: &str) -> io::Result<Key> {
        let name = wide(name);
        let mut key = HKEY::default();
        check(unsafe { RegOpenKeyExW(self.0, PCWSTR(name.as_ptr()), None, KEY_READ, &mut key) })?;
        Ok(Key(key))
    }

    /// A `REG_SZ` value, or a `REG_EXPAND_SZ` one with its `%VARIABLES%` expanded.
    pub fn string(&self, value: &str) -> Option<String> {
        get_string(self.0, value)
    }

    pub fn subkeys(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut buf = [0u16; 256];
        for index in 0.. {
            let mut len = buf.len() as u32;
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
    pub fn last_write(&self) -> Option<windows::Win32::Foundation::FILETIME> {
        let mut time = windows::Win32::Foundation::FILETIME::default();
        // SAFETY: only the last-write time is asked for.
        let err = unsafe {
            RegQueryInfoKeyW(self.0, None, None, None, None, None, None, None, None, None, None, Some(&mut time))
        };
        (err == ERROR_SUCCESS).then_some(time)
    }

    pub fn value_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut buf = vec![0u16; 32_768];
        for index in 0.. {
            let mut len = buf.len() as u32;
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
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

/// Reads both string types as stored (`RRF_NOEXPAND`: `RRF_RT_REG_EXPAND_SZ` is only valid with it) and
/// expands a `REG_EXPAND_SZ` itself, so the result does not depend on how `RegGetValueW` treats the type flags.
fn get_string(key: HKEY, value: &str) -> Option<String> {
    let value = wide(value);
    let mut bytes = 0u32;
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let name = PCWSTR(value.as_ptr());
    let mut kind = REG_VALUE_TYPE::default();
    check(unsafe { RegGetValueW(key, PCWSTR::null(), name, flags, None, None, Some(&mut bytes)) }).ok()?;
    let mut buf = vec![0u16; bytes as usize / 2 + 1];
    let ptr = buf.as_mut_ptr().cast();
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
pub fn user_binary(path: &str, value: &str) -> Option<Vec<u8>> {
    let key = Key::open_user(path).ok()?;
    let value = wide(value);
    let name = PCWSTR(value.as_ptr());
    let mut bytes = 0u32;
    let flags = RRF_RT_REG_BINARY;
    check(unsafe { RegGetValueW(key.0, PCWSTR::null(), name, flags, None, None, Some(&mut bytes)) }).ok()?;
    let mut buf = vec![0u8; bytes as usize];
    let ptr = buf.as_mut_ptr().cast();
    check(unsafe { RegGetValueW(key.0, PCWSTR::null(), name, flags, None, Some(ptr), Some(&mut bytes)) }).ok()?;
    buf.truncate(bytes as usize);
    Some(buf)
}

pub fn user_string(path: &str, value: &str) -> Option<String> {
    Key::open_user(path).ok()?.string(value)
}

/// A string value below `HKEY_CLASSES_ROOT`.
pub fn classes_string(path: &str, value: &str) -> Option<String> {
    Key::open_classes(path).ok()?.string(value)
}

/// Sets a `REG_SZ` value below `HKEY_CURRENT_USER` (the key is created if needed).
pub fn set_user_string(path: &str, value: &str, data: &str) -> io::Result<()> {
    let (path, value, data) = (wide(path), wide(value), wide(data));
    let bytes = (data.len() * 2) as u32;
    check(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(path.as_ptr()),
            PCWSTR(value.as_ptr()),
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            bytes,
        )
    })
}

/// Deletes a value below `HKEY_CURRENT_USER`; a missing value is not an error.
pub fn delete_user_value(path: &str, value: &str) -> io::Result<()> {
    let (path, value) = (wide(path), wide(value));
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()), PCWSTR(value.as_ptr())) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        err => check(err),
    }
}

/// Deletes a key with all its subkeys below `HKEY_CURRENT_USER`; a missing key is not an error.
pub fn delete_user_tree(path: &str) -> io::Result<()> {
    let path = wide(path);
    match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr())) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        err => check(err),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const TEST_KEY: &str = r"Software\filemar-test-registry";

    #[test]
    fn set_read_delete() {
        let name = format!("value-{}", std::process::id());
        set_user_string(TEST_KEY, &name, "Ärger \"C:\\x\"").unwrap();
        assert_eq!(user_string(TEST_KEY, &name).as_deref(), Some("Ärger \"C:\\x\""));
        assert!(Key::open_user(TEST_KEY).unwrap().value_names().contains(&name));
        delete_user_value(TEST_KEY, &name).unwrap();
        delete_user_value(TEST_KEY, &name).unwrap();
        assert_eq!(user_string(TEST_KEY, &name), None);
        assert!(!Key::open_user("Software").unwrap().subkeys().is_empty());
        remove_test_key(TEST_KEY);
    }

    /// `Key::string` promised `REG_EXPAND_SZ` values but asked `RegGetValueW` for `REG_SZ` only.
    #[test]
    fn expandable_strings_are_read_expanded() {
        let name = format!("expand-{}", std::process::id());
        let (path, value) = (wide(TEST_KEY), wide(&name));
        let data = wide(r"%SystemRoot%\filemar");
        let bytes = (data.len() * 2) as u32;
        let set = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                PCWSTR(value.as_ptr()),
                REG_EXPAND_SZ.0,
                Some(data.as_ptr().cast()),
                bytes,
            )
        };
        check(set).unwrap();
        let root = std::env::var("SystemRoot").unwrap();
        assert_eq!(user_string(TEST_KEY, &name), Some(format!(r"{root}\filemar")));
        remove_test_key(TEST_KEY);
    }

    /// Removes a key created by a test (`HKCU\<path>`).
    pub fn remove_test_key(path: &str) {
        let key = format!(r"HKCU\{path}");
        let _ = std::process::Command::new("reg").args(["delete", &key, "/f"]).output();
    }
}
