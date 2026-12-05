//! Extracting archives as a job of the operations panel: the totals come first (from the archives' indexes), then
//! every archive is extracted with byte progress. The created top-level items are undone by moving them to the
//! trash.

use super::cache::open_cached;
use super::extract::{extract_here, extract_with};
use super::write::{Existing, ExtractResult};
use crate::control::Control;
use crate::path::ArchiveFormat;
use crate::transfer::{OpError, OpOutcome, Phase, Progress};
use crate::vfs::Files;
use std::io;
use std::path::{Path, PathBuf};

/// The bytes extracting all of `archive` writes.
pub(crate) fn extracted_size(archive: &Path, control: &Control) -> io::Result<u64> {
    let name = archive.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    if ArchiveFormat::from_name(&name) == Some(ArchiveFormat::SevenZ) {
        let reader = sevenz_rust2::ArchiveReader::new(std::fs::File::open(archive)?, sevenz_rust2::Password::empty())
            .map_err(io::Error::other)?;
        return Ok(reader.archive().files.iter().filter(|f| !f.is_directory()).map(|f| f.size()).sum());
    }
    let index = open_cached(archive, control)?;
    Ok(index.entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum())
}

/// Extracts every archive into `target`, or (`None`) each into a new folder next to it named after it.
pub fn extract_job(
    archives: &[PathBuf],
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
        progress.set_current(archive);
        total += extracted_size(archive, control).unwrap_or(0);
    }
    progress.set_totals(total, 0);
    progress.set_phase(Phase::Running);
    let mut outcome = OpOutcome::default();
    for archive in archives {
        if control.checkpoint().is_err() {
            break;
        }
        progress.set_current(archive);
        let result = match target {
            Some(target) => extract_with(archive, &[], target, Existing::Keep, control, progress, files),
            None => extract_here(archive, control, progress, files).map(|(_, result)| result),
        };
        match result {
            Ok(result) => {
                let cancelled = result.cancelled;
                add(&mut outcome, archive, result);
                if cancelled {
                    break;
                }
            }
            Err(_) if control.is_cancelled() => break,
            Err(e) => outcome.errors.push(OpError::at(archive, e.to_string())),
        }
    }
    outcome
}

fn add(outcome: &mut OpOutcome, archive: &Path, result: ExtractResult) {
    outcome.created.extend(result.created);
    for (path, message) in result.errors {
        outcome.errors.push(OpError::at(&archive.join(path.as_str()), message));
    }
    for path in result.skipped {
        let message = filemar_i18n::t("archive.not_extracted_exists_would");
        outcome.errors.push(OpError::at(&archive.join(path.as_str()), message));
    }
}
