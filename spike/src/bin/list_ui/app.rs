//! Spike application state: background loading, sorting, filtering, statistics.

use crate::stats::Stats;
use filemar_spike::enumerate::{self, Method};
use filemar_spike::listing::Listing;
use filemar_spike::order::{self, Filter, SortKey};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

pub struct Config {
    pub dir: PathBuf,
    pub renderer_name: String,
    pub autoscroll: bool,
    pub started: Instant,
}

enum Msg {
    Batch(Listing),
    Done(Result<(), String>),
}

pub struct SpikeApp {
    pub config: Config,
    pub listing: Listing,
    /// Sorted entry indices (all entries).
    pub order: Vec<u32>,
    /// Visible entry indices (sorted and filtered).
    pub view: Vec<u32>,
    pub sort_key: SortKey,
    pub descending: bool,
    pub filter_text: String,
    /// Selection by entry index.
    pub selected: Vec<bool>,
    /// Row (in `view`) of the focused item, used for keyboard navigation and Shift ranges.
    pub cursor: Option<usize>,
    pub scroll_to: Option<usize>,
    pub stats: Stats,
    pub error: Option<String>,
    pub loading: bool,
    /// Graphics adapter / GL renderer actually used.
    pub adapter: String,
    autoscroll_row: usize,
    last_frame: Option<Instant>,
    load_start: Instant,
    rx: Receiver<Msg>,
}

impl SpikeApp {
    pub fn new(ctx: egui::Context, config: Config) -> Self {
        let (tx, rx) = channel();
        let dir = config.dir.clone();
        let load_start = Instant::now();
        std::thread::spawn(move || {
            let result = enumerate::enumerate(&dir, Method::best(), &mut |batch| {
                let _ = tx.send(Msg::Batch(batch));
                ctx.request_repaint();
            });
            let _ = tx.send(Msg::Done(result.map_err(|e| e.to_string())));
            ctx.request_repaint();
        });
        Self {
            config,
            listing: Listing::with_capacity(0),
            order: Vec::new(),
            view: Vec::new(),
            sort_key: SortKey::Name,
            descending: false,
            filter_text: String::new(),
            selected: Vec::new(),
            cursor: None,
            scroll_to: None,
            stats: Stats::default(),
            error: None,
            loading: true,
            adapter: String::new(),
            autoscroll_row: 0,
            last_frame: None,
            load_start,
            rx,
        }
    }

    /// Takes new batches from the loader. While loading, entries are shown in arrival order;
    /// once complete, the list is sorted once.
    fn receive(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Batch(batch) => {
                    self.stats.first_batch.get_or_insert_with(|| self.load_start.elapsed());
                    let start = self.listing.len() as u32;
                    self.listing.append(batch);
                    let end = self.listing.len() as u32;
                    self.order.extend(start..end);
                    self.selected.resize(self.listing.len(), false);
                    if self.filter_text.is_empty() {
                        self.view.extend(start..end);
                    }
                }
                Msg::Done(result) => {
                    self.loading = false;
                    self.error = result.err();
                    self.resort();
                    self.stats.load_complete = Some(self.load_start.elapsed());
                }
            }
        }
    }

    pub fn resort(&mut self) {
        let start = Instant::now();
        self.order = order::sorted_indices(&self.listing, self.sort_key, self.descending);
        self.stats.last_sort = Some(start.elapsed());
        self.refilter();
    }

    pub fn refilter(&mut self) {
        let start = Instant::now();
        self.view = match Filter::new(&self.filter_text) {
            Some(f) => order::filter_indices(&self.listing, &self.order, &f),
            None => self.order.clone(),
        };
        self.stats.last_filter = Some(start.elapsed());
        self.cursor = None;
    }

    pub fn set_sort(&mut self, key: SortKey) {
        if self.sort_key == key {
            self.descending = !self.descending;
        } else {
            self.sort_key = key;
            self.descending = false;
        }
        self.resort();
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Filter:");
            if ui.text_edit_singleline(&mut self.filter_text).changed() {
                self.refilter();
            }
            ui.separator();
            let (ua, up, um) = crate::stats::summary(&self.stats.ui_ms);
            let (ia, _, _) = crate::stats::summary(&self.stats.interval_ms);
            ui.label(format!(
                "{} / {} items | first batch {} | complete {} | sort {} | filter {} | ui {ua:.2}/{up:.2}/{um:.2} ms | frame {ia:.1} ms | {}",
                self.view.len(),
                self.listing.len(),
                crate::stats::ms(self.stats.first_batch),
                crate::stats::ms(self.stats.load_complete),
                crate::stats::ms(self.stats.last_sort),
                crate::stats::ms(self.stats.last_filter),
                self.config.renderer_name,
            ));
        });
        if let Some(err) = &self.error {
            ui.colored_label(egui::Color32::RED, err);
        }
    }

    /// Autoscroll benchmark: moves 50 rows per frame through the whole list, then reports and exits.
    fn autoscroll(&mut self, ui: &egui::Ui) {
        if self.loading {
            return;
        }
        if self.autoscroll_row == 0 {
            // Start measuring frames only once the list is complete.
            self.stats.ui_ms.clear();
            self.stats.interval_ms.clear();
            self.stats.wall_ms.clear();
        }
        self.autoscroll_row += 50;
        self.scroll_to = Some(self.autoscroll_row.min(self.view.len().saturating_sub(1)));
        let n = self.stats.ui_ms.len();
        if n > 0 && n % 50 == 0 {
            let (ua, _, _) = crate::stats::summary(&self.stats.ui_ms);
            let (fa, _, _) = crate::stats::summary(&self.stats.interval_ms);
            let (wa, _, _) = crate::stats::summary(&self.stats.wall_ms);
            eprintln!("frame {n}: ui avg {ua:.2} ms, frame CPU avg {fa:.2} ms, wall avg {wa:.2} ms");
        }
        let max_frames = std::env::var("FILEMAR_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
        if self.autoscroll_row >= self.view.len() || n >= max_frames {
            let report = self.stats.report(&format!("{} ({})", self.config.renderer_name, self.adapter), self.listing.len());
            println!("{report}");
            if let Ok(path) = std::env::var("FILEMAR_TRACE") {
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                    let _ = writeln!(f, "{report}");
                }
            }
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ui.ctx().request_repaint();
    }
}

impl SpikeApp {
    /// Builds one frame. `frame_ms`: CPU time of the previous frame incl. rendering;
    /// `adapter` names the renderer (asked once).
    pub fn show(&mut self, ui: &mut egui::Ui, frame_ms: f32, adapter: impl FnOnce() -> String) {
        let frame_start = Instant::now();
        if self.stats.first_frame.is_none() {
            self.stats.first_frame = Some(self.config.started.elapsed());
            self.adapter = adapter();
            eprintln!("adapter: {}", self.adapter);
        }
        self.receive();
        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        // FILEMAR_EMPTY=1: no table, only a label – baseline cost of an egui frame.
        if std::env::var("FILEMAR_EMPTY").is_ok() {
            egui::CentralPanel::default().show(ui, |ui| ui.label(format!("frame {}", self.stats.ui_ms.len())));
            self.autoscroll_row = self.autoscroll_row.min(1);
        } else {
            egui::CentralPanel::default().show(ui, |ui| crate::table::show(self, ui));
        }
        if !self.view.is_empty() {
            self.stats.first_rows_visible.get_or_insert_with(|| self.config.started.elapsed());
        }
        if self.config.autoscroll {
            self.autoscroll(ui);
        }
        let ui_ms = frame_start.elapsed().as_secs_f32() * 1000.0;
        let wall_ms = self.last_frame.map_or(0.0, |t| t.elapsed().as_secs_f32() * 1000.0);
        self.last_frame = Some(frame_start);
        self.stats.push_frame(ui_ms, frame_ms, wall_ms, self.config.autoscroll);
    }
}

impl eframe::App for SpikeApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // CPU time of the previous frame including rendering (without vsync waiting).
        let frame_ms = frame.info().cpu_usage.unwrap_or(0.0) * 1000.0;
        self.show(ui, frame_ms, || adapter_name(frame));
    }
}

/// Name of the graphics adapter (wgpu) or GL renderer (glow) in use.
fn adapter_name(frame: &eframe::Frame) -> String {
    if let Some(rs) = frame.wgpu_render_state() {
        let info = rs.adapter.get_info();
        return format!("{} / {:?} / {:?}", info.name, info.backend, info.device_type);
    }
    if let Some(gl) = frame.gl() {
        use eframe::glow::HasContext;
        let (renderer, version) = unsafe {
            (gl.get_parameter_string(eframe::glow::RENDERER), gl.get_parameter_string(eframe::glow::VERSION))
        };
        return format!("{renderer} / GL {version}");
    }
    "unknown".into()
}
