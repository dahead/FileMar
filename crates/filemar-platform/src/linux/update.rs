//! Updates on Linux: how filemar is installed, downloads through `curl` (or `wget`) – they follow the system's
//! proxy settings and certificate store, and keep a TLS stack with C code out of filemar.

use crate::Installation;
use filemar_core::control::Control;
use filemar_core::update::PackageKind;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// Folders owned by a package manager (or a sandbox): such installs are updated from there, never by filemar.
const MANAGED: [&str; 5] = ["/usr/", "/nix/", "/snap/", "/app/", "/gnu/"];

pub fn installation() -> Option<Installation> {
    // An AppImage runs from a mount; `$APPIMAGE` is the file to replace.
    if let Some(image) = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(Installation { exe: image, kind: PackageKind::AppImage });
    }
    let exe = std::env::current_exe().ok()?;
    let managed = MANAGED.iter().any(|prefix| exe.starts_with(Path::new(prefix)));
    (!managed).then_some(Installation { exe, kind: PackageKind::Tarball })
}

pub fn download(url: &str, out: &mut dyn Write, control: &Control) -> io::Result<()> {
    if !filemar_core::update::is_https(url) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, filemar_core::i18n::t("platform.https_only")));
    }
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
            .map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    io::Error::new(io::ErrorKind::NotFound, filemar_core::i18n::t("platform.no_curl_wget"))
                } else {
                    e
                }
            })?,
        Err(e) => return Err(e),
    };
    copy_output(child, out, control)
}

fn copy_output(mut child: Child, out: &mut dyn Write, control: &Control) -> io::Result<()> {
    let mut stdout = child.stdout.take().ok_or_else(|| io::Error::other("no output pipe"))?;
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
            break Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        match stdout.read(&mut buf) {
            Ok(0) => break Ok(()),
            Ok(n) => {
                if let Err(e) = out.write_all(&buf[..n]) {
                    let _ = child.kill();
                    break Err(e);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => break Err(e),
        }
    };
    let status = child.wait()?;
    let errors = errors.join().unwrap_or_default();
    copied?;
    if status.success() {
        Ok(())
    } else {
        let text = errors.trim();
        if text.is_empty() {
            let code = status.code().map_or_else(|| status.to_string(), |code| code.to_string());
            return Err(io::Error::other(filemar_core::tf!("platform.download_program_failed", code)));
        }
        Err(io::Error::other(text.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_is_downloaded() {
        for url in ["http://example.org/a", "file:///etc/passwd", "ftp://example.org/a", "/etc/passwd"] {
            let error = download(url, &mut Vec::new(), &Control::new()).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{url}");
        }
    }
}
