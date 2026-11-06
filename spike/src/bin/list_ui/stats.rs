//! Timing statistics for the spike (startup, loading, sorting, frames).

use std::time::Duration;

#[derive(Default)]
pub struct Stats {
    pub first_frame: Option<Duration>,
    pub first_rows_visible: Option<Duration>,
    pub first_batch: Option<Duration>,
    pub load_complete: Option<Duration>,
    pub last_sort: Option<Duration>,
    pub last_filter: Option<Duration>,
    /// CPU time spent building the UI per frame, in ms.
    pub ui_ms: Vec<f32>,
    /// CPU time per frame including rendering, without vsync waiting (eframe `cpu_usage`), in ms.
    pub interval_ms: Vec<f32>,
    /// Wall-clock time between the starts of two frames, in ms (real frame rate).
    pub wall_ms: Vec<f32>,
}

/// avg / p99 / max of a sample set.
pub fn summary(v: &[f32]) -> (f32, f32, f32) {
    if v.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let mut s = v.to_vec();
    s.sort_by(f32::total_cmp);
    let avg = s.iter().sum::<f32>() / s.len() as f32;
    let p99 = s[((s.len() - 1) as f32 * 0.99) as usize];
    (avg, p99, s[s.len() - 1])
}

pub fn ms(d: Option<Duration>) -> String {
    d.map_or_else(|| "–".into(), |d| format!("{:.1} ms", d.as_secs_f64() * 1000.0))
}

impl Stats {
    /// Keeps only the most recent samples for the live display.
    pub fn push_frame(&mut self, ui_ms: f32, interval_ms: f32, wall_ms: f32, keep_all: bool) {
        if !keep_all && self.ui_ms.len() >= 240 {
            self.ui_ms.remove(0);
            self.interval_ms.remove(0);
            self.wall_ms.remove(0);
        }
        self.ui_ms.push(ui_ms);
        self.interval_ms.push(interval_ms);
        self.wall_ms.push(wall_ms);
    }

    pub fn report(&self, renderer: &str, entries: usize) -> String {
        let (ua, up, um) = summary(&self.ui_ms);
        let (ia, ip, im) = summary(&self.interval_ms);
        let (wa, wp, wm) = summary(&self.wall_ms);
        format!(
            "renderer {renderer}, {entries} entries\n\
             startup to first frame   {}\n\
             startup to first rows    {}\n\
             first batch              {}\n\
             load complete (+ sort)   {}\n\
             last sort                {}\n\
             ui build per frame       avg {ua:.2} ms  p99 {up:.2} ms  max {um:.2} ms\n\
             frame CPU incl. render   avg {ia:.2} ms  p99 {ip:.2} ms  max {im:.2} ms  ({} frames)\n\
             wall time between frames avg {wa:.2} ms  p99 {wp:.2} ms  max {wm:.2} ms\n",
            ms(self.first_frame),
            ms(self.first_rows_visible),
            ms(self.first_batch),
            ms(self.load_complete),
            ms(self.last_sort),
            self.ui_ms.len(),
        )
    }
}
