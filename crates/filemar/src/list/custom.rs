//! Running custom commands (`filemar_core::custom_commands`) on the list's selection or folder.

use super::FileList;
use super::receive::Async;

impl FileList {
    /// Number of selected files (not folders) – the ones "Copy hash" hashes.
    pub fn selected_files(&self) -> usize {
        self.sel.in_order(&self.view).filter(|&i| !self.listing.item(i as usize).is_dir()).count()
    }

    /// Computes the hashes of the selected files on a worker and copies them (one file: the hash alone; several:
    /// `hash  name` lines like `sha256sum`).
    pub fn copy_hashes(&mut self, algorithm: filemar_core::hash::HashAlgorithm) {
        let files: Vec<std::path::PathBuf> = self
            .sel
            .in_order(&self.view)
            .filter(|&i| !self.listing.item(i as usize).is_dir())
            .map(|i| self.item_path(i as usize))
            .collect();
        if files.is_empty() || self.is_read_only() {
            return;
        }
        self.message = Some((filemar_core::tf!("Calculating {} …", algorithm.name()), false));
        let send = self.sender();
        let _ = std::thread::Builder::new().name("copy-hash".into()).spawn(move || {
            let control = filemar_core::control::Control::new();
            let mut text = String::new();
            for path in &files {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                match filemar_core::hash::file_hash(path, algorithm, &control, &mut |_| {}) {
                    Ok(hex) if files.len() == 1 => text = hex,
                    Ok(hex) => text.push_str(&format!("{hex}  {name}\n")),
                    Err(e) => return send(Async::Error(filemar_core::tf!("Cannot read “{}”: {}", name, e))),
                }
            }
            let message = if files.len() == 1 {
                filemar_core::tf!("{} copied", algorithm.name())
            } else {
                filemar_core::tf!("{} of {} files copied", algorithm.name(), files.len())
            };
            send(Async::Copy(text, message));
        });
    }
}
