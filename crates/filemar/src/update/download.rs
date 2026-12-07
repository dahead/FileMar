//! Downloading an update next to the program (`<program>.download-<pid>`, so the final rename stays on one file
//! system), checking it against the manifest and taking the new program out (`<program>.new-<pid>`).

use super::UpdateFailure;
use super::fetch::Limited;
use super::inner::Inner;
use super::state::{DownloadId, Phase};
use filemar_core::update::{self, DownloadError, Release, UpdateError, UpdateFile, UpdateLocation};
use filemar_fs::control::Control;
use filemar_platform::Installation;
use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The UI follows the progress at most this often.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

pub(super) fn run(inner: &Inner, id: DownloadId, release: Release, inst: Installation, control: Control) {
    // A cancelled download may still be running: wait until it has stopped and cleaned up its files.
    let _files = inner.files();
    let pid = filemar_fs::ids::Pid::current();
    let (download, new_exe) = (UpdateFile::Download(pid).next_to(&inst.exe), UpdateFile::New(pid).next_to(&inst.exe));
    let result = fetch(inner, id, &release, &download, &control)
        .and_then(|()| update::prepare(&download, &release.package, &new_exe, &control));
    let _ = std::fs::remove_file(&download);
    let phase = match result {
        Ok(()) => Phase::Ready { release, new_exe: new_exe.clone() },
        Err(e) => Phase::Failed { failure: Arc::new(UpdateFailure::Update(e)), release: Some(release) },
    };
    // A cancelled or replaced download leaves the state to the newer action.
    if !inner.lock().finish_download(id, phase) {
        let _ = std::fs::remove_file(&new_exe);
        return;
    }
    inner.wake();
}

fn fetch(
    inner: &Inner,
    id: DownloadId,
    release: &Release,
    download: &Path,
    control: &Control,
) -> Result<(), UpdateError> {
    let file = File::create(download).map_err(|e| {
        if e.kind() == io::ErrorKind::PermissionDenied || e.kind() == io::ErrorKind::ReadOnlyFilesystem {
            UpdateError::NoWritePermission(download.parent().unwrap_or(download).to_path_buf())
        } else {
            UpdateError::Io(e)
        }
    })?;
    let progress =
        Progress { file: BufWriter::with_capacity(1 << 16, file), inner, id, done: 0, shown: Instant::now() };
    // The manifest is signed and names the size: a server cannot send more than that.
    let mut out = Limited::new(progress, release.package.download_limit());
    let result = match &release.location {
        UpdateLocation::Web(url) => filemar_platform::current().system().download(url, &mut out, control),
        UpdateLocation::File(path) => copy_file(path, &mut out, control).map_err(DownloadError::from),
    };
    let result = result.and_then(|()| Ok(out.flush()?));
    match result {
        Ok(()) => Ok(()),
        Err(_) if control.is_cancelled() => Err(UpdateError::Cancelled),
        Err(e) => Err(UpdateError::Download(e)),
    }
}

/// A package on a share.
fn copy_file(path: &Path, out: &mut dyn Write, control: &Control) -> io::Result<()> {
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; 1 << 16];
    loop {
        if control.is_cancelled() {
            return Err(filemar_fs::control::Cancelled.into());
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
    id: DownloadId,
    done: u64,
    shown: Instant,
}

impl Write for Progress<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.file.write(buf)?;
        self.done += n as u64;
        if self.shown.elapsed() >= PROGRESS_INTERVAL {
            self.shown = Instant::now();
            self.inner.lock().progress(self.id, self.done);
            self.inner.wake();
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
