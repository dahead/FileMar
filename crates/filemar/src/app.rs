//! The application UI. Phase 1: an empty window with a status line.

pub struct App {
    status: String,
}

impl App {
    pub fn new() -> Self {
        Self { status: String::new() }
    }

    /// Called by the runner whenever the active renderer changes.
    pub fn set_renderer(&mut self, renderer_name: &str) {
        let platform = filemar_platform::current().name();
        self.status = format!("{} {} · {platform} · {renderer_name}", filemar_core::APP_NAME, filemar_core::VERSION);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status_bar").show(ui, |ui| ui.label(&self.status));
        egui::CentralPanel::default().show(ui, |_ui| {});
    }
}
