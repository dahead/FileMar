//! The application UI.

use crate::runner::RendererInfo;
use filemar_core::settings::{ReduceMotion, Settings};

pub struct App {
    settings: Settings,
    renderer: Option<RendererInfo>,
    reduced_motion: bool,
    status: String,
}

impl App {
    pub fn new(settings: Settings) -> Self {
        Self { settings, renderer: None, reduced_motion: false, status: String::new() }
    }

    /// Called by the runner when the window gets its first renderer and whenever the renderer changes.
    pub fn set_renderer(&mut self, ctx: &egui::Context, info: RendererInfo) {
        self.reduced_motion = match self.settings.reduce_motion {
            ReduceMotion::Automatic => info.software_only,
            ReduceMotion::On => true,
            ReduceMotion::Off => false,
        };
        // egui's own transitions (collapsing headers, scroll animations) follow the same rule.
        ctx.global_style_mut(|style| style.animation_time = if self.reduced_motion { 0.0 } else { 1.0 / 12.0 });
        let platform = filemar_platform::current().name();
        self.status = format!("{} {} · {platform} · {}", filemar_core::APP_NAME, filemar_core::VERSION, info.name);
        self.renderer = Some(info);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status_bar").show(ui, |ui| ui.label(&self.status));
        egui::CentralPanel::default().show(ui, |_ui| {});
    }
}
