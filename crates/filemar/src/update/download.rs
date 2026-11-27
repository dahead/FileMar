//! Downloading an update next to the program (`<program>.download-<pid>`, so the final rename stays on one file
//! system), checking it against the manifest and taking the new program out (`<program>.new-<pid>`).

use super::fetch::Limited;
use super::{Inner, Phase};
use filemar_core::control::Control;
use filemar_core::i18n::t;
use filemar_core::tf;
use filemar_core::update::{self, Release};
use filemar_platform::Installation;
use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

/// The UI follows the progress at most this often.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

pub fn run(inner: &Inner, id: u64, release: Release, inst: Installation, control: Control) {
    // A cancelled download may still be running: wait until it has stopped and cleaned up its files.
    let _files = inner.files.lock().unwrap_or_else(|e| e.into_inner());
    let pid = std::process::id();
    let (download, new_exe) = (update::download_file(&inst.exe, pid), update::new_program(&inst.exe, pid));
    let result = fetch(inner, id, &release, &download, &control)
        .and_then(|()| update::prepare(&download, inst.kind, &release.package, &new_exe, &control));
    let _ = std::fs::remove_file(&download);
    let mut state = inner.lock();
    // A cancelled or replaced download leaves the state to the newer action.
    if state.download.as_ref().is_none_or(|(current, _)| *current != id) {
        drop(state);
        let _ = std::fs::remove_file(&new_exe);
        return;
    }
    state.download = None;
    state.phase = match result {
        Ok(()) => Phase::Ready { release, new_exe },
        Err(message) => Phase::Failed { message, release: Some(release) },
    };
    drop(state);
    inner.wake();
}

fn fetch(inner: &Inner, id: u64, release: &Release, download: &Path, control: &Control) -> Result<(), String> {
    let file = File::create(download).map_err(|e| {
        if e.kind() == io::ErrorKind::PermissionDenied || e.kind() == io::ErrorKind::ReadOnlyFilesystem {
            let folder = download.parent().unwrap_or(download);
            tf!("update.no_write_permission_program", folder.display())
        } else {
            e.to_string()
        }
    })?;
    let progress =
        Progress { file: BufWriter::with_capacity(1 << 16, file), inner, id, done: 0, shown: Instant::now() };
    // The manifest is signed and names the size: a server cannot send more than that.
    let mut out = Limited::new(progress, update::size_limit(release.package.size));
    let url = &release.package.url;
    let result = if update::is_web(url) {
        inner.platform.download(url, &mut out, control)
    } else {
        copy_file(Path::new(url), &mut out, control)
    };
    let result = result.and_then(|()| out.flush());
    match result {
        Ok(()) => Ok(()),
        Err(_) if control.is_cancelled() => Err(t("update.update_was_cancelled").to_owned()),
        Err(e) => Err(tf!("update.download_failed", e)),
    }
}

/// A package on a share.
fn copy_file(path: &Path, out: &mut dyn Write, control: &Control) -> io::Result<()> {
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; 1 << 16];
    loop {
        if control.is_cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, t("common.cancelled")));
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        out.write_all(&buf[..n])?;
    }
}

/// Writes the package and reports the bytes received.
struct Progress<'a> {
    file: BufWriter<File>,
    inner: &'a Inner,
    id: u64,
    done: u64,
    shown: Instant,
}

impl Write for Progress<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.file.write(buf)?;
        self.done += n as u64;
        if self.shown.elapsed() >= PROGRESS_INTERVAL {
            self.shown = Instant::now();
            let mut state = self.inner.lock();
            let current = state.download.as_ref().is_some_and(|(id, _)| *id == self.id);
            if let (true, Phase::Downloading { done, .. }) = (current, &mut state.phase) {
                *done = self.done;
            }
            drop(state);
            self.inner.wake();
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
