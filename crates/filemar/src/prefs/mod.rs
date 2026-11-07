//! The settings window (Tools → Settings, Ctrl+,): pages on the left, a search box across all pages, changes take
//! effect at once (no OK/Cancel – every setting shows its state and can be switched back). F1 opens it on the
//! keyboard shortcuts page, Help → About on the about page.

mod about;
mod autostart;
mod backup;
mod custom;
mod groups;
mod pages;
mod pinned;
mod rows;
mod shortcuts;
mod updates;

use crate::app::Shared;
use crate::theme::{Palette, metrics as m};
use egui::{Align2, Rect, RichText, Sense, Ui, UiBuilder, vec2};
use filemar_core::i18n::t;
use rows::Rows;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Appearance,
    Files,
    Shell,
    Windows,
    Shortcuts,
    Groups,
    Commands,
    Updates,
    About,
}

/// The parts of the window the settings work on directly (the tab groups page).
pub struct WindowParts<'a> {
    pub tabs: &'a mut crate::tabs::Tabs,
    pub out: &'a mut Vec<crate::tabs::bar::BarAction>,
    /// Session id of the window.
    pub id: &'a str,
}

impl Page {
    const ALL: [Page; 10] = [
        Page::General,
        Page::Appearance,
        Page::Files,
        Page::Groups,
        Page::Commands,
        Page::Shell,
        Page::Windows,
        Page::Shortcuts,
        Page::Updates,
        Page::About,
    ];

    fn title(self) -> &'static str {
        t(match self {
            Page::General => "General",
            Page::Appearance => "Appearance",
            Page::Files => "Files and folders",
            Page::Shell => "Shell",
            Page::Windows => "Windows and tray",
            Page::Groups => "Tab groups",
            Page::Commands => "Custom commands",
            Page::Shortcuts => "Keyboard shortcuts",
            Page::Updates => "Updates",
            Page::About => "About filemar",
        })
    }
}

pub struct SettingsDialog {
    page: Page,
    search: String,
    focus_search: bool,
    shortcuts: shortcuts::Editor,
    groups: groups::GroupsPage,
    custom: custom::CustomPage,
    backup: backup::Backup,
    pinned: pinned::PinnedPage,
    autostart: autostart::OsSwitch,
    default_fm: autostart::OsSwitch,
    /// Name of the window's renderer (about page).
    renderer: String,
    /// Esc of this frame belonged to the recorder or the search box: the window stays open.
    hold_esc: bool,
}

impl SettingsDialog {
    pub fn open(page: Page, ctx: &egui::Context, shared: &Shared, renderer: String) -> Self {
        Self {
            page,
            search: String::new(),
            focus_search: page != Page::Shortcuts,
            shortcuts: Default::default(),
            groups: Default::default(),
            custom: Default::default(),
            backup: Default::default(),
            pinned: Default::default(),
            autostart: autostart::autostart(ctx, shared.platform),
            default_fm: autostart::default_file_manager(ctx, shared.platform),
            renderer,
            hold_esc: false,
        }
    }

    /// Shows the page `page` (the window is already open).
    pub fn show_page(&mut self, page: Page) {
        self.page = page;
        self.search.clear();
    }

    /// True while a shortcut is being recorded: Esc belongs to the recorder then, not to the window.
    pub fn captures_keys(&self) -> bool {
        self.hold_esc || self.shortcuts.recording()
    }

    /// Draws the window; returns true when it should close.
    pub fn ui(&mut self, ui: &mut Ui, shared: &mut Shared, win: WindowParts, p: &'static Palette) -> bool {
        let mut win = win;
        self.autostart.poll();
        self.default_fm.poll();
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        self.hold_esc = esc && (self.shortcuts.recording() || !self.search.is_empty());
        let screen = ui.ctx().content_rect();
        let size = vec2(m::SETTINGS_WIDTH.min(screen.width() - 96.0), m::SETTINGS_HEIGHT.min(screen.height() - 96.0));
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let footer = m::CONTROL_HEIGHT + 12.0;
        let nav = Rect::from_min_size(rect.min, vec2(m::SETTINGS_NAV_WIDTH, rect.height()));
        let content = Rect::from_min_max(nav.right_top() + vec2(20.0, 0.0), rect.right_bottom() - vec2(0.0, footer));
        let divider_x = nav.right() + 8.0;
        ui.painter().vline(divider_x, rect.y_range(), egui::Stroke::new(1.0, p.divider));

        ui.scope_builder(UiBuilder::new().max_rect(nav), |ui| self.nav_ui(ui, p));
        ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
            egui::ScrollArea::vertical().id_salt(("settings_page", self.page as u8)).auto_shrink(false).show(ui, |ui| {
                ui.set_width(ui.available_width() - 12.0);
                // Room for the section cards, which reach this far beyond the rows.
                let pad = m::SETTINGS_CARD_PAD as i8;
                egui::Frame::NONE.inner_margin(egui::Margin { left: pad, right: pad, top: 0, bottom: pad }).show(
                    ui,
                    |ui| {
                        // Unchecked boxes need an outline to be seen on the cards.
                        ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0, p.text_tertiary);
                        self.pages_ui(ui, shared, &mut win, p);
                    },
                );
            })
        });
        let footer_rect = Rect::from_min_max(rect.left_bottom() - vec2(-divider_x + rect.left(), footer), rect.max);
        let mut close = false;
        ui.scope_builder(UiBuilder::new().max_rect(footer_rect), |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Max), |ui| {
                let button = egui::Button::new(t("Close")).min_size(vec2(96.0, m::CONTROL_HEIGHT));
                close = ui.add(button).clicked();
                ui.label(RichText::new(t("Changes take effect immediately.")).small().color(p.text_secondary));
            });
        });
        close
    }

    fn nav_ui(&mut self, ui: &mut Ui, p: &'static Palette) {
        let search = egui::TextEdit::singleline(&mut self.search)
            .hint_text(t("Find in settings"))
            .desired_width(f32::INFINITY)
            .min_size(vec2(0.0, m::CONTROL_HEIGHT - 4.0));
        let response = ui.add(search);
        if std::mem::take(&mut self.focus_search) {
            response.request_focus();
        }
        if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) && !self.search.is_empty() {
            self.search.clear();
        }
        ui.add_space(8.0);
        let searching = !self.search.trim().is_empty();
        for page in Page::ALL {
            let selected = !searching && page == self.page;
            let (rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), m::MENU_ITEM_HEIGHT + 4.0), Sense::click());
            let visuals = ui.visuals();
            let fill = if selected {
                Some(visuals.widgets.hovered.weak_bg_fill)
            } else if resp.is_pointer_button_down_on() {
                Some(visuals.widgets.active.weak_bg_fill)
            } else if resp.hovered() {
                Some(visuals.widgets.inactive.weak_bg_fill)
            } else {
                None
            };
            if let Some(fill) = fill {
                ui.painter().rect_filled(rect, m::RADIUS_CONTROL, fill);
            }
            if selected {
                // Fluent navigation view: a short accent pill marks the current page.
                let pill = Rect::from_center_size(rect.left_center() + vec2(1.5, 0.0), vec2(3.0, 16.0));
                ui.painter().rect_filled(pill, 2.0, p.accent);
            }
            let font = egui::TextStyle::Body.resolve(ui.style());
            let color = if selected { p.text } else { p.text_secondary };
            ui.painter().text(rect.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, page.title(), font, color);
            if resp.clicked() {
                self.show_page(page);
                // The list above was drawn with the old page selected.
                ui.ctx().request_repaint();
            }
        }
    }

    fn pages_ui(&mut self, ui: &mut Ui, shared: &mut Shared, win: &mut WindowParts, p: &'static Palette) {
        let filter = self.search.trim().to_lowercase();
        let mut rows = Rows::new(&filter, p);
        if rows.searching() {
            for page in Page::ALL {
                self.page_ui(page, &mut rows, ui, shared, win);
            }
            if rows.shown == 0 {
                ui.add_space(24.0);
                let text = filemar_core::tf!("No settings match “{}”.", self.search.trim());
                ui.label(RichText::new(text).color(p.text_secondary));
            }
        } else {
            self.page_ui(self.page, &mut rows, ui, shared, win);
        }
        rows.finish(ui);
    }

    fn page_ui(&mut self, page: Page, r: &mut Rows, ui: &mut Ui, shared: &mut Shared, win: &mut WindowParts) {
        r.page(ui, page.title());
        let changed = match page {
            Page::General => pages::general(r, ui, shared, &mut self.autostart, &mut self.default_fm),
            Page::Appearance => pages::appearance(r, ui, shared),
            Page::Files => pages::files(r, ui, shared) | self.pinned.ui(r, ui, shared),
            Page::Shell => pages::shell(r, ui, shared),
            Page::Windows => pages::windows(r, ui, shared),
            Page::Shortcuts => self.shortcuts.ui(r, ui, shared),
            Page::Updates => updates::ui(r, ui, shared),
            Page::Commands => self.custom.ui(r, ui, shared),
            Page::Groups => {
                self.groups.ui(r, ui, shared, win);
                false
            }
            Page::About => about::ui(r, ui, shared, &self.renderer) | self.backup.ui(r, ui, shared),
        };
        if changed {
            shared.save_settings();
        }
    }
}
