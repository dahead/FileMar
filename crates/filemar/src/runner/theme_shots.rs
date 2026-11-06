//! `FILEMAR_THEME_SHOTS=<folder>`: paints the first window in every theme and saves `<folder>/<theme>.png`, then
//! quits. Needs the CPU renderer (it can copy its frame); settings are not written.

use filemar_core::settings::Theme;
use std::path::PathBuf;

/// Frames painted in a new theme before its picture is taken (icons and fonts settle).
const SETTLE_FRAMES: u32 = 4;

pub struct ThemeShots {
    dir: PathBuf,
    index: usize,
    frames: u32,
    requested: bool,
}

pub enum Step {
    /// Paint again.
    Continue,
    /// All themes are saved.
    Done,
}

/// The folder from `FILEMAR_THEME_SHOTS`, if set.
pub fn folder() -> Option<PathBuf> {
    std::env::var_os("FILEMAR_THEME_SHOTS").filter(|d| !d.is_empty()).map(PathBuf::from)
}

impl ThemeShots {
    pub fn new(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        Self { dir, index: 0, frames: 0, requested: false }
    }

    /// Called after each painted frame of the first window.
    pub fn after_frame(&mut self, renderer: &mut dyn crate::render::Renderer, shared: &mut crate::app::Shared) -> Step {
        let Some(&theme) = Theme::ALL.get(self.index) else { return Step::Done };
        if shared.settings.theme != theme {
            shared.settings.theme = theme;
            shared.save_settings(); // applies it everywhere; nothing is written in this mode
            self.frames = 0;
            return Step::Continue;
        }
        if self.requested {
            if let Some((w, h, rgba)) = renderer.take_capture() {
                let path = self.dir.join(format!("{theme:?}.png").to_lowercase());
                if let Err(e) = filemar_platform::image_util::save_png(&path, w, h, rgba) {
                    eprintln!("theme shot {}: {e}", path.display());
                }
                self.requested = false;
                self.index += 1;
                if self.index >= Theme::ALL.len() {
                    return Step::Done;
                }
            }
            return Step::Continue;
        }
        self.frames += 1;
        if self.frames >= SETTLE_FRAMES {
            if !renderer.capture_next_frame() {
                eprintln!("theme shots need the CPU renderer (FILEMAR_RENDERER=cpu)");
                return Step::Done;
            }
            self.requested = true;
        }
        Step::Continue
    }
}
