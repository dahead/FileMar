//! The calendar's walk below a folder on a worker: every file counted by its local days, kept in the table up to
//! [`KEEP`] files. Folders of other file systems are not entered (as in Disk usage); unreadable folders count as
//! empty. Running totals arrive about five times a second.

use super::table::{Builder, Dates, FolderId, Table};
use filemar_fs::control::{Cancelled, Control};
use filemar_fs::day::{DayRange, DaySpan};
use filemar_fs::listing::{Attr, DateKind, DirReader};
use filemar_fs::path::LocalPath;
use filemar_fs::usage::ScanProgress;
use std::ffi::OsString;
use std::time::{Duration, Instant};

/// Files kept in the table at most (about 80 MB); past it the days are still counted.
pub(super) const KEEP: usize = 1_000_000;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);

/// What a walk does with each file it finds.
enum Mode {
    /// Counts every file, keeps up to [`KEEP`].
    All,
    /// Keeps only the files whose date of `kind` lies in `span`, counts nothing.
    Range { kind: DateKind, span: DaySpan },
}

/// A folder the walk has found and not read yet.
struct Pending {
    folder: FolderId,
    path: LocalPath,
}

/// Reads every file below `root`; `progress` gets running totals about five times a second.
pub(crate) fn scan(
    root: &LocalPath,
    reader: &dyn DirReader,
    control: &Control,
    progress: &mut dyn FnMut(ScanProgress),
) -> Result<Table, Cancelled> {
    walk(root, reader, control, Mode::All, progress)
}

/// Reads only the files below `root` whose date of `kind` lies on `days` (for a table that could not keep every
/// file).
pub(crate) fn scan_range(
    root: &LocalPath,
    reader: &dyn DirReader,
    control: &Control,
    kind: DateKind,
    days: DayRange,
) -> Result<Table, Cancelled> {
    let range = Mode::Range { kind, span: days.times() };
    walk(root, reader, control, range, &mut |_| {})
}

fn walk(
    root: &LocalPath,
    reader: &dyn DirReader,
    control: &Control,
    mode: Mode,
    progress: &mut dyn FnMut(ScanProgress),
) -> Result<Table, Cancelled> {
    let keep = if matches!(mode, Mode::All) { KEEP } else { usize::MAX };
    let mut b = Builder::new(root.to_path_buf(), keep);
    let volumes = reader.volumes(root);
    let mut stack = vec![Pending { folder: FolderId::ROOT, path: root.clone() }];
    let mut totals = ScanProgress::default();
    let mut last = Instant::now();
    let mut folders: Vec<OsString> = Vec::new();
    while let Some(Pending { folder: index, path: dir }) = stack.pop() {
        control.checkpoint()?;
        folders.clear();
        let _ = reader.read_dir(&dir, &mut |name, meta| {
            if meta.kind.is_folder() {
                totals.folders += 1;
                // Links only where the platform enters them (cloud folders), never another file system.
                let plain = !meta.attrs.has(Attr::Reparse) && volumes.mount_points.is_empty();
                if plain || volumes.enters(reader, &dir.join(name), meta.attrs) {
                    folders.push(name.to_owned());
                }
                return;
            }
            let size = if volumes.no_sizes { 0 } else { meta.size };
            totals.files += 1;
            totals.bytes += size;
            let dates = Dates::of_meta(&meta);
            match mode {
                Mode::All => b.file(index, name, size, dates),
                Mode::Range { kind, span } => {
                    if span.contains(dates.get(kind)) {
                        b.keep_file(index, name, size, dates);
                    }
                }
            }
        });
        for name in folders.drain(..) {
            stack.push(Pending { folder: b.folder(index, &name), path: dir.join(&name) });
        }
        if last.elapsed() >= PROGRESS_INTERVAL {
            progress(totals);
            last = Instant::now();
        }
    }
    Ok(b.finish())
}
