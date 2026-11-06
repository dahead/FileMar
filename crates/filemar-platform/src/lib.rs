//! Platform layer. All operating-system-specific code lives in `windows/` and `linux/` behind the
//! [`Platform`] trait; the rest of the code base has no `#[cfg(target_os)]`.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

/// Operating-system services used by the app. Grows with phase 3 (icons, trash, clipboard, ...).
pub trait Platform: Send + Sync {
    /// Short name of the platform, e.g. for logs and the about dialog.
    fn name(&self) -> &'static str;
}

/// The implementation for the platform filemar was built for.
pub fn current() -> &'static dyn Platform {
    #[cfg(windows)]
    return &windows::WindowsPlatform;
    #[cfg(target_os = "linux")]
    return &linux::LinuxPlatform;
}
