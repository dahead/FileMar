//! One frame of the file list: geometry for the current view, the scroll area with the visible rows, the column
//! header (details), the rubber band, inline rename, and the status bar text.

use super::layout::Layout;
use super::{Env, FileList, columns, details, drag, grid, keys, pointer, rename};
use crate::theme::metrics as m;
use egui::{Align2, Rect, ScrollArea, Sense, Ui, Vec2, scroll_area::ScrollSource, vec2};
use filemar_core::i18n::t;
use filemar_core::settings::ViewMode;

/// Where the content of the scroll area is on screen in this frame.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub layout: Layout,
    /// Screen position of the content origin.
    pub origin: egui::Pos2,
    /// Visible part of the content, in content coordinates.
    pub viewport: Rect,
    /// Visible part on screen, without the sticky header.
    pub clip: Rect,
}

impl Frame {
    pub fn screen_rect(&self, r: Rect) -> Rect {
        r.translate(self.origin.to_vec2())
    }
}

/// Cell size of the icon views for an icon of `icon` points.
pub(super) fn icon_cell(icon: f32) -> Vec2 {
    vec2(icon + m::ICON_CELL_EXTRA_WIDTH, icon + m::ICON_CELL_TEXT_HEIGHT)
}

impl FileList {
    /// Draws the list; returns the response of its content area (for the context menu).
    pub fn show(&mut self, ui: &mut Ui, env: &mut Env) -> egui::Response {
        self.reload_if_stale();
        self.receive(env.settings);
        self.receive_search();
        self.poll_find(ui.input(|i| i.time), env.settings);
        self.sync_settings(env.settings);
        self.sync_cut(env.cut);
        let available = ui.available_size();
        let cloud = self.is_cloud();
        let layout = match self.mode {
            ViewMode::Details => {
                let search = self.search_scope();
                let git = self.git_status().is_some();
                columns::arrange(&mut self.header, env.settings, cloud, git, search);
                Layout::details(self.header.total_width())
            }
            ViewMode::List => Layout::list(available),
            ViewMode::Tiles => Layout::grid(vec2(m::TILE_WIDTH, m::TILE_HEIGHT), available),
            ViewMode::MediumIcons => Layout::grid(icon_cell(m::MEDIUM_ICON), available),
            ViewMode::LargeIcons => Layout::grid(icon_cell(env.settings.large_icon_size as f32), available),
        };
        self.layout = layout;
        self.viewport = available;
        if self.rename.is_none() && env.keyboard {
            keys::handle(self, ui, env);
        }

        let mut area = ScrollArea::both()
            .id_salt("file_list")
            .auto_shrink(false)
            .scroll_source(ScrollSource::SCROLL_BAR | ScrollSource::MOUSE_WHEEL);
        if let Some(offset) = self.scroll_reset.take() {
            area = area.scroll_offset(offset);
        }
        let output = area.show_viewport(ui, |ui, viewport| {
            let n = self.view.len();
            let size = layout.content_size(n, available);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
            let mut clip = ui.clip_rect();
            if self.mode == ViewMode::Details {
                clip.min.y += m::LIST_HEADER_HEIGHT;
            }
            let frame = Frame { layout, origin: rect.min, viewport, clip };
            self.origin = rect.min;
            pointer::handle(self, ui, &response, &frame, env);
            drag::drop_target(self, ui, &frame);
            if let Some(item) = self.scroll_to.take()
                && let Some(row) = super::selection::row_of(&self.view, item)
            {
                let mut target = frame.screen_rect(layout.item_rect(row));
                if self.mode == ViewMode::Details {
                    target.min.y -= m::LIST_HEADER_HEIGHT;
                }
                ui.scroll_to_rect(target, None);
            }
            match self.mode {
                ViewMode::Details => details::paint(self, ui, &frame, env),
                _ => grid::paint(self, ui, &frame, env),
            }
            pointer::paint_band(self, ui, &frame, env.palette);
            if self.mode == ViewMode::Details {
                columns::header(self, ui, &frame, env);
            }
            if self.rename.is_some() {
                rename::show(self, ui, &frame, env);
            }
            self.empty_message(ui, &frame, env);
            response
        });
        self.scroll_offset = output.state.clamped_offset();
        output.inner
    }

    fn empty_message(&self, ui: &Ui, frame: &Frame, env: &Env) {
        if !self.view.is_empty() || self.is_loading() {
            return;
        }
        let text = match &self.error {
            Some(e) => e.as_str(),
            None if self.is_search_running() => t("Searching …"),
            None if self.search.is_some() => t("No results. Try a shorter text or another scope."),
            None if self.is_filtered() => t("No items match the filter."),
            None => t("This folder is empty."),
        };
        let color = if self.error.is_some() { ui.visuals().error_fg_color } else { env.palette.text_tertiary };
        let pos = frame.clip.center_top() + vec2(0.0, 48.0);
        let font = egui::TextStyle::Body.resolve(ui.style());
        ui.painter().text(pos, Align2::CENTER_TOP, text, font, color);
    }

    /// Status bar text: item count, selection with total size, loading state, last message.
    pub fn status_bar(&self, ui: &mut Ui, palette: &crate::theme::Palette) {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let mut text = String::new();
        super::format::thousands(self.view.len() as u64, &mut text);
        text.push_str(t(if self.view.len() == 1 { " item" } else { " items" }));
        if self.is_loading() {
            text.push_str(t("  ·  loading …"));
        }
        let count = self.sel.count();
        if count > 0 {
            text.push_str("  ·  ");
            super::format::thousands(count as u64, &mut text);
            text.push_str(t(" selected"));
            let mut bytes = 0u64;
            let mut files = 0usize;
            for item in self.sel.in_order(&self.view) {
                let it = self.listing.item(item as usize);
                if !it.is_dir() {
                    bytes += it.size;
                    files += 1;
                }
            }
            if files > 0 {
                let mut size = String::new();
                super::format::size_human(bytes, &mut size);
                text.push_str("  ·  ");
                text.push_str(&size);
            }
        }
        if let Some(disk) = self.disk {
            let mut free = String::new();
            super::format::size_human(disk.free, &mut free);
            text.push_str("  ·  ");
            text.push_str(&free);
            text.push_str(t(" free"));
        }
        self.compare_summary(&mut text);
        if let Some(git) = self.git_status().filter(|g| !g.branch.is_empty()) {
            text.push_str("  ·  ");
            text.push_str(&filemar_core::tf!("Git: {}", git.branch));
            if !git.tracking.is_empty() {
                text.push_str(" (");
                text.push_str(&git.tracking);
                text.push(')');
            }
        }
        ui.label(egui::RichText::new(text).font(font.clone()).color(palette.text_secondary));
        if let Some((message, error)) = &self.message {
            let color = if *error { ui.visuals().error_fg_color } else { palette.text_secondary };
            ui.label(egui::RichText::new(message).font(font).color(color));
        }
    }
}

impl FileList {
    /// Number of shown items and the first `n` of them (name, is folder) in display order, for the tab preview.
    pub fn preview_items(&self, n: usize) -> (usize, impl Iterator<Item = (&str, bool)>) {
        let items =
            self.view.iter().take(n).map(|&i| (self.listing.name(i as usize), self.listing.item(i as usize).is_dir()));
        (self.view.len(), items)
    }
}
