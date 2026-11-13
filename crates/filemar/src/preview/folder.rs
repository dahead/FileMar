//! The preview of a folder, read on the preview worker: its items, folders first, with a summary as the caption.
//! (Code, JSON, tables, ZIP contents and hex dumps come from the code preview plugin.)

use super::load::Loaded;
use crate::list::format;
use filemar_core::listing::{ATTR_DIRECTORY, ATTR_HIDDEN};
use filemar_platform::Platform;
use std::fmt::Write;
use std::path::Path;

/// Entries listed for a folder.
const MAX_ENTRIES: usize = 1000;

/// The folder's items, folders first, with a summary as the caption.
pub fn folder(platform: &dyn Platform, path: &Path) -> Loaded {
    let mut entries: Vec<(bool, String, u64)> = Vec::new();
    let (mut files, mut folders, mut bytes) = (0u64, 0u64, 0u64);
    let result = platform.dir_reader().read_dir(path, &mut |name, meta| {
        let dir = meta.attrs & ATTR_DIRECTORY != 0;
        if dir {
            folders += 1;
        } else {
            files += 1;
            bytes += meta.size;
        }
        if entries.len() < MAX_ENTRIES && meta.attrs & ATTR_HIDDEN == 0 {
            entries.push((dir, name.to_string_lossy().into_owned(), meta.size));
        }
    });
    if let Err(e) = result {
        return Loaded::Message(filemar_core::tf!("Cannot read the folder: {}", e));
    }
    if entries.is_empty() && files + folders == 0 {
        return Loaded::Message(filemar_core::i18n::t("This folder is empty.").into());
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| filemar_core::listing::sort::natural_cmp(&a.1, &b.1)));
    let mut out = String::new();
    let mut size = String::new();
    for (dir, name, len) in &entries {
        if *dir {
            let _ = writeln!(out, "{name}{}", std::path::MAIN_SEPARATOR);
        } else {
            format::size_human(*len, &mut size);
            let _ = writeln!(out, "{name}  ·  {size}");
        }
    }
    format::size_human(bytes, &mut size);
    let caption = filemar_core::tf!("{} folders, {} files ({})", folders, files, size);
    let truncated = files + folders > entries.len() as u64;
    Loaded::Text { doc: super::doc::listing(&out), truncated, caption: Some(caption) }
}
