//! The calendar's walk below a folder on a worker: every file counted by its local days, kept in the table up to
//! [`KEEP`] files. Folders of other file systems are not entered (as in Disk usage); unreadable folders count as
//! empty. Running totals arrive about five times a second.

use super::days::Day;
use super::table::{Builder, DateKind, Table, dates_of_meta};
use filemar_fs::control::{Cancelled, Control};
use filemar_fs::listing::DirReader;
use filemar_fs::listing::{ATTR_DIRECTORY, ATTR_REPARSE};
use filemar_fs::usage::ScanProgress;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Files kept in the table at most (about 80 MB); past it the days are still counted.
pub(super) const KEEP: usize = 1_000_000;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);

/// What a walk does with each file it finds.
enum Mode {
    /// Counts every file, keeps up to [`KEEP`].
    All,
    /// Keeps only the files whose date of this kind lies in the range (Unix seconds), counts nothing.
    Range(DateKind, i64, i64),
}

/// Reads every file below `root`; `progress` gets running totals about five times a second.
pub(crate) fn scan(
    root: &Path,
    reader: &dyn DirReader,
    control: &Control,
    progress: &mut dyn FnMut(ScanProgress),
) -> Result<Table, Cancelled> {
    walk(root, reader, control, Mode::All, progress)
}

/// Reads only the files below `root` whose date of `kind` lies on the days `from..=to` (for a table that could not
/// keep every file).
pub(crate) fn scan_range(
    root: &Path,
    reader: &dyn DirReader,
    control: &Control,
    kind: DateKind,
    (from, to): (Day, Day),
) -> Result<Table, Cancelled> {
    let range = Mode::Range(kind, super::days::start(from), super::days::start(to + 1));
    walk(root, reader, control, range, &mut |_| {})
}

fn walk(
    root: &Path,
    reader: &dyn DirReader,
    control: &Control,
    mode: Mode,
    progress: &mut dyn FnMut(ScanProgress),
) -> Result<Table, Cancelled> {
    let keep = if matches!(mode, Mode::All) { KEEP } else { usize::MAX };
    let mut b = Builder::new(root.to_path_buf(), keep);
    let volumes = reader.volumes(root);
    let mut stack: Vec<(u32, PathBuf)> = vec![(0, root.to_path_buf())];
    let mut totals = ScanProgress::default();
    let mut last = Instant::now();
    let mut folders: Vec<OsString> = Vec::new();
    while let Some((index, dir)) = stack.pop() {
        control.checkpoint()?;
        folders.clear();
        let _ = reader.read_dir(&dir, &mut |name, meta| {
            if meta.attrs & ATTR_DIRECTORY != 0 {
                totals.folders += 1;
                // Links only where the platform enters them (cloud folders), never another file system.
                let plain = meta.attrs & ATTR_REPARSE == 0 && volumes.mount_points.is_empty();
                if plain || volumes.enters(reader, &dir.join(name), meta.attrs) {
                    folders.push(name.to_owned());
                }
                return;
            }
            let size = if volumes.no_sizes { 0 } else { meta.size };
            totals.files += 1;
            totals.bytes += size;
            let dates = dates_of_meta(&meta);
            match mode {
                Mode::All => b.file(index, name, size, dates),
                Mode::Range(kind, from, to) => {
                    if (from..to).contains(&dates[kind.index()]) {
                        b.keep_file(index, name, size, dates);
                    }
                }
            }
        });
        for name in folders.drain(..) {
            let path = dir.join(&name);
            let child = b.folder(index, &name);
            stack.push((child, path));
        }
        if last.elapsed() >= PROGRESS_INTERVAL {
            progress(totals);
            last = Instant::now();
        }
    }
    Ok(b.finish())
}
