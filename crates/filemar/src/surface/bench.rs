//! What the self-test reads and does in a surface (group `plugins`, `bench/checks/plugins_vfs_surface.rs`).

use super::{Body, SurfaceView};
use gpui::Context;

impl SurfaceView {
    /// The rows of a node surface as shown at the last render: its label, two spaces per level deeper.
    pub fn bench_rows(&self) -> Vec<String> {
        match &self.body {
            Body::Nodes(pane) => pane.bench_rows(),
            Body::Widgets(_) | Body::Canvas(_) => Vec::new(),
        }
    }

    /// Expands the shown node `label` of a tree.
    pub fn bench_expand(&mut self, label: &str, cx: &mut Context<Self>) {
        if let Some(row) = self.bench_row(label) {
            self.toggle_row(row, cx);
        }
    }

    /// Selects the shown node `label` alone, as a click does.
    pub fn bench_select(&mut self, label: &str, cx: &mut Context<Self>) {
        if let Some(row) = self.bench_row(label) {
            self.pane().bench_select(row);
            self.selection_changed(cx);
        }
    }

    fn bench_row(&self, label: &str) -> Option<usize> {
        self.bench_rows().iter().position(|r| r.trim_start() == label)
    }

    /// Types `value` into the control `id` of a widget surface, as the user does.
    pub fn bench_type(&mut self, id: &str, value: &str, cx: &mut Context<Self>) {
        if let Some(at) = self.widgets().bench_set(id, value, cx) {
            self.field_changed(at, cx);
        }
    }

    /// Presses the button `id` of a widget surface.
    pub fn bench_press(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(at) = self.widgets().bench_index(id) {
            self.press(at, cx);
        }
    }

    /// The value the control `id` of a widget surface shows, and whether it is on.
    pub fn bench_value(&mut self, id: &str, cx: &mut Context<Self>) -> Option<(String, bool)> {
        let pane = self.widgets();
        pane.bench_value(id, cx)
    }

    /// Why the buttons of a widget surface are off; `None`: they are on.
    pub fn bench_problem(&mut self, cx: &mut Context<Self>) -> Option<String> {
        self.widgets().bench_problem(cx)
    }
}
