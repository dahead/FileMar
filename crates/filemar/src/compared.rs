//! Results of "Compare files" (fs's `compare`): each lives in memory with its job (the operation, then its
//! record in the jobs view) and is found by the job's id, also from worker threads (the list's loader reads a
//! compare view `::Compare:<id>` from it). The registry holds weak references only: a result goes when its job
//! record goes and no open compare view keeps it. Also the result's texts: the one-line summary of the card and
//! the bar, and the plain text of Copy and "Export as .txt…", with the [`Checksum`]s computed for the files.

use filemar_fs::compare::{CompareFile, CompareResult, ContentHash, FileIx, Pairing};
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_fs::transfer::{IoFailure, JobId};
use filemar_fs::usage::{Digest, HashAlgorithm};
use filemar_i18n::t;
use filemar_i18n::{tf, tn};
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// A comparison's result, set once when its job ends.
pub(crate) type SharedResult = Arc<OnceLock<CompareResult>>;

/// A result as a compare view shows it now (fs's `compare::current_presence`), and which item of the view each of its
/// files is: the view lists one item per file, in the order of [`Shown::files`]. Only this type converts between
/// the result's files and the view's items.
#[derive(Debug, Default)]
pub(crate) struct Shown {
    result: CompareResult,
    /// Per item, the index its file has in the job's result.
    origin: ItemVec<FileIx>,
}

/// One file of a [`Shown`] result.
pub(crate) struct ShownFile<'a> {
    pub(crate) file: &'a CompareFile,
    /// Its index in the job's result (what was computed for the job's files is kept by it).
    pub(crate) origin: FileIx,
}

impl Shown {
    /// `result` as it stands now, with the index in the job's result of each of its files.
    pub(crate) fn new(result: CompareResult, origin: Vec<FileIx>) -> Shown {
        debug_assert_eq!(result.files.len(), origin.len());
        Shown { result, origin: ItemVec::from_vec(origin) }
    }

    pub(crate) fn result(&self) -> &CompareResult {
        &self.result
    }

    /// The files in the order of the view's items: the view lists exactly these, one item each.
    pub(crate) fn files(&self) -> impl Iterator<Item = ShownFile<'_>> {
        self.result.files.iter().zip(self.origin.iter()).map(|(file, &origin)| ShownFile { file, origin })
    }

    /// The view's item of file `f` of the result.
    pub(crate) fn item_of(&self, f: FileIx) -> ItemIx {
        ItemIx::from_usize(f.as_usize())
    }

    /// The index in the job's result of the file item `i` shows.
    pub(crate) fn origin_of(&self, i: ItemIx) -> Option<FileIx> {
        self.origin.get(i).copied()
    }
}

/// A checksum computed on demand for a compared file: its value, or why the file could not be hashed.
#[derive(Clone, Debug)]
pub(crate) enum Checksum {
    Value(Digest),
    Failed(IoFailure),
}

impl std::fmt::Display for Checksum {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Checksum::Value(digest) => digest.fmt(f),
            Checksum::Failed(e) => f.write_str(&tf!("compare.checksum_failed", e)),
        }
    }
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
    match result.pairing() {
        Some(Pairing::Identical) => return t("compare.identical").to_owned(),
        Some(Pairing::DifferentSizes) => return t("compare.different_sizes").to_owned(),
        // Byte offsets count from 1 for people.
        Some(Pairing::DifferentAt(at)) => return tf!("compare.different_from_byte", number(at + 1)),
        None => {}
    }
    let files = tn!("compare.n_files", result.compared);
    let groups = tn!("compare.n_duplicate_groups", result.groups.len(), result.groups.len(), result.duplicate_files());
    let unique = tn!("compare.n_unique", result.unique_count());
    tf!("compare.summary", files, groups, unique)
}

/// The result as plain text: the summary, then each duplicate group (its hash, count and size) with its files'
/// paths, the unique files and the files that could not be read; `checksums` adds a computed checksum per file
/// (their algorithm, the checksums by file index).
pub(crate) fn export_text(result: &CompareResult, checksums: Option<(HashAlgorithm, &[Option<Checksum>])>) -> String {
    let mut out = summary(result);
    out.push('\n');
    let line = |out: &mut String, i: FileIx| {
        out.push_str(&result.file(i).path.to_string_lossy());
        if let Some((algorithm, values)) = checksums
            && let Some(Some(value)) = values.get(i.as_usize())
        {
            out.push_str(&format!("  {} {value}", algorithm.name()));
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
    if !result.unique().is_empty() {
        out.push('\n');
        out.push_str(&tn!("compare.n_unique", result.unique().len()));
        out.push('\n');
        for &i in result.unique() {
            line(&mut out, i);
        }
    }
    for e in &result.errors {
        out.push_str(&format!("\n{e}"));
    }
    out
}

/// A duplicate group's header: "BLAKE3 1f3a… · 3 files · 12.5 MB".
pub(crate) fn group_title(hash: &ContentHash, files: usize, size: u64) -> String {
    let mut bytes = String::new();
    filemar_ui_base::format::size_human(size, &mut bytes);
    tf!("compare.group_title", hash, tn!("compare.n_files", files), bytes)
}

fn number(n: u64) -> String {
    let mut out = String::new();
    filemar_ui_base::format::thousands(n, &mut out);
    out
}
