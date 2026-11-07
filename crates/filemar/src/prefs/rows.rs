//! Building blocks of the settings pages: section headings and setting rows that know whether they match the
//! search. While searching, every page is drawn through the same [`Rows`]; page titles and section headings
//! appear only above rows that match, so the result reads like the pages themselves, just shorter.

use crate::theme::{Palette, metrics as m};
use egui::{RichText, Shape, Stroke, StrokeKind, Ui, UiBuilder, layers::ShapeIdx};

pub struct Rows<'a> {
    /// Lowercase search text ("" = not searching).
    filter: &'a str,
    pub palette: &'static Palette,
    /// Rows shown so far (searching: matches).
    pub shown: usize,
    pending_page: Option<&'static str>,
    pending_section: Option<&'static str>,
    /// The current section's heading matches the search: all its rows are shown.
    section_matches: bool,
    first_section: bool,
    /// The open section card: its background shape (filled in when the card closes) and top edge.
    card: Option<(ShapeIdx, f32)>,
}

impl<'a> Rows<'a> {
    pub fn new(filter: &'a str, palette: &'static Palette) -> Self {
        Self {
            filter,
            palette,
            shown: 0,
            pending_page: None,
            pending_section: None,
            section_matches: false,
            first_section: true,
            card: None,
        }
    }

    pub fn searching(&self) -> bool {
        !self.filter.is_empty()
    }

    fn matches(&self, text: &str) -> bool {
        text.to_lowercase().contains(self.filter)
    }

    /// Starts a page; while searching its title is shown above its first match.
    pub fn page(&mut self, ui: &mut Ui, title: &'static str) {
        self.close_card(ui);
        self.pending_section = None;
        self.section_matches = false;
        if self.searching() {
            self.pending_page = Some(title);
        } else {
            ui.label(RichText::new(title).size(m::FONT_HEADING).strong());
            ui.add_space(m::SETTINGS_SECTION_GAP / 2.0);
        }
    }

    /// Starts a section with a heading.
    pub fn section(&mut self, ui: &mut Ui, title: &'static str) {
        if self.searching() {
            self.pending_section = Some(title);
            self.section_matches = self.matches(title);
        } else {
            self.heading(ui, title);
        }
    }

    fn heading(&mut self, ui: &mut Ui, title: &str) {
        self.close_card(ui);
        ui.add_space(if self.first_section { 6.0 } else { m::SETTINGS_SECTION_GAP });
        self.first_section = false;
        ui.label(RichText::new(title).strong());
        ui.add_space(6.0);
        self.open_card(ui);
    }

    /// Starts the card behind a section's rows (Windows 11 settings): its shape is reserved now, painted at the end.
    fn open_card(&mut self, ui: &mut Ui) {
        let shape = ui.painter().add(Shape::Noop);
        self.card = Some((shape, ui.cursor().top()));
        ui.add_space(m::SETTINGS_CARD_PAD);
    }

    /// Ends the open card (the next section, page or [`Self::finish`]).
    fn close_card(&mut self, ui: &mut Ui) {
        let Some((shape, top)) = self.card.take() else { return };
        ui.add_space(m::SETTINGS_CARD_PAD);
        let x = ui.max_rect().x_range();
        let rect = egui::Rect::from_x_y_ranges(
            (x.min - m::SETTINGS_CARD_PAD)..=(x.max + m::SETTINGS_CARD_PAD),
            top..=ui.cursor().top(),
        );
        let p = self.palette;
        let card = egui::epaint::RectShape::new(
            rect,
            m::RADIUS_CONTROL,
            p.content,
            Stroke::new(1.0, p.divider),
            StrokeKind::Inside,
        );
        ui.painter().set(shape, card);
    }

    /// Closes the last card; call after the last page.
    pub fn finish(&mut self, ui: &mut Ui) {
        self.close_card(ui);
    }

    /// Whether a row described by `texts` is shown; draws pending headings above the first one shown.
    pub fn visible(&mut self, ui: &mut Ui, texts: &[&str]) -> bool {
        if self.searching() && !self.section_matches && !texts.iter().any(|t| self.matches(t)) {
            return false;
        }
        if let Some(page) = self.pending_page.take() {
            if self.shown > 0 {
                ui.add_space(m::SETTINGS_SECTION_GAP);
            }
            ui.label(RichText::new(page).size(m::FONT_HEADING - 4.0).strong());
            self.first_section = true;
        }
        if let Some(section) = self.pending_section.take() {
            self.heading(ui, section);
        }
        self.shown += 1;
        true
    }

    /// Secondary text below a setting, starting where the text of a check box starts.
    pub fn help(&self, ui: &mut Ui, text: &str) {
        let indent = ui.spacing().icon_width + ui.spacing().icon_spacing;
        self.help_at(ui, text, indent);
    }

    /// Secondary text below a setting, `indent` points in; wrapped lines stay indented as well.
    pub fn help_at(&self, ui: &mut Ui, text: &str, indent: f32) {
        if text.is_empty() {
            return;
        }
        ui.add_space(-2.0);
        let rect = ui.available_rect_before_wrap();
        let rect = rect.with_min_x(rect.left() + indent);
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            ui.add(egui::Label::new(RichText::new(text).small().color(self.palette.text_secondary)).wrap());
        });
    }

    /// A check box; returns true when it changed.
    pub fn toggle(&mut self, ui: &mut Ui, label: &str, help: &str, value: &mut bool) -> bool {
        self.toggle_enabled(ui, label, help, value, true)
    }

    pub fn toggle_enabled(&mut self, ui: &mut Ui, label: &str, help: &str, value: &mut bool, enabled: bool) -> bool {
        if !self.visible(ui, &[label, help]) {
            return false;
        }
        let changed = ui.add_enabled(enabled, egui::Checkbox::new(value, label)).changed();
        self.help(ui, help);
        changed
    }

    /// A drop-down with `options`; returns true when the choice changed.
    pub fn choice<T: PartialEq + Copy>(
        &mut self,
        ui: &mut Ui,
        label: &str,
        help: &str,
        value: &mut T,
        options: &[(T, &str)],
    ) -> bool {
        let current = options.iter().find(|(v, _)| v == value).map_or("", |(_, l)| *l);
        let mut texts: Vec<&str> = vec![label, help];
        texts.extend(options.iter().map(|(_, l)| *l));
        if !self.visible(ui, &texts) {
            return false;
        }
        let mut changed = false;
        ui.horizontal(|ui| {
            label_column(ui, label, m::SETTINGS_LABEL_WIDTH, m::CONTROL_HEIGHT);
            egui::ComboBox::from_id_salt(label).width(m::SETTINGS_CHOICE_WIDTH).selected_text(current).show_ui(
                ui,
                |ui| {
                    for (v, l) in options {
                        if ui.selectable_label(v == value, *l).clicked() && v != value {
                            *value = *v;
                            changed = true;
                        }
                    }
                },
            );
        });
        self.help_at(ui, help, 0.0);
        changed
    }
}

/// A left-aligned label in a column of fixed width; a label that does not fit ends in "…" and shows itself in full
/// as a tooltip.
pub fn label_column(ui: &mut Ui, text: &str, width: f32, height: f32) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let color = ui.visuals().text_color();
    let mut job =
        egui::text::LayoutJob::simple_singleline(text.to_owned(), egui::TextStyle::Body.resolve(ui.style()), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width - 8.0);
    let galley = ui.painter().layout_job(job);
    let elided = galley.elided;
    let pos = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, color);
    if elided {
        resp.on_hover_text(text);
    }
}
