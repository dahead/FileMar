//! Stamps the build number into the program, embeds the icon and version info into the Windows program and lets
//! Windows load the system libraries filemar does not need at start only when they are first used.
//!
//! The build number is the number of commits up to the built one plus its short hash (`524 (d78f699)`), so every
//! build shows which source it comes from (Settings → About). It comes from `FILEMAR_BUILD` when set (the release
//! scripts build from a `git archive` export without `.git`), else from git; without either it stays empty.
//!
//! The application manifest comes from GPUI: `gpui_platform` always turns on gpui's `windows-manifest` feature on
//! Windows (PerMonitorV2 DPI awareness, common controls 6, asInvoker), and a second manifest of our own would be a
//! duplicate resource (CVT1100).

use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=../../assets/windows/filemar.ico");
    println!("cargo:rerun-if-env-changed=FILEMAR_BUILD");
    let (number, build) = match std::env::var("FILEMAR_BUILD") {
        Ok(given) => (given.split_whitespace().next().and_then(|n| n.parse().ok()), given),
        Err(_) => from_git(),
    };
    println!("cargo:rustc-env=FILEMAR_BUILD={build}");
    windows_resources(number);
    delay_load();
}

/// System libraries the Windows program loads on first use instead of before `main` (MSVC `/DELAYLOAD`): the
/// network, update signature, accessibility and similar ones; each one loaded at start costs time before the first
/// window. Only libraries whose functions filemar calls (no data imports) can be delay-loaded; the linker refuses
/// the others.
fn delay_load() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    const LIBRARIES: &[&str] = &[
        "comctl32.dll",
        "crypt32.dll",
        "icuuc.dll",
        "iphlpapi.dll",
        "mpr.dll",
        "netapi32.dll",
        "propsys.dll",
        "psapi.dll",
        "uiautomationcore.dll",
        "userenv.dll",
        "version.dll",
        "winhttp.dll",
        "winmm.dll",
        "wintrust.dll",
        "ws2_32.dll",
    ];
    for library in LIBRARIES {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{library}");
    }
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
}

/// (commit count, "count (hash)") of the checked-out commit; the build script runs again when it changes.
fn from_git() -> (Option<u64>, String) {
    // HEAD moves to another branch or commit, a branch moves on a commit, pull or reset (its file below refs/heads,
    // or packed-refs). Only paths that exist: a missing one would run this script, and build filemar, every time.
    for name in ["HEAD", "refs/heads", "packed-refs"] {
        if let Some(path) = git(&["rev-parse", "--path-format=absolute", "--git-path", name])
            && std::path::Path::new(&path).exists()
        {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    let count = git(&["rev-list", "--count", "HEAD"]).and_then(|c| c.parse::<u64>().ok());
    let hash = git(&["rev-parse", "--short=7", "HEAD"]);
    match (count, hash) {
        (Some(count), Some(hash)) => (Some(count), format!("{count} ({hash})")),
        _ => (None, String::new()),
    }
}

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok().filter(|o| o.status.success())?;
    let text = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// Icon and version info; the file version carries the build number as its fourth part (Explorer → Properties →
/// Details), the product version stays the release version (`deploy.ps1` reads it).
#[cfg(windows)]
fn windows_resources(number: Option<u64>) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let part = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) & 0xFFFF;
    let build = number.unwrap_or(0).min(0xFFFF);
    let packed = part("CARGO_PKG_VERSION_MAJOR") << 48
        | part("CARGO_PKG_VERSION_MINOR") << 32
        | part("CARGO_PKG_VERSION_PATCH") << 16
        | build;
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/windows/filemar.ico")
        .set("ProductName", "filemar")
        .set("FileDescription", "filemar file manager")
        .set("OriginalFilename", "filemar.exe")
        .set("FileVersion", &format!("{version}.{build}"))
        .set_version_info(winresource::VersionInfo::FILEVERSION, packed);
    res.compile().expect("compiling Windows resources (rc.exe from the Windows SDK)");
}

#[cfg(not(windows))]
fn windows_resources(_number: Option<u64>) {}
