//! The application UI: title bar, menu bar, content, status bar. Commands come from the registry
//! (`crate::commands`); what they do is in [`commands`].

mod commands;
mod keyboard;
mod menu_bar;
mod palette;
mod persist;
mod title_bar;

use crate::icons::Icons;
use crate::list::{Env, FileList};
use crate::runner::RendererInfo;
use crate::theme::{self, metrics as m};
use egui::{Frame, KeyboardShortcut, Margin};
use filemar_core::settings::{ReduceMotion, Settings};
use std::path::PathBuf;

pub struct App {
    settings: Settings,
    saver: persist::SettingsSaver,
    /// The UI font, handed to egui once in [`App::setup`].
    fonts: Option<egui::FontDefinitions>,
    renderer: Option<RendererInfo>,
    reduced_motion: bool,
    /// Ready shortcuts, most specific first.
    shortcuts: Vec<(KeyboardShortcut, crate::commands::Cmd)>,
    /// Menu bar shown with Alt/F10 while `always_show_menu` is off.
    menu_bar_open: bool,
    alt: keyboard::AltTracker,
    palette: palette::CommandPalette,
    /// Folder shown at start (command line or home); the list is created in [`App::setup`].
    start_folder: PathBuf,
    list: Option<FileList>,
    icons: Option<Icons>,
}

impl App {
    pub fn new(
        settings: Settings,
        config_dir: PathBuf,
        fonts: Option<egui::FontDefinitions>,
        start_folder: PathBuf,
    ) -> Self {
        Self {
            settings,
            saver: persist::SettingsSaver::new(config_dir),
            fonts,
            renderer: None,
            reduced_motion: false,
            shortcuts: crate::commands::shortcuts_by_specificity(),
            menu_bar_open: false,
            alt: Default::default(),
            palette: Default::default(),
            start_folder,
            list: None,
            icons: None,
        }
    }

    /// Called once by the runner before the first frame.
    pub fn setup(&mut self, ctx: &egui::Context) {
        if let Some(fonts) = self.fonts.take() {
            ctx.set_fonts(fonts);
        }
        theme::apply(ctx, self.settings.theme);
        let platform = filemar_platform::current();
        self.icons = Some(Icons::new(ctx.clone(), platform));
        let folder = std::mem::take(&mut self.start_folder);
        self.list = Some(FileList::new(platform, ctx.clone(), folder, &self.settings));
    }

    /// Called by the runner when the window gets its first renderer and whenever the renderer changes.
    pub fn set_renderer(&mut self, ctx: &egui::Context, info: RendererInfo) {
        self.reduced_motion = match self.settings.reduce_motion {
            ReduceMotion::Automatic => info.software_only,
            ReduceMotion::On => true,
            ReduceMotion::Off => false,
        };
        // egui's own transitions (collapsing headers, scroll animations) follow the same rule.
        ctx.all_styles_mut(|style| style.animation_time = if self.reduced_motion { 0.0 } else { m::MOTION_FAST });
        self.renderer = Some(info);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.handle_keyboard(&ctx);
        if let Some(cmd) = self.palette.show(&ctx) {
            self.run_command(&ctx, cmd);
        }
        self.resize_edges(&ctx);
        let palette = theme::palette(self.settings.theme, ui);

        egui::Panel::top("title_bar")
            .exact_size(m::TITLE_BAR_HEIGHT)
            .frame(Frame::NONE.fill(palette.window))
            .show_separator_line(false)
            .show(ui, |ui| self.title_bar(ui));
        if self.settings.always_show_menu || self.menu_bar_open {
            egui::Panel::top("menu_bar")
                .exact_size(m::MENU_BAR_HEIGHT)
                .frame(Frame::NONE.fill(palette.layer).inner_margin(Margin::symmetric(4, 0)))
                .show(ui, |ui| self.menu_bar(ui));
        }
        egui::Panel::bottom("status_bar")
            .exact_size(m::STATUS_BAR_HEIGHT)
            .frame(Frame::NONE.fill(palette.layer).inner_margin(Margin::symmetric(12, 0)))
            .show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::default().frame(Frame::NONE.fill(palette.content)).show(ui, |ui| {
            let (Some(list), Some(icons)) = (self.list.as_mut(), self.icons.as_mut()) else { return };
            let mut env = Env { settings: &mut self.settings, icons, palette, settings_changed: false };
            list.show(ui, &mut env);
            if env.settings_changed {
                self.saver.save(&self.settings);
            }
        });
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        let palette = theme::palette(self.settings.theme, ui);
        ui.horizontal_centered(|ui| {
            let font = egui::TextStyle::Small.resolve(ui.style());
            if let Some(list) = &self.list {
                list.status_bar(ui, palette);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(info) = &self.renderer {
                    ui.label(egui::RichText::new(&info.name).font(font).weak());
                }
            });
        });
    }
}
