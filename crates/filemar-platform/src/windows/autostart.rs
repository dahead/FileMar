//! "Start with Windows": a value under `HKCU\...\CurrentVersion\Run` (no admin rights; listed in Task Manager under
//! "Startup apps", where the user can also disable it). The registry is the only source of truth.

use super::registry;
use crate::AUTOSTART_SWITCH;
use std::io;
use std::path::Path;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "filemar";

fn command(exe: &Path) -> String {
    format!("\"{}\" {AUTOSTART_SWITCH}", exe.display())
}

pub fn is_enabled() -> bool {
    is_enabled_in(RUN_KEY, VALUE_NAME)
}

pub fn set(exe: Option<&Path>) -> io::Result<()> {
    set_in(RUN_KEY, VALUE_NAME, exe)
}

fn is_enabled_in(key: &str, value: &str) -> bool {
    registry::user_string(key, value).is_some_and(|v| !v.is_empty())
}

fn set_in(key: &str, value: &str, exe: Option<&Path>) -> io::Result<()> {
    match exe {
        Some(exe) => registry::set_user_string(key, value, &command(exe)),
        None => registry::delete_user_value(key, value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enable_and_disable_in_a_test_key() {
        let key = r"Software\filemar-test-autostart";
        let value = format!("autostart-{}", std::process::id());
        let exe = Path::new(r"C:\Program Files\filemar\filemar.exe");
        set_in(key, &value, Some(exe)).unwrap();
        assert!(is_enabled_in(key, &value));
        assert_eq!(
            registry::user_string(key, &value).unwrap(),
            "\"C:\\Program Files\\filemar\\filemar.exe\" --autostart"
        );
        set_in(key, &value, None).unwrap();
        assert!(!is_enabled_in(key, &value));
        registry::tests::remove_test_key(key);
    }
}
