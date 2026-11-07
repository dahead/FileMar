//! Batch rename (F2 with several items selected): search and replace (literal or regex), a name pattern with
//! `{name}`, `{n}`, `{date}`, `{today}`, case conversion, and a live preview that marks conflicts. The renames run on
//! a worker and become one undo step.

use crate::theme::{Palette, metrics as m};
use chrono::{Local, TimeZone};
use egui::{RichText, Ui};
use filemar_core::i18n::t;
use filemar_core::rename::{
    self, CaseChange, FolderContext, RenameOptions, RenamePreview, RenameResult, RenameSource, Scope,
};
use filemar_platform::Platform;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

pub enum RenameOutcome {
    /// Still open.
    Open,
    Cancelled,
    /// Renames done (for the undo stack and the status bar), in `folder`.
    Done {
        folder: PathBuf,
        result: RenameResult,
    },
}

pub struct BatchRename {
    platform: &'static dyn Platform,
    folder: PathBuf,
    sources: Vec<RenameSource>,
    /// Name keys (case rules of the platform) of everything in the folder.
    existing: HashSet<String>,
    pub options: RenameOptions,
    computed: Option<RenameOptions>,
    previews: Vec<RenamePreview>,
    running: Option<Receiver<RenameResult>>,
    first_frame: bool,
}

fn date(unix: i64) -> String {
    Local.timestamp_opt(unix, 0).single().map(|t| t.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

impl BatchRename {
    pub fn new(
        platform: &'static dyn Platform,
        folder: PathBuf,
        sources: Vec<RenameSource>,
        existing: HashSet<String>,
        options: RenameOptions,
    ) -> Self {
        Self {
            platform,
            folder,
            sources,
            existing,
            options,
            computed: None,
            previews: Vec::new(),
            running: None,
            first_frame: true,
        }
    }

    fn recompute(&mut self) {
        if self.computed.as_ref() == Some(&self.options) {
            return;
        }
        let case = self.platform.path_case();
        let exists = |name: &str| self.existing.contains(&case.key(name).into_owned());
        let ctx = FolderContext {
            rules: self.platform.name_rules(),
            case,
            exists: &exists,
            date: &date,
            today: Local::now().format("%Y-%m-%d").to_string(),
        };
        self.previews = rename::preview(&self.sources, &self.options, &ctx);
        self.computed = Some(self.options.clone());
    }

    pub fn ui(&mut self, ui: &mut Ui, p: &Palette) -> RenameOutcome {
        if let Some(rx) = &self.running {
            return match rx.try_recv() {
                Ok(result) => RenameOutcome::Done { folder: self.folder.clone(), result },
                Err(_) => {
                    ui.set_width(m::RENAME_DIALOG_WIDTH);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(t("Renaming …"));
                    });
                    RenameOutcome::Open
                }
            };
        }
        self.recompute();
        ui.set_width(m::RENAME_DIALOG_WIDTH);
        ui.label(
            RichText::new(filemar_core::tf!("Rename {} items", self.sources.len())).size(m::FONT_HEADING).strong(),
        );
        ui.add_space(10.0);
        self.fields(ui, p);
        ui.add_space(10.0);
        self.preview_table(ui, p);
        ui.add_space(10.0);

        let changes = self.previews.iter().filter(|r| r.is_change()).count();
        let problems = self.previews.iter().filter(|r| r.problem.is_some()).count();
        let mut outcome = RenameOutcome::Open;
        let (enter, escape) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        ui.horizontal(|ui| {
            let mut summary = filemar_core::tf!("{} of {} will be renamed", changes, self.sources.len());
            if problems > 0 {
                summary.push_str(&filemar_core::tf!(" · {} with problems (skipped)", problems));
            }
            ui.label(RichText::new(summary).color(if problems > 0 {
                ui.visuals().warn_fg_color
            } else {
                p.text_secondary
            }));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(t("Cancel")).clicked() || escape {
                    outcome = RenameOutcome::Cancelled;
                }
                let label = if changes == 1 {
                    t("Rename 1 item").to_owned()
                } else {
                    filemar_core::tf!("Rename {} items", changes)
                };
                let button = ui.add_enabled(changes > 0, egui::Button::new(RichText::new(label).strong()));
                let button =
                    if changes == 0 { button.on_disabled_hover_text(t("No name changes yet")) } else { button };
                if button.clicked() || (enter && changes > 0) {
                    self.start(ui.ctx().clone());
                }
            });
        });
        outcome
    }

    fn fields(&mut self, ui: &mut Ui, p: &Palette) {
        let o = &mut self.options;
        egui::Grid::new("rename_fields").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label(t("Find"));
            ui.horizontal(|ui| {
                let find =
                    ui.add(egui::TextEdit::singleline(&mut o.search).hint_text(t("e.g. IMG_")).desired_width(220.0));
                if self.first_frame {
                    find.request_focus();
                    self.first_frame = false;
                }
                ui.label(t("Replace with"));
                ui.add(egui::TextEdit::singleline(&mut o.replace).hint_text(t("e.g. Holiday ")).desired_width(200.0));
            });
            ui.end_row();
            ui.label("");
            ui.horizontal(|ui| {
                ui.checkbox(&mut o.use_regex, t("Regular expression"))
                    .on_hover_text(t("Replace may use $1, ${name} for groups"));
                ui.checkbox(&mut o.match_case, t("Match case"));
                ui.checkbox(&mut o.replace_all, t("Replace all matches"));
            });
            ui.end_row();
            ui.label(t("Apply to"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut o.scope, Scope::NameOnly, t("Name"));
                ui.selectable_value(&mut o.scope, Scope::ExtensionOnly, t("Extension"));
                ui.selectable_value(&mut o.scope, Scope::NameAndExtension, t("Name and extension"));
            });
            ui.end_row();
            ui.label(t("New name"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut o.pattern).hint_text("{name}_{n}").desired_width(220.0));
                ui.label(RichText::new("{name} {n} {date} {today}").color(p.text_tertiary).monospace());
            });
            ui.end_row();
            ui.label(t("Counter"));
            ui.horizontal(|ui| {
                ui.label(t("start at"));
                ui.add(egui::DragValue::new(&mut o.start).range(0..=1_000_000));
                ui.label(t("digits"));
                ui.add(egui::DragValue::new(&mut o.digits).range(1..=10));
            });
            ui.end_row();
            ui.label(t("Case"));
            ui.horizontal(|ui| {
                for (case, label) in [
                    (CaseChange::Unchanged, t("Unchanged")),
                    (CaseChange::Lower, t("lowercase")),
                    (CaseChange::Upper, t("UPPERCASE")),
                    (CaseChange::Title, t("Title Case")),
                ] {
                    ui.selectable_value(&mut o.case, case, label);
                }
            });
            ui.end_row();
        });
    }

    fn preview_table(&self, ui: &mut Ui, p: &Palette) {
        let row_height = m::LIST_ITEM_HEIGHT;
        let half = (m::RENAME_DIALOG_WIDTH - 24.0) / 2.0;
        egui::Frame::NONE.fill(p.content).corner_radius(m::RADIUS_CONTROL).inner_margin(6).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [half, 18.0],
                    egui::Label::new(RichText::new(t("Current name")).small().color(p.text_secondary)),
                );
                ui.add_sized(
                    [half, 18.0],
                    egui::Label::new(RichText::new(t("New name")).small().color(p.text_secondary)),
                );
            });
            egui::ScrollArea::vertical().max_height(280.0).auto_shrink([false, true]).show_rows(
                ui,
                row_height,
                self.previews.len(),
                |ui, rows| {
                    for r in &self.previews[rows] {
                        ui.horizontal(|ui| {
                            ui.add_sized([half, row_height], egui::Label::new(&r.old).truncate());
                            let (text, color) = match r.problem {
                                Some(problem) => {
                                    (format!("{}  –  {}", r.new, problem.message()), ui.visuals().error_fg_color)
                                }
                                None if r.new == r.old => (r.new.clone(), p.text_tertiary),
                                None => (r.new.clone(), p.text),
                            };
                            ui.add_sized(
                                [half, row_height],
                                egui::Label::new(RichText::new(text).color(color)).truncate(),
                            );
                        });
                    }
                },
            );
        });
    }

    /// The preview of the current options (self-test).
    pub fn bench_previews(&mut self) -> Vec<RenamePreview> {
        self.recompute();
        self.previews.clone()
    }

    /// Presses "Rename" (self-test); the result arrives like after the button.
    pub fn bench_start(&mut self, ctx: egui::Context) {
        self.recompute();
        self.start(ctx);
    }

    fn start(&mut self, ctx: egui::Context) {
        let pairs: Vec<(String, String)> =
            self.previews.iter().filter(|r| r.is_change()).map(|r| (r.old.clone(), r.new.clone())).collect();
        let (tx, rx) = channel();
        let folder = self.folder.clone();
        let case = self.platform.path_case();
        let spawned = std::thread::Builder::new().name("batch-rename".into()).spawn(move || {
            let _ = tx.send(rename::execute(&folder, &pairs, case));
            ctx.request_repaint();
        });
        if spawned.is_ok() {
            self.running = Some(rx);
        }
    }
}
