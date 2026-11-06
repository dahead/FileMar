//! The UI of one window: title bar with the tabs, menu bar, navigation bar, navigation pane, the active tab's file
//! list and the status bar. Commands come from the registry (`crate::commands`); what they do is in [`commands`].
//! State shared by all windows (settings, session, locations) is in [`Shared`].

mod clipboard;
mod commands;
mod context_menu;
mod dnd;
mod file_ops;
mod keyboard;
mod menu_bar;
mod navigation;
mod palette;
mod persist;
mod shared;
mod title_bar;

pub use shared::{Request, Shared, TabBundle};

use crate::icons::Icons;
use crate::list::{Env, FileList};
use crate::nav::NavBar;
use crate::runner::RendererInfo;
use crate::sidebar::Sidebar;
use crate::tabs::Tabs;
use crate::tabs::bar::BarAction;
use crate::theme::{self, metrics as m};
use crate::watch::FolderWatch;
use egui::{Frame, KeyboardShortcut, Margin};
use filemar_core::session::{WindowGeometry, WindowSession};
use filemar_core::settings::ReduceMotion;
use std::path::PathBuf;

pub struct App {
    /// Session id of the window.
    pub id: String,
    /// Last known position and size (kept up to date by the runner), saved with the session.
    pub geometry: WindowGeometry,
    /// The UI font, handed to egui in [`App::setup`].
    fonts: Option<egui::FontDefinitions>,
    renderer: Option<RendererInfo>,
    reduced_motion: bool,
    /// Ready shortcuts, most specific first.
    shortcuts: Vec<(KeyboardShortcut, crate::commands::Cmd)>,
    /// Menu bar shown with Alt/F10 while `always_show_menu` is off.
    menu_bar_open: bool,
    alt: keyboard::AltTracker,
    palette: palette::CommandPalette,
    tabs: Tabs,
    nav: NavBar,
    sidebar: Sidebar,
    sidebar_width: f32,
    icons: Option<Icons>,
    watch: Option<FolderWatch>,
    /// Settings version the window follows (theme).
    settings_version: u64,
    /// Tab and load generation whose item icons the icon cache holds.
    icons_owner: (u64, u64),
    bar_actions: Vec<BarAction>,
    /// Title of the OS window (taskbar), set when the folder changes.
    title: String,
    /// File operations panel, delete confirmation and the undo stack of this window.
    ops: file_ops::FileOpsState,
    clip: clipboard::ClipState,
    dnd: dnd::DndState,
}

impl App {
    pub fn new(session: WindowSession, fonts: Option<egui::FontDefinitions>) -> Self {
        let bundle = TabBundle { tabs: session.tabs, groups: session.groups, active: session.active_tab };
        let sidebar_width = if session.sidebar_width > 0.0 { session.sidebar_width } else { m::SIDEBAR_WIDTH };
        Self {
            id: if session.id.is_empty() { filemar_core::ids::new_id() } else { session.id },
            geometry: session.geometry,
            fonts,
            renderer: None,
            reduced_motion: false,
            shortcuts: crate::commands::shortcuts_by_specificity(),
            menu_bar_open: false,
            alt: Default::default(),
            palette: Default::default(),
            tabs: Tabs::from_bundle(bundle),
            nav: NavBar::default(),
            sidebar: Sidebar::default(),
            sidebar_width,
            icons: None,
            watch: None,
            settings_version: u64::MAX,
            icons_owner: (0, 0),
            bar_actions: Vec::new(),
            title: String::new(),
            ops: Default::default(),
            clip: Default::default(),
            dnd: Default::default(),
        }
    }

    /// Called once by the runner before the first frame.
    pub fn setup(&mut self, ctx: &egui::Context, shared: &Shared) {
        if let Some(fonts) = self.fonts.take() {
            ctx.set_fonts(fonts);
        }
        theme::apply(ctx, shared.settings.theme);
        self.settings_version = shared.settings_version;
        self.icons = Some(Icons::new(ctx.clone(), shared.platform));
        self.watch = Some(FolderWatch::new(ctx.clone()));
    }

    /// Called by the runner when the window gets its first renderer and whenever the renderer changes.
    pub fn set_renderer(&mut self, ctx: &egui::Context, info: RendererInfo, shared: &Shared) {
        self.reduced_motion = match shared.settings.reduce_motion {
            ReduceMotion::Automatic => info.software_only,
            ReduceMotion::On => true,
            ReduceMotion::Off => false,
        };
        // egui's own transitions (collapsing headers, scroll animations) follow the same rule.
        ctx.all_styles_mut(|style| style.animation_time = if self.reduced_motion { 0.0 } else { m::MOTION_FAST });
        self.renderer = Some(info);
    }

    /// The window's state for the session file.
    pub fn window_session(&self) -> WindowSession {
        let bundle = self.tabs.bundle();
        WindowSession {
            id: self.id.clone(),
            tabs: bundle.tabs,
            groups: bundle.groups,
            active_tab: bundle.active,
            geometry: self.geometry,
            sidebar_width: self.sidebar_width,
            ..Default::default()
        }
    }

    /// Tabs dropped onto this window (from another window) at window x `x`, or added at the end.
    pub fn receive_tabs(&mut self, bundle: TabBundle, x: Option<f32>) {
        let at = x.map_or(self.tabs.tabs.len(), |x| self.tabs.bar.tab_index_at(self.tabs.tabs.len(), x));
        self.tabs.insert_bundle(bundle, at);
    }

    /// Opens `folder` in a new tab at the end and shows it (folders opened from outside).
    pub fn open_folder_tab(&mut self, folder: PathBuf) {
        let end = self.tabs.tabs.len();
        self.tabs.open(folder, Some(end), None, true);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        let ctx = ui.ctx().clone();
        if self.settings_version != shared.settings_version {
            self.settings_version = shared.settings_version;
            theme::apply(&ctx, shared.settings.theme);
        }
        self.ensure_list(&ctx, shared);
        if let Some(icons) = &mut self.icons {
            icons.begin_frame();
        }
        self.file_ops_begin(&ctx, shared);
        self.clipboard_poll(&ctx, shared);
        self.dnd_begin(&ctx, shared);
        if !self.modal_open() {
            self.handle_keyboard(&ctx, shared);
        }
        if let Some(cmd) = self.palette.show(&ctx) {
            self.run_command(&ctx, cmd, shared);
        }
        self.resize_edges(&ctx);
        let palette = theme::palette(shared.settings.theme, ui);

        egui::Panel::top("title_bar")
            .exact_size(m::TITLE_BAR_HEIGHT)
            .frame(Frame::NONE.fill(palette.window))
            .show_separator_line(false)
            .show(ui, |ui| self.title_bar(ui, shared));
        if shared.settings.always_show_menu || self.menu_bar_open {
            egui::Panel::top("menu_bar")
                .exact_size(m::MENU_BAR_HEIGHT)
                .frame(Frame::NONE.fill(palette.layer).inner_margin(Margin::symmetric(4, 0)))
                .show(ui, |ui| self.menu_bar(ui, shared));
        }
        egui::Panel::top("nav_bar")
            .exact_size(m::NAV_BAR_HEIGHT)
            .frame(Frame::NONE.fill(palette.layer))
            .show(ui, |ui| self.nav_bar(ui, shared));
        egui::Panel::bottom("status_bar")
            .exact_size(m::STATUS_BAR_HEIGHT)
            .frame(Frame::NONE.fill(palette.layer).inner_margin(Margin::symmetric(12, 0)))
            .show(ui, |ui| self.status_bar(ui, shared));
        if shared.settings.show_sidebar {
            let panel = egui::Panel::left("sidebar")
                .resizable(true)
                .default_size(self.sidebar_width)
                .size_range(m::SIDEBAR_MIN_WIDTH..=600.0)
                .frame(Frame::NONE.fill(palette.content))
                .show(ui, |ui| self.sidebar_ui(ui, shared));
            let width = panel.response.rect.width();
            if (width - self.sidebar_width).abs() > 0.5 {
                self.sidebar_width = width;
                shared.session_dirty = true;
            }
        }
        let central = egui::CentralPanel::default().frame(Frame::NONE.fill(palette.content)).show(ui, |ui| {
            let tab = &mut self.tabs.tabs[self.tabs.active];
            let (Some(list), Some(icons)) = (tab.list.as_mut(), self.icons.as_mut()) else { return None };
            let owner = (tab.id, list.load_generation());
            if owner != self.icons_owner {
                self.icons_owner = owner;
                icons.new_folder();
            }
            let cut = shared.cut.as_ref();
            let mut env = Env { settings: &mut shared.settings, icons, palette, cut, settings_changed: false };
            let response = ui.push_id(tab.id, |ui| list.show(ui, &mut env)).inner;
            if env.settings_changed {
                shared.save_settings();
            }
            Some(response)
        });
        if let Some(response) = central.inner {
            self.list_context_menu(&ctx, &response, shared);
        }
        self.file_ops_show(&ctx, shared);
        self.dnd_end(&ctx, shared);
        self.after_frame(&ctx, shared);
    }

    /// Creates the file list of the active tab when it is shown for the first time (restored tabs load lazily).
    fn ensure_list(&mut self, ctx: &egui::Context, shared: &Shared) {
        let tab = self.tabs.active_tab_mut();
        if tab.list.is_none() {
            let locations = shared.locations.clone();
            let list =
                FileList::new(shared.platform, ctx.clone(), tab.path.clone(), &shared.settings, locations, tab.view);
            tab.list = Some(list);
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui, shared: &Shared) {
        let palette = theme::palette(shared.settings.theme, ui);
        ui.horizontal_centered(|ui| {
            let font = egui::TextStyle::Small.resolve(ui.style());
            if let Some(list) = self.tabs.active_list() {
                list.status_bar(ui, palette);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(info) = &self.renderer {
                    ui.label(egui::RichText::new(&info.name).font(font).weak());
                }
                ui.add_space(12.0);
                self.ops_status(ui, shared);
            });
        });
    }
}
