//! What the self-test reads and does in a canvas (group `plugins`, `bench/checks/plugins_vfs_canvas.rs`).

use super::super::{Body, SurfaceView};
use super::hit;
use filemar_plugin_api::canvas::Element;

impl SurfaceView {
    fn bench_pane(&self) -> Option<&super::CanvasPane> {
        match &self.body {
            Body::Canvas(pane) => Some(pane),
            _ => None,
        }
    }

    /// The texts of the list painted last, and its number of items.
    pub fn bench_canvas_texts(&self) -> (Vec<String>, usize) {
        let Some(list) = self.bench_pane().and_then(|p| p.list.clone()) else { return (Vec::new(), 0) };
        let texts = list.items.iter().filter_map(|i| match &i.element {
            Element::Text(t) => Some(t.text.clone()),
            _ => None,
        });
        (texts.collect(), list.items.len())
    }

    /// The middle of the first hit area of the hit id `id` (the canvas's coordinates).
    pub fn bench_canvas_point(&self, id: u64) -> Option<(f32, f32)> {
        let pane = self.bench_pane()?;
        let area = pane.hits.iter().find(|a| pane.hit_of(a).is_some_and(|h| h.id == id))?;
        let b = area.bounds();
        Some((b.x + b.w / 2.0, b.y + b.h / 2.0))
    }

    /// The hit at (x, y): its id, tooltip and target.
    pub fn bench_canvas_hit(&self, x: f32, y: f32) -> Option<(u64, String, String)> {
        let pane = self.bench_pane()?;
        let h = pane.hit_of(hit::topmost(&pane.hits, x, y)?)?;
        Some((h.id, h.tooltip.clone(), h.target.clone()))
    }

    /// The targets of the selected items.
    pub fn bench_canvas_selected(&self) -> Vec<String> {
        self.bench_pane().map(|p| p.selected.clone()).unwrap_or_default()
    }

    /// The canvas's top left corner in the window at the last paint.
    pub fn bench_canvas_origin(&self) -> (f32, f32) {
        self.bench_pane().map_or((0.0, 0.0), |p| (p.origin[0], p.origin[1]))
    }
}
