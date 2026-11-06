//! The UI font: memory-mapped from the system font file, so even a 57 MB font collection costs nothing at start –
//! only the pages egui actually reads are loaded. egui's built-in fonts stay behind it as fallback (symbols, emoji).

use filemar_core::machine::FontFace;
use std::sync::Arc;

/// Font definitions with `face` as the first proportional font; `None` if the file cannot be mapped.
pub fn definitions(face: &FontFace) -> Option<egui::FontDefinitions> {
    let file = std::fs::File::open(&face.path).ok()?;
    // SAFETY: the mapping is read-only. Package managers replace font files by writing a new file and renaming it,
    // so the mapped inode stays unchanged while filemar runs.
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("ui".into(), Arc::new(egui::FontData::from_blob(Arc::new(map), face.index)));
    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "ui".into());
    Some(fonts)
}
