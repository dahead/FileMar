//! Results of "Compare files" (fs's `compare`): each lives in memory with its job (the operation, then its
//! record in the jobs view) and is found by the job's id, also from worker threads (the list's loader reads a
//! compare view `::Compare:<id>` from it). The registry holds weak references only: a result goes when its job
//! record goes and no open compare view keeps it. Also the result's texts: the one-line summary of the card and
//! the bar, and the plain text of Copy and "Export as .txt…".

use filemar_fs::compare::{CompareResult, Pairing};
use filemar_fs::listing::ItemVec;
use filemar_fs::transfer::JobId;
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// A comparison's result, set once when its job ends.
pub(crate) type SharedResult = Arc<OnceLock<CompareResult>>;

/// A result as a compare view shows it now (fs's `compare::current_presence`): `origin[i]` is the index in the job's
/// result of item `i`, which is file `i` of `result`.
#[derive(Debug, Default)]
pub(crate) struct Shown {
    pub(crate) result: CompareResult,
    pub(crate) origin: ItemVec<u32>,
}

/// A static, not a GPUI global: the list loader reads compare views from it on its worker thread, and the tab records
/// (restored without a context) find their results in it. Bounded by the living comparisons: every [`register`]
/// drops the entries whose result is gone.
static REGISTRY: Mutex<Vec<(JobId, Weak<OnceLock<CompareResult>>)>> = Mutex::new(Vec::new());

/// Makes the result of job `id` findable.
pub(crate) fn register(id: JobId, result: &SharedResult) {
    let mut registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    registry.retain(|(_, weak)| weak.strong_count() > 0);
    registry.push((id, Arc::downgrade(result)));
}

/// The result of job `id` while its job (or a view of it) still keeps it.
pub(crate) fn get(id: JobId) -> Option<SharedResult> {
    let registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    registry.iter().find(|(of, _)| *of == id).and_then(|(_, weak)| weak.upgrade())
}

/// "Identical", "Different from byte 1,235", "12 files: 2 duplicate groups (5 files), 7 unique".
pub(crate) fn summary(result: &CompareResult) -> String {
    match result.pairing {
        Some(Pairing::Identical) => return t("compare.identical").to_owned(),
        Some(Pairing::DifferentSizes) => return t("compare.different_sizes").to_owned(),
        // Byte offsets count from 1 for people.
        Some(Pairing::DifferentAt(at)) => return tf!("compare.different_from_byte", number(at + 1)),
        None => {}
    }
    let files = tn!("compare.n_files", result.compared);
    let groups = tn!("compare.n_duplicate_groups", result.groups.len(), result.groups.len(), result.duplicate_files());
    let unique = tn!("compare.n_unique", result.unique_count);
    tf!("compare.summary", files, groups, unique)
}

/// The result as plain text: the summary, then each duplicate group (its hash, count and size) with its files'
/// paths, the unique files and the files that could not be read; `checksums` adds a computed checksum per file
/// (algorithm name, value by file index).
pub(crate) fn export_text(result: &CompareResult, checksums: Option<(&str, &[Option<String>])>) -> String {
    let mut out = summary(result);
    out.push('\n');
    let line = |out: &mut String, i: u32| {
        out.push_str(&result.files[i as usize].path.to_string_lossy());
        if let Some((name, values)) = checksums
            && let Some(Some(value)) = values.get(i as usize)
        {
            out.push_str(&format!("  {name} {value}"));
        }
        out.push('\n');
    };
    for group in &result.groups {
        out.push('\n');
        out.push_str(&group_title(&group.hash, group.files.len(), group.size));
        out.push('\n');
        for &i in &group.files {
            line(&mut out, i);
        }
    }
    if !result.unique.is_empty() {
        out.push('\n');
        out.push_str(&tn!("compare.n_unique", result.unique.len()));
        out.push('\n');
        for &i in &result.unique {
            line(&mut out, i);
        }
    }
    for e in &result.errors {
        out.push_str(&format!("\n{}: {}", e.path.display(), e.message));
    }
    out
}

/// A duplicate group's header: "BLAKE3 1f3a… · 3 files · 12.5 MB".
pub(crate) fn group_title(hash: &[u8; 32], files: usize, size: u64) -> String {
    let mut bytes = String::new();
    filemar_ui_base::format::size_human(size, &mut bytes);
    tf!("compare.group_title", filemar_fs::usage::to_hex(hash), tn!("compare.n_files", files), bytes)
}

fn number(n: u64) -> String {
    let mut out = String::new();
    filemar_ui_base::format::thousands(n, &mut out);
    out
}
