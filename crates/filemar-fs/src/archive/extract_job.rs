//! Extracting archives as a job of the operations panel: the totals come first (from the archives' indexes), then
//! every archive is extracted with byte progress. The created top-level items are undone by moving them to the
//! trash.

use super::cache::open_cached;
use super::entry::ArchiveEntry;
use super::extract::{extract_here, extract_with};
use super::write::{Existing, ExtractResult};
use crate::control::Control;
use crate::path::{ArchiveFile, ArchiveFormat};
use crate::transfer::{OpCause, OpError, OpOutcome, Phase, Progress};
use crate::vfs::Files;
use std::io;
use std::path::Path;

/// The bytes extracting all of `archive` writes.
pub(crate) fn extracted_size(archive: &ArchiveFile, control: &Control) -> io::Result<u64> {
    let path = archive.path.as_path();
    match archive.format {
        ArchiveFormat::SevenZ => {
            let file = std::fs::File::open(path)?;
            let reader =
                sevenz_rust2::ArchiveReader::new(file, sevenz_rust2::Password::empty()).map_err(io::Error::other)?;
            Ok(reader.archive().files.iter().filter(|f| !f.is_directory()).map(|f| f.size()).sum())
        }
        ArchiveFormat::Folder(format) => {
            let index = open_cached(path, format, control)?;
            Ok(index.entries.iter().filter_map(ArchiveEntry::file_size).sum())
        }
    }
}

/// Extracts every archive into `target`, or (`None`) each into a new folder next to it named after it.
pub fn extract_job(
    archives: &[ArchiveFile],
    target: Option<&Path>,
    control: &Control,
    progress: &Progress,
    files: &dyn Files,
) -> OpOutcome {
    let mut total = 0;
    for archive in archives {
        if control.is_cancelled() {
            break;
        }
        progress.set_current(archive.path.as_path());
        total += extracted_size(archive, control).unwrap_or(0);
    }
    progress.set_totals(total, 0);
    progress.set_phase(Phase::Running);
    let mut outcome = OpOutcome::default();
    for archive in archives {
        if control.checkpoint().is_err() {
            break;
        }
        progress.set_current(archive.path.as_path());
        let result = match target {
            Some(target) => extract_with(archive, &[], target, Existing::Keep, control, progress, files),
            None => extract_here(archive, control, progress, files).map(|(_, result)| result),
        };
        match result {
            Ok(result) => {
                let cancelled = result.cancelled;
                add(&mut outcome, archive.path.as_path(), result);
                if cancelled {
                    break;
                }
            }
            Err(_) if control.is_cancelled() => break,
            Err(e) => outcome.errors.push(OpError::at(archive.path.as_path(), e)),
        }
    }
    outcome
}

fn add(outcome: &mut OpOutcome, archive: &Path, result: ExtractResult) {
    outcome.created.extend(result.created);
    for e in result.errors {
        outcome.errors.push(OpError::at(&archive.join(e.path.as_str()), e.error));
    }
    for path in result.skipped {
        outcome.errors.push(OpError::at(&archive.join(path.as_str()), OpCause::NotExtracted));
    }
}
