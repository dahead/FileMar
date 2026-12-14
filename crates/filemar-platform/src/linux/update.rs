//! Updates on Linux: how filemar is installed, downloads through `curl` (or `wget`) – they follow the system's
//! proxy settings and certificate store, and keep a TLS stack with C code out of filemar.

use crate::types::Installation;
use filemar_core::update::{DownloadError, HttpsUrl, PackageKind, ProgramSwap};
use filemar_fs::control::Control;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// Folders owned by a package manager (or a sandbox): such installs are updated from there, never by filemar.
const MANAGED: [&str; 5] = ["/usr/", "/nix/", "/snap/", "/app/", "/gnu/"];

pub(super) fn installation() -> Option<Installation> {
    let exe = std::env::current_exe().ok()?;
    if let Some(image) = own_appimage(&exe) {
        return Some(Installation { exe: image, kind: PackageKind::AppImage, swap: ProgramSwap::Replace });
    }
    let managed = MANAGED.iter().any(|prefix| exe.starts_with(Path::new(prefix)));
    (!managed).then_some(Installation { exe, kind: PackageKind::Tarball, swap: ProgramSwap::Replace })
}

/// The AppImage file this process runs from, the file an update replaces. The AppImage runtime mounts (or extracts)
/// the image at `$APPDIR` and names the image file in `$APPIMAGE`; child processes inherit both variables, so they
/// count only when this program lies inside `$APPDIR`. Otherwise a filemar started from the terminal of another
/// AppImage application would take that application's file for its own and replace it on update.
fn own_appimage(exe: &Path) -> Option<PathBuf> {
    let dir = std::env::var_os("APPDIR").map(PathBuf::from).filter(|dir| dir.is_absolute())?;
    // `current_exe` is the resolved path (`/proc/self/exe`), so the folder is compared resolved as well.
    if !exe.starts_with(dir.canonicalize().ok()?) {
        return None;
    }
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|image| image.is_absolute() && image.is_file())
}

pub(super) fn download(url: &HttpsUrl, out: &mut dyn Write, control: &Control) -> Result<(), DownloadError> {
    let url = url.as_str();
    let agent = format!("filemar/{}", filemar_core::VERSION);
    let curl = Command::new("curl")
        // https only, also after a redirect (curl would follow one to http, ftp or a file otherwise).
        .args(["--proto", "=https", "--proto-redir", "=https"])
        .args(["--fail", "--location", "--silent", "--show-error", "--connect-timeout", "20"])
        // Give up when the transfer stalls for a minute (no overall limit: packages may be large).
        .args(["--speed-limit", "1", "--speed-time", "60", "--user-agent", &agent, "--", url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let child = match curl {
        Ok(child) => child,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Command::new("wget")
            .args(["--https-only", "--quiet", "--timeout=60", "--user-agent", &agent, "--output-document=-", "--", url])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| if e.kind() == io::ErrorKind::NotFound { DownloadError::NoTool } else { e.into() })?,
        Err(e) => return Err(e.into()),
    };
    copy_output(child, out, control)
}

fn copy_output(mut child: Child, out: &mut dyn Write, control: &Control) -> Result<(), DownloadError> {
    let mut stdout = child.stdout.take().ok_or(DownloadError::NoOutput)?;
    // Read stderr on its own thread, so a chatty tool cannot block on a full pipe.
    let mut stderr = child.stderr.take();
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(stderr) = stderr.as_mut() {
            let _ = stderr.read_to_string(&mut text);
        }
        text
    });
    let mut buf = vec![0u8; 1 << 16];
    let copied = loop {
        if control.is_cancelled() {
            let _ = child.kill();
            break Err(DownloadError::Cancelled);
        }
        match stdout.read(&mut buf) {
            Ok(0) => break Ok(()),
            Ok(n) => {
                if let Err(e) = out.write_all(&buf[..n]) {
                    let _ = child.kill();
                    break Err(e.into());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => break Err(e.into()),
        }
    };
    let status = child.wait()?;
    let errors = errors.join().unwrap_or_default();
    copied?;
    if status.success() {
        return Ok(());
    }
    let text = errors.trim();
    Err(match http_status(text) {
        Some(404) => DownloadError::NotFound,
        Some(status) => DownloadError::Http(status),
        None if text.is_empty() => DownloadError::ToolExited(status),
        None => DownloadError::ToolSaid(text.to_owned()),
    })
}

/// The HTTP error status a download program names in its message: curl's "returned error: 404" (with `--fail`),
/// wget's "ERROR 404: Not Found".
fn http_status(text: &str) -> Option<u16> {
    let (_, rest) = text.split_once("returned error: ").or_else(|| text.split_once("ERROR "))?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|status| (400..600).contains(status))
}
