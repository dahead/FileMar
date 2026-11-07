//! The UI of one window: title bar with the tabs, menu bar, navigation bar, navigation pane, the active tab's file
//! list and the status bar. Commands come from the registry (`crate::commands`); what they do is in [`commands`].
//! State shared by all windows (settings, session, locations) is in [`Shared`].

mod archive;
mod bench;
mod clipboard;
mod commands;
mod compare;
mod context_menu;
mod dialog;
mod dnd;
mod file_ops;
mod focus;
mod frame;
mod keyboard;
mod menu_bar;
mod navigation;
mod palette;
mod persist;
mod second;
mod shared;
mod tab_drag;
mod tab_sessions;
mod terminal;
mod title_bar;
mod toolbar;
mod update_status;
mod window_info;

pub use archive::ExtractTo;
pub use shared::{GroupInfo, Request, Shared, TabBundle, WindowInfo};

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
    /// No animations at all ("Reduce motion: On").
    reduced_motion: bool,
    /// Software rendering without a GPU ("Reduce motion: Automatic"): functional animations run at a low frame
    /// rate, egui's own transitions (menus, collapsing) are off.
    low_frame_rate: bool,
    /// Ready shortcuts, most specific first.
    shortcuts: Vec<(KeyboardShortcut, crate::commands::Cmd)>,
    /// Menu bar shown with Alt/F10 while `always_show_menu` is off.
    menu_bar_open: bool,
    alt: keyboard::AltTracker,
    /// Tab was pressed for switching lists (taken out of egui's input by the runner, see [`App::takes_tab`]).
    pub tab_pressed: bool,
    /// Where the list's context menu opened with the keyboard (Menu key, Shift+F10) is shown.
    key_menu_at: Option<egui::Pos2>,
    /// A tab drag outside the window is reported to the runner (see [`Request::HoverTabs`]).
    hovering_tabs: bool,
    /// Ctrl+wheel movement not yet turned into a zoom step (touchpads send small deltas).
    zoom_rest: f32,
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
    find: crate::find::FindUi,
    /// Preview pane and quick look (created in [`App::setup`], they need the platform).
    preview: Option<crate::preview::Preview>,
    quick_look: Option<crate::preview::QuickLook>,
    dialog: Option<crate::dialogs::Dialog>,
    /// System additions to the title bar (Windows 11 snap layouts), set by the runner.
    pub chrome: Option<Box<dyn filemar_platform::chrome::WindowChrome>>,
    /// The system's previews in quick look (Windows preview handlers).
    pub preview_host: Option<Box<dyn filemar_platform::preview_host::PreviewHost>>,
    archive: archive::ArchiveState,
    /// Second list (dual pane) and whether it has the focus; its saved state.
    second: Option<second::SecondPane>,
    second_focused: bool,
    /// Left edge of the second list last frame (splits the navigation bar row).
    second_split: Option<f32>,
    dual_pane: filemar_core::session::DualPane,
    /// Batch rename options of the last use (the next dialog starts with them).
    rename_options: filemar_core::rename::RenameOptions,
    /// The update entry of the status bar was clicked: open the updates page.
    show_update: bool,
    compare: compare::CompareState,
    /// Full screen with the current tab only (Shift+F11): no title, menu, navigation, command or status bar.
    tab_only: bool,
    /// Border color last handed to the system (Windows 11).
    border_sent: frame::BorderSent,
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
            low_frame_rate: false,
            shortcuts: crate::commands::shortcuts_by_specificity(),
            menu_bar_open: false,
            alt: Default::default(),
            zoom_rest: 0.0,
            hovering_tabs: false,
            key_menu_at: None,
            tab_pressed: false,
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
            find: Default::default(),
            preview: None,
            quick_look: None,
            dialog: None,
            chrome: None,
            preview_host: None,
            archive: Default::default(),
            second: None,
            second_focused: false,
            second_split: None,
            dual_pane: session.dual_pane.clone(),
            rename_options: Default::default(),
            show_update: false,
            compare: Default::default(),
            tab_only: false,
            border_sent: Default::default(),
        }
    }

    /// Called once by the runner before the first frame.
    pub fn setup(&mut self, ctx: &egui::Context, shared: &Shared) {
        if let Some(fonts) = self.fonts.take() {
            ctx.set_fonts(fonts);
        }
        theme::apply(ctx, shared.settings.theme);
        // Ctrl+Plus / Ctrl+Minus are the list's zoom (views, icon sizes), not egui's scaling of the whole UI.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        apply_scroll_speed(ctx, &shared.settings);
        self.settings_version = shared.settings_version;
        self.icons = Some(Icons::new(ctx.clone(), shared.platform));
        self.watch = Some(FolderWatch::new(ctx.clone()));
        shared.network.add_context(ctx);
        self.preview = Some(crate::preview::Preview::new(shared.platform, false));
        self.quick_look = Some(crate::preview::QuickLook::new(shared.platform));
        if self.dual_pane.visible && !self.dual_pane.path.is_empty() {
            self.open_second(ctx, PathBuf::from(&self.dual_pane.path), shared);
        }
    }

    /// Called by the runner when the window gets its first renderer and whenever the renderer changes.
    pub fn set_renderer(&mut self, ctx: &egui::Context, info: RendererInfo, shared: &Shared) {
        self.reduced_motion = shared.settings.reduce_motion == ReduceMotion::On;
        self.low_frame_rate = shared.settings.reduce_motion == ReduceMotion::Automatic && info.software_only;
        // egui's own transitions (menus, collapsing headers, scroll animations) are decoration: off for both.
        let off = self.reduced_motion || self.low_frame_rate;
        ctx.all_styles_mut(|style| style.animation_time = if off { 0.0 } else { m::MOTION_FAST });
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
            dual_pane: self.dual_pane_session(),
            ..Default::default()
        }
    }

    /// Tabs dropped onto this window (from another window) at window x `x`, or added at the end.
    pub fn receive_tabs(&mut self, bundle: TabBundle, x: Option<f32>) {
        let at = x.map_or(self.tabs.tabs.len(), |x| self.tabs.bar.tab_index_at(self.tabs.tabs.len(), x));
        self.tabs.insert_bundle(bundle, at);
    }

    /// Opens `folder` in a new tab at the end and shows it.
    pub fn open_folder_tab(&mut self, folder: PathBuf) {
        let end = self.tabs.tabs.len();
        self.tabs.open(folder, Some(end), None, true);
    }

    /// A folder opened from outside (command line, another instance): activates the tab showing it, or opens one
    /// at the end, and selects `select` once the folder is read (a filter in that tab is cleared, so it shows).
    pub fn show_from_outside(&mut self, folder: PathBuf, select: Option<String>, shared: &Shared) {
        let case = shared.platform.path_case();
        let key = folder.to_string_lossy();
        let showing = |t: &crate::tabs::Tab| {
            !t.terms.shell_tab
                && case.eq(&t.list.as_ref().map_or(t.path.as_path(), |l| l.folder()).to_string_lossy(), &key)
        };
        let Some(index) = self.tabs.tabs.iter().position(showing) else {
            let end = self.tabs.tabs.len();
            let index = self.tabs.open(folder, Some(end), None, true);
            self.tabs.tabs[index].pending_select = select;
            return;
        };
        self.tabs.activate(index);
        let tab = &mut self.tabs.tabs[index];
        match tab.list.as_mut() {
            Some(list) => list.show_from_outside(folder, select, &shared.settings),
            None => tab.pending_select = select,
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        let ctx = ui.ctx().clone();
        if self.settings_version != shared.settings_version {
            self.settings_version = shared.settings_version;
            theme::apply(&ctx, shared.settings.theme);
            apply_scroll_speed(&ctx, &shared.settings);
            self.shortcuts = crate::commands::shortcuts_by_specificity();
            if let Some(info) = self.renderer.clone() {
                self.set_renderer(&ctx, info, shared);
            }
        }
        self.tabs.confirm_close = shared.settings.confirm_close_tabs;
        self.ensure_list(&ctx, shared);
        if let Some(icons) = &mut self.icons {
            icons.begin_frame();
        }
        self.file_ops_begin(&ctx, shared);
        self.clipboard_poll(&ctx, shared);
        self.archive_poll(shared);
        self.dnd_begin(&ctx, shared);
        self.sync_full_screen(&ctx);
        if !self.modal_open() {
            self.sidebar.take_keys(&ctx);
            self.terminal_keys(&ctx);
            self.handle_keyboard(&ctx, shared);
        }
        match self.palette.show(&ctx) {
            Some(palette::PaletteAction::Run(cmd)) => self.run_command(&ctx, cmd, shared),
            Some(palette::PaletteAction::Tab(index)) => {
                crate::tabs::menu::apply(
                    &mut self.tabs,
                    crate::tabs::menu::TabCmd::Activate(index),
                    &mut self.bar_actions,
                );
            }
            Some(palette::PaletteAction::Folder(path)) => {
                self.second_focused = false;
                self.go(path, shared);
            }
            Some(palette::PaletteAction::File(path)) => self.open_recent_file(path, shared),
            Some(palette::PaletteAction::Custom(index)) => self.run_custom_command(index, shared),
            None => {}
        }
        self.resize_edges(&ctx);
        let palette = theme::palette(shared.settings.theme, ui);

        if !self.tab_only {
            self.window_chrome(ui, &ctx, shared, palette);
        }
        let keyboard =
            !self.modal_open() && !self.second_focused && !self.sidebar.has_focus() && !self.terminal_has_focus(&ctx);
        let central = egui::CentralPanel::default()
            .frame(Frame::NONE.fill(palette.content))
            .show(ui, |ui| self.tab_area(ui, shared, palette, keyboard));
        // With two lists, an accent line marks the one with the focus (the second list draws its own).
        if self.second.is_some() && !self.second_focused {
            let top = central.response.rect;
            ui.painter().hline(top.x_range(), top.top() + 1.0, egui::Stroke::new(2.0, palette.accent));
        }
        let (response, focus_main) = central.inner;
        if focus_main {
            self.second_focused = false;
        }
        // After the panels: a side button pressed over the second list has just given it the focus.
        if !self.modal_open() {
            for cmd in keyboard::side_buttons(&ctx) {
                self.run_command(&ctx, cmd, shared);
            }
        }
        // The whole list area zooms, also below the last item (the list's response ends with its items).
        if let Some(larger) = self.wheel_zoom(&ctx, central.response.rect) {
            self.run_command(&ctx, crate::commands::Cmd::Zoom(larger), shared);
        }
        if let Some(response) = response {
            self.list_context_menu(&ctx, &response, shared);
        }
        self.poll_open_confirmation();
        self.quick_look_ui(&ctx, shared, palette);
        self.dialog_ui(&ctx, shared, palette);
        self.file_ops_show(&ctx, shared);
        self.dnd_end(&ctx, shared);
        self.window_border(&ctx, &shared.settings, palette);
        self.after_frame(&ctx, shared);
    }

    /// Everything around the tab's content: title bar with the tabs, menu, navigation and command bars, quick filter
    /// chips, status bar, navigation pane, preview pane and second list (hidden in "current tab only" full screen).
    fn window_chrome(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        shared: &mut Shared,
        palette: &'static theme::Palette,
    ) {
        egui::Panel::top("title_bar")
            .exact_size(m::TITLE_BAR_HEIGHT)
            .frame(Frame::NONE.fill(palette.window))
            .show_separator_line(false)
            .show(ui, |ui| self.title_bar(ui, shared));
        self.report_tab_hover(shared);
        if shared.settings.always_show_menu || self.menu_bar_open {
            egui::Panel::top("menu_bar")
                .exact_size(m::MENU_BAR_HEIGHT)
                .frame(Frame::NONE.fill(palette.layer).inner_margin(Margin::symmetric(4, 0)))
                .show(ui, |ui| self.menu_bar(ui, shared));
        }
        egui::Panel::top("nav_bar")
            .exact_size(m::NAV_BAR_HEIGHT)
            .frame(Frame::NONE.fill(palette.layer))
            .show_separator_line(false)
            .show(ui, |ui| self.nav_bar(ui, shared));
        // A shell tab has no files to act on: no command bar.
        if !self.tabs.active_tab().terms.shell_tab {
            egui::Panel::top("command_bar")
                .exact_size(m::COMMAND_BAR_HEIGHT)
                .frame(Frame::NONE.fill(palette.layer))
                .show(ui, |ui| self.command_bar(ui, shared));
        }
        self.chips_panel(ui, ctx, shared, palette);
        if shared.settings.show_status_bar {
            egui::Panel::bottom("status_bar")
                .exact_size(m::STATUS_BAR_HEIGHT)
                .frame(Frame::NONE.fill(palette.layer).inner_margin(Margin::symmetric(12, 0)))
                .show(ui, |ui| self.status_bar(ui, shared));
        }
        if std::mem::take(&mut self.show_update) {
            self.open_settings(ctx, crate::prefs::Page::Updates, shared);
        }
        if shared.settings.show_sidebar {
            let panel = egui::Panel::left("sidebar")
                .resizable(true)
                .default_size(self.sidebar_width)
                .size_range(m::SIDEBAR_MIN_WIDTH..=600.0)
                .frame(Frame::NONE.fill(palette.content))
                .show(ui, |ui| self.sidebar_ui(ui, shared));
            let width = panel.response.rect.width();
            // A click anywhere else takes the keyboard from the navigation pane.
            let outside = ctx.input(|i| {
                i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !panel.response.rect.contains(p))
            });
            if outside {
                self.sidebar.blur();
            }
            if (width - self.sidebar_width).abs() > 0.5 {
                self.sidebar_width = width;
                shared.session_dirty = true;
            }
        }
        if shared.settings.show_preview {
            self.preview_panel(ui, ctx, shared, palette);
        }
        if self.second.is_some() {
            self.second_panel(ui, shared, palette);
        }
    }

    /// The active tab's file list; returns its response and whether it was clicked.
    fn list_area(
        &mut self,
        ui: &mut egui::Ui,
        shared: &mut Shared,
        palette: &'static theme::Palette,
        keyboard: bool,
    ) -> (Option<egui::Response>, bool) {
        let tab = &mut self.tabs.tabs[self.tabs.active];
        let (Some(list), Some(icons)) = (tab.list.as_mut(), self.icons.as_mut()) else { return (None, false) };
        let owner = (tab.id, list.load_generation());
        if owner != self.icons_owner {
            self.icons_owner = owner;
            icons.new_folder();
        }
        let cut = shared.cut.as_ref();
        let settings = &mut shared.settings;
        let mut env = Env { settings, icons, palette, cut, keyboard, settings_changed: false };
        let response = ui.push_id(tab.id, |ui| list.show(ui, &mut env)).inner;
        let clicked = ui.rect_contains_pointer(ui.max_rect()) && ui.input(|i| i.pointer.any_pressed());
        if env.settings_changed {
            shared.save_settings();
        }
        (Some(response), clicked)
    }

    /// Creates the file list of the active tab when it is shown for the first time (restored tabs load lazily).
    /// Shell tabs have none.
    fn ensure_list(&mut self, ctx: &egui::Context, shared: &Shared) {
        let tab = self.tabs.active_tab_mut();
        if tab.list.is_none() && !tab.terms.shell_tab {
            let locations = shared.locations.clone();
            let list =
                FileList::new(shared.platform, ctx.clone(), tab.path.clone(), &shared.settings, locations, tab.view);
            tab.list = Some(list);
            if let (Some(list), Some(name)) = (tab.list.as_mut(), tab.pending_select.take()) {
                list.reselect_names(vec![name]);
            }
        }
    }

    /// The preview pane right of the list (resizable, width saved in the settings).
    fn preview_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, shared: &mut Shared, p: &theme::Palette) {
        let target = self.list().and_then(|l| l.current_item());
        let Some(preview) = self.preview.as_mut() else { return };
        preview.set_target(ctx, target);
        let width = if shared.settings.preview_width > 0.0 { shared.settings.preview_width } else { m::PREVIEW_WIDTH };
        let panel = egui::Panel::right("preview")
            .resizable(true)
            .default_size(width)
            .size_range(m::PREVIEW_MIN_WIDTH..=900.0)
            .frame(Frame::NONE.fill(p.content))
            .show(ui, |ui| preview.pane(ui, p));
        let width = panel.response.rect.width();
        if (width - shared.settings.preview_width).abs() > 0.5 && !ui.input(|i| i.pointer.any_down()) {
            shared.settings.preview_width = width;
            shared.save_settings();
        }
    }

    fn quick_look_ui(&mut self, ctx: &egui::Context, shared: &mut Shared, p: &'static theme::Palette) {
        let target = self.list().and_then(|l| l.current_item());
        let Some(q) = self.quick_look.as_mut() else { return };
        // The selection went away (folder changed, Esc in the list): nothing left to show.
        if q.open && target.is_none() {
            q.open = false;
        }
        match q.show(ctx, target, p, self.reduced_motion, self.preview_host.as_mut()) {
            Some(crate::preview::quick_look::QuickLookAction::Close) => q.open = false,
            Some(crate::preview::quick_look::QuickLookAction::Open) => {
                q.open = false;
                self.run_command(ctx, crate::commands::Cmd::Open, shared);
            }
            None => {}
        }
    }

    /// The quick filter chips below the navigation bar, sliding in while the search box or a filter is used.
    fn chips_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, shared: &mut Shared, p: &theme::Palette) {
        let wanted = self.tabs.active_list().is_some_and(|l| self.find.wants_bar(ctx, l));
        let time = if self.reduced_motion { 0.0 } else { m::MOTION_MOVE };
        let t = ctx.animate_bool_with_time(egui::Id::unique("chips_bar"), wanted, time);
        self.find.bar_was_shown = t > 0.0;
        if t <= 0.0 {
            self.find.bar_hovered = false;
            return;
        }
        egui::Panel::top("chips_bar")
            .exact_size(m::CHIPS_BAR_HEIGHT * t)
            .frame(Frame::NONE.fill(p.layer))
            .show_separator_line(false)
            .show(ui, |ui| {
                let Some(list) = self.tabs.active_list_mut() else { return };
                crate::find::chips_bar(ui, list, &mut self.find, &shared.settings);
            });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui, shared: &Shared) {
        let palette = theme::palette(shared.settings.theme, ui);
        self.status_bar_handle(ui);
        ui.horizontal_centered(|ui| {
            let font = egui::TextStyle::Small.resolve(ui.style());
            if let Some(list) = self.tabs.active_list() {
                list.status_bar(ui, palette);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(m::RESIZE_GRIP - 8.0);
                if let Some(info) = &self.renderer {
                    ui.label(egui::RichText::new(&info.name).font(font).weak());
                }
                ui.add_space(12.0);
                self.show_update |= self.update_status(ui, shared);
                self.ops_status(ui, shared);
            });
        });
        self.resize_grip(ui, palette);
    }
}

/// A mouse wheel notch scrolls `scroll_lines` list rows (touchpads scroll by their own distance).
fn apply_scroll_speed(ctx: &egui::Context, settings: &filemar_core::settings::Settings) {
    let speed = settings.scroll_lines as f32 * m::LIST_ROW_HEIGHT;
    ctx.options_mut(|o| o.input_options.line_scroll_speed = speed);
}
