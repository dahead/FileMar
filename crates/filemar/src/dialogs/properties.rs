//! Properties dialog (Alt+Enter): type, location, size (folders counted on a worker), dates and attributes of the
//! selected items; for a single file the hash on click (algorithm from the settings), with a field to compare it
//! against a pasted hash.

use crate::list::format;
use crate::theme::{Palette, metrics as m};
use egui::{RichText, Ui};
use filemar_core::control::Control;
use filemar_core::folder_sizes::{self, FolderSize};
use filemar_core::i18n::t;
use filemar_core::listing::{ATTR_HIDDEN, ATTR_READONLY, ATTR_REPARSE, ItemMeta};
use filemar_platform::Platform;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

enum Msg {
    Meta(Vec<Option<ItemMeta>>),
    /// Running or final totals of the selected folders' contents.
    Contents(FolderSize, bool),
    Hash(Result<String, String>),
    /// Owner, permissions, version and signature of a single item.
    Details(filemar_platform::FileDetails),
    /// The permission bits were changed (new bits) or could not be.
    Mode(Result<u32, String>),
}

enum Hash {
    Idle,
    Running(Arc<AtomicU64>, Control),
    Done(String),
    Failed(String),
}

pub struct Properties {
    platform: &'static dyn Platform,
    paths: Vec<PathBuf>,
    details: Option<filemar_platform::FileDetails>,
    mode_error: Option<String>,
    metas: Option<Vec<Option<ItemMeta>>>,
    contents: Option<(FolderSize, bool)>,
    hash: Hash,
    compare: String,
    control: Control,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    /// Type names per item, looked up by the window (icon cache).
    pub type_names: Vec<String>,
    /// Algorithm of the hash on click (setting).
    pub hash_algorithm: filemar_core::hash::HashAlgorithm,
}

impl Drop for Properties {
    fn drop(&mut self) {
        self.control.cancel();
        if let Hash::Running(_, control) = &self.hash {
            control.cancel();
        }
    }
}

impl Properties {
    pub fn open(platform: &'static dyn Platform, paths: Vec<PathBuf>, ctx: &egui::Context) -> Self {
        let (tx, rx) = channel();
        let control = Control::new();
        let (worker_tx, worker_paths, worker_control, worker_ctx) =
            (tx.clone(), paths.clone(), control.clone(), ctx.clone());
        let _ = std::thread::Builder::new().name("properties".into()).spawn(move || {
            let reader = platform.dir_reader();
            let mut metas = Vec::with_capacity(worker_paths.len());
            for path in &worker_paths {
                let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
                    metas.push(None);
                    continue;
                };
                let mut meta = None;
                reader.stat_names(dir, &[OsString::from(name)], &mut |_, m| meta = m);
                metas.push(meta);
            }
            let dirs: Vec<PathBuf> = worker_paths
                .iter()
                .zip(&metas)
                .filter(|(_, m)| m.is_some_and(|m| m.attrs & filemar_core::listing::ATTR_DIRECTORY != 0))
                .map(|(p, _)| p.clone())
                .collect();
            let _ = worker_tx.send(Msg::Meta(metas));
            worker_ctx.request_repaint();
            if let [one] = &worker_paths[..] {
                let _ = worker_tx.send(Msg::Details(platform.file_details(one)));
                worker_ctx.request_repaint();
            }
            if dirs.is_empty() {
                return;
            }
            let mut total = FolderSize::default();
            for dir in dirs {
                let base = total;
                let result = folder_sizes::compute(&dir, reader.as_ref(), &worker_control, &mut |s| {
                    let running = add(base, s);
                    let _ = worker_tx.send(Msg::Contents(running, false));
                    worker_ctx.request_repaint();
                });
                let Ok(size) = result else { return };
                total = add(base, size);
            }
            let _ = worker_tx.send(Msg::Contents(total, true));
            worker_ctx.request_repaint();
        });
        Self {
            platform,
            paths,
            details: None,
            mode_error: None,
            metas: None,
            contents: None,
            hash: Hash::Idle,
            hash_algorithm: Default::default(),
            compare: String::new(),
            control,
            tx,
            rx,
            type_names: Vec::new(),
        }
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Meta(metas) => self.metas = Some(metas),
                Msg::Contents(size, done) => self.contents = Some((size, done)),
                Msg::Hash(Ok(hex)) => self.hash = Hash::Done(hex),
                Msg::Hash(Err(e)) if e.is_empty() => self.hash = Hash::Idle,
                Msg::Hash(Err(e)) => self.hash = Hash::Failed(e),
                Msg::Details(details) => self.details = Some(details),
                Msg::Mode(Ok(mode)) => {
                    self.mode_error = None;
                    if let Some(d) = &mut self.details {
                        d.mode = Some(mode);
                    }
                }
                Msg::Mode(Err(e)) => self.mode_error = Some(e),
            }
        }
    }

    /// Changes the permission bits on a worker (the check boxes follow when it is done).
    fn set_mode(&mut self, ctx: &egui::Context, mode: u32) {
        let (platform, tx, path, ctx) = (self.platform, self.tx.clone(), self.paths[0].clone(), ctx.clone());
        let _ = std::thread::Builder::new().name("chmod".into()).spawn(move || {
            let result = platform
                .set_permissions(&path, mode)
                .map(|()| mode)
                .map_err(|e| filemar_core::tf!("Cannot change the permissions: {}", e));
            let _ = tx.send(Msg::Mode(result));
            ctx.request_repaint();
        });
    }

    fn start_hash(&mut self, ctx: &egui::Context) {
        let progress = Arc::new(AtomicU64::new(0));
        let control = Control::new();
        self.hash = Hash::Running(progress.clone(), control.clone());
        let (tx, path, ctx) = (self.tx.clone(), self.paths[0].clone(), ctx.clone());
        let algorithm = self.hash_algorithm;
        let _ = std::thread::Builder::new().name("file-hash".into()).spawn(move || {
            let result = filemar_core::hash::file_hash(&path, algorithm, &control, &mut |done| {
                progress.store(done, Ordering::Relaxed);
            })
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::Interrupted {
                    String::new()
                } else {
                    filemar_core::tf!("Cannot read the file: {}", e)
                }
            });
            let _ = tx.send(Msg::Hash(result));
            ctx.request_repaint();
        });
    }

    /// Draws the dialog contents; returns true when it should close.
    pub fn ui(&mut self, ui: &mut Ui, p: &Palette) -> bool {
        self.poll();
        ui.set_width(m::PROPERTIES_WIDTH);
        let title = match &self.paths[..] {
            [one] => one.file_name().map_or_else(|| one.to_string_lossy(), |n| n.to_string_lossy()).into_owned(),
            many => filemar_core::tf!("{} items", many.len()),
        };
        ui.add(egui::Label::new(RichText::new(title).size(m::FONT_HEADING).strong()).truncate());
        ui.add_space(10.0);
        let mut buf = String::new();
        egui::Grid::new("props").num_columns(2).min_col_width(m::PROPERTIES_LABEL_WIDTH).spacing([16.0, 6.0]).show(
            ui,
            |ui| {
                let row = |ui: &mut Ui, label: &str, value: &str| {
                    ui.label(RichText::new(label).color(p.text_secondary));
                    ui.add(egui::Label::new(value).selectable(true).truncate());
                    ui.end_row();
                };
                if let [_] = &self.paths[..]
                    && let Some(name) = self.type_names.first()
                {
                    row(ui, t("Type"), name);
                }
                let location = self.paths[0].parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                row(ui, t("Location"), &location);
                let Some(metas) = &self.metas else {
                    row(ui, t("Size"), "…");
                    return;
                };
                let files: u64 = metas
                    .iter()
                    .flatten()
                    .filter(|m| m.attrs & filemar_core::listing::ATTR_DIRECTORY == 0)
                    .map(|m| m.size)
                    .sum();
                let (mut bytes, mut nfiles, mut nfolders) = (files, 0u64, 0u64);
                for m in metas.iter().flatten() {
                    if m.attrs & filemar_core::listing::ATTR_DIRECTORY != 0 {
                        nfolders += 1;
                    } else {
                        nfiles += 1;
                    }
                }
                let mut computing = false;
                if let Some((size, done)) = self.contents {
                    bytes += size.bytes;
                    nfiles += size.files;
                    nfolders += size.folders;
                    computing = !done;
                } else if nfolders > 0 {
                    computing = true;
                }
                size_text(bytes, &mut buf);
                if computing {
                    buf.push_str(t("  (counting …)"));
                }
                row(ui, t("Size"), &buf);
                if nfolders > 0 || self.paths.len() > 1 {
                    let mut contains = String::new();
                    format::thousands(nfiles, &mut contains);
                    contains.push_str(if nfiles == 1 { t(" file, ") } else { t(" files, ") });
                    format::thousands(nfolders, &mut contains);
                    contains.push_str(if nfolders == 1 { t(" folder") } else { t(" folders") });
                    row(ui, t("Contains"), &contains);
                }
                if let [Some(meta)] = &metas[..] {
                    format::date(meta.created, &mut buf);
                    if !buf.is_empty() {
                        row(ui, t("Created"), &buf);
                    }
                    format::date(meta.modified, &mut buf);
                    row(ui, t("Modified"), &buf);
                    let mut attrs = Vec::new();
                    if meta.attrs & ATTR_READONLY != 0 {
                        attrs.push(t("Read-only"));
                    }
                    if meta.attrs & ATTR_HIDDEN != 0 {
                        attrs.push(t("Hidden"));
                    }
                    if meta.attrs & ATTR_REPARSE != 0 {
                        attrs.push(t("Link"));
                    }
                    if !attrs.is_empty() {
                        row(ui, t("Attributes"), &attrs.join(", "));
                    }
                }
            },
        );
        if let Some(details) = &self.details
            && let Some(mode) = super::props_details::ui(ui, details, self.mode_error.as_deref(), p)
        {
            self.set_mode(ui.ctx(), mode);
        }
        self.hash_section(ui, p);
        ui.add_space(14.0);
        let mut close = false;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            close = ui.button(t("   Close   ")).clicked();
        });
        close
    }

    fn hash_section(&mut self, ui: &mut Ui, p: &Palette) {
        let is_file =
            matches!(self.metas.as_deref(), Some([Some(m)]) if m.attrs & filemar_core::listing::ATTR_DIRECTORY == 0);
        if !is_file {
            return;
        }
        ui.add_space(12.0);
        ui.separator();
        let name = self.hash_algorithm.name();
        ui.label(RichText::new(name).color(p.text_secondary));
        let size = self.metas.as_ref().and_then(|m| m[0]).map_or(0, |m| m.size);
        let ctx = ui.ctx().clone();
        match &self.hash {
            Hash::Idle => {
                if ui.button(filemar_core::tf!("Calculate {}", name)).clicked() {
                    self.start_hash(&ctx);
                }
            }
            Hash::Running(progress, control) => {
                let done = progress.load(Ordering::Relaxed);
                let fraction = if size > 0 { done as f32 / size as f32 } else { 0.0 };
                ui.horizontal(|ui| {
                    ui.add(egui::ProgressBar::new(fraction).desired_width(m::PROPERTIES_WIDTH - 90.0));
                    if ui.button(t("Cancel")).clicked() {
                        control.cancel();
                    }
                });
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            Hash::Failed(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            Hash::Done(hex) => {
                let hex = hex.clone();
                ui.horizontal(|ui| {
                    ui.add(egui::Label::new(RichText::new(&hex).monospace()).selectable(true).wrap());
                    if ui.button(t("Copy")).on_hover_text(t("Copy the hash")).clicked() {
                        ui.ctx().copy_text(hex.clone());
                    }
                });
                ui.add_space(4.0);
                let field = egui::TextEdit::singleline(&mut self.compare)
                    .hint_text(t("Paste a hash to compare"))
                    .desired_width(f32::INFINITY);
                ui.add(field);
                let wanted = self.compare.trim();
                if !wanted.is_empty() {
                    let (text, color) = if wanted.eq_ignore_ascii_case(&hex) {
                        (t("✔ The hashes match."), egui::Color32::from_rgb(0x3C, 0xA0, 0x5A))
                    } else {
                        (t("✖ The hashes differ."), ui.visuals().error_fg_color)
                    };
                    ui.colored_label(color, text);
                }
            }
        }
    }
}

fn add(a: FolderSize, b: FolderSize) -> FolderSize {
    FolderSize { bytes: a.bytes + b.bytes, files: a.files + b.files, folders: a.folders + b.folders }
}

/// "1.4 MB (1,468,006 bytes)".
fn size_text(bytes: u64, out: &mut String) {
    out.clear();
    format::size_human(bytes, out);
    let mut exact = String::new();
    format::thousands(bytes, &mut exact);
    out.push_str(" (");
    out.push_str(&exact);
    out.push_str(t(" bytes)"));
}
