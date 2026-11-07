//! Updates on Linux: how filemar is installed, downloads through `curl` (or `wget`) – they follow the system's
//! proxy settings and certificate store, and keep a TLS stack with C code out of filemar – and the memory use for
//! the self-test.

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
    let agent = format!("filemar/{}", filemar_core::VERSION);
    let curl = Command::new("curl")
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
            .args(["--quiet", "--timeout=60", "--user-agent", &agent, "--output-document=-", "--", url])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    io::Error::new(io::ErrorKind::NotFound, "neither curl nor wget is installed")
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
        Err(io::Error::other(if text.is_empty() { format!("download failed ({status})") } else { text.to_owned() }))
    }
}

/// Resident set size and its peak in bytes (`/proc/self/status`).
pub fn memory_usage() -> Option<(u64, u64)> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    Some((status_field(&status, "VmRSS:")?, status_field(&status, "VmHWM:")?))
}

/// Resident anonymous memory in bytes (`RssAnon` of `/proc/self/status`: heap, stacks, private mappings).
pub fn private_memory() -> Option<u64> {
    status_field(&std::fs::read_to_string("/proc/self/status").ok()?, "RssAnon:")
}

/// A "Name:   1234 kB" field of `/proc/self/status` in bytes.
fn status_field(status: &str, name: &str) -> Option<u64> {
    let line = status.lines().find(|l| l.starts_with(name))?;
    let kib: u64 = line[name.len()..].trim().trim_end_matches("kB").trim().parse().ok()?;
    Some(kib * 1024)
}
