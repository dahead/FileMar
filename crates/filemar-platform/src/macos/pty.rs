//! macOS' pseudo terminals and what its shells need: a program started from the Finder has neither the user's `PATH` nor
//! a locale, so the shells start as login shells, as in Terminal, and get a `LANG`.

use crate::types::Locale;
use crate::unix::pty::PtyPair;
use filemar_core::launch::ShellInfo;
use objc2::rc::autoreleasepool;
use objc2_foundation::NSLocale;
use rustix::fs::{Mode, OFlags};
use rustix::io::FdFlags;
use rustix::pty::OpenptFlags;
use std::io;
use std::path::Path;

/// Makes a shell read the user's login files (`.zprofile`), where Homebrew sets its `PATH`.
const LOGIN: &str = "-l";
/// What names a locale for programs in a terminal, the strongest first.
const LOCALE_VARIABLES: [&str; 3] = ["LC_ALL", "LC_CTYPE", "LANG"];
/// The locales macOS has for programs in a terminal, a folder each.
const LOCALES: &str = "/usr/share/locale";
/// For a language and region that have no locale together (`en_DE`).
const FALLBACK_LOCALE: &str = "en_US.UTF-8";

pub(super) fn open() -> io::Result<PtyPair> {
    let master = rustix::pty::openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
    // macOS cannot open it closed-on-exec, so it is marked right after.
    rustix::io::fcntl_setfd(&master, FdFlags::CLOEXEC)?;
    rustix::pty::grantpt(&master)?;
    rustix::pty::unlockpt(&master)?;
    let name = rustix::pty::ptsname(&master, Vec::new())?;
    let slave = rustix::fs::open(name.as_c_str(), OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC, Mode::empty())?;
    Ok(PtyPair { master, slave })
}

/// The installed shells, each as a login shell.
pub(super) fn shells() -> Vec<ShellInfo> {
    let login = |shell| ShellInfo { args: vec![LOGIN.to_owned()], ..shell };
    crate::unix::pty::shells().into_iter().map(login).collect()
}

/// The locale of the user's language and region, when filemar's environment names none; without one, programs in a
/// shell take everything but ASCII apart into single bytes.
pub(super) fn missing_locale() -> Option<Locale> {
    if LOCALE_VARIABLES.iter().any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty())) {
        return None;
    }
    let own = autoreleasepool(|_| format!("{}.UTF-8", NSLocale::currentLocale().localeIdentifier()));
    Locale::new(if Path::new(LOCALES).join(&own).is_dir() { own } else { FALLBACK_LOCALE.to_owned() })
}
