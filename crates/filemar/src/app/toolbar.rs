//! The command bar below the address row, laid out like FileMan's toolbar. Left: New ▾, cut, copy, paste, rename,
//! delete, Sort ▾, View ▾ and the custom commands marked "Show as a button". Right: quick filters, favorite and
//! hidden-items toggles, the shell button with its menu, and the settings. Every button runs a registry command, so
//! enabled and checked states are the same as in the menus.

use super::menu_bar::{ShellPick, shell_menus};
use super::{App, Shared};
use crate::commands::{Cmd, Command, Menu};
use crate::theme::{self, metrics as m};
use crate::toolbar::{self, Glyph, Item};
use egui::{Rect, Ui, pos2, vec2};
use filemar_core::i18n::t;
use filemar_core::listing::sort::SortKey;
use filemar_core::settings::ViewMode;

/// What a click in the command bar asks for (applied after drawing, when `self` is free again).
enum BarAction {
    Run(Cmd),
    Custom(usize),
    Shell(ShellPick),
    QuickFilters,
}

const NEW_MENU: &[Option<Cmd>] =
    &[Some(Cmd::NewFolder), Some(Cmd::NewTextDocument), None, Some(Cmd::NewTab), Some(Cmd::NewWindow)];
const SORT_MENU: &[Option<Cmd>] = &[
    Some(Cmd::SortBy(SortKey::Name)),
    Some(Cmd::SortBy(SortKey::Modified)),
    Some(Cmd::SortBy(SortKey::Type)),
    Some(Cmd::SortBy(SortKey::Size)),
    Some(Cmd::SortBy(SortKey::Created)),
    None,
    Some(Cmd::SortDescending(false)),
    Some(Cmd::SortDescending(true)),
    None,
    Some(Cmd::CalculateFolderSizes),
];
const VIEW_MENU: &[Option<Cmd>] = &[
    Some(Cmd::View(ViewMode::Details)),
    Some(Cmd::View(ViewMode::List)),
    Some(Cmd::View(ViewMode::Tiles)),
    Some(Cmd::View(ViewMode::MediumIcons)),
    Some(Cmd::View(ViewMode::LargeIcons)),
    None,
    Some(Cmd::HiddenItems),
    Some(Cmd::ShowThumbnails),
    None,
    Some(Cmd::Sidebar),
    Some(Cmd::StatusBar),
    Some(Cmd::PreviewPane),
    Some(Cmd::SecondList),
    Some(Cmd::CompareLists),
];

impl App {
    pub(super) fn command_bar(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let ctx = ui.ctx().clone();
        let p = theme::palette(shared.settings.theme, ui);
        let full = ui.max_rect();
        let cy = full.center().y;
        let compact = full.width() < m::COMMAND_BAR_COMPACT;
        let mut action = None;

        // ---- Right side first (it never shrinks), placed from the right edge.
        let mut right = full.right() - 8.0;
        let item = Item::icon("settings", Glyph::Gear);
        let r = from_right(&mut right, item.width(ui), cy);
        let resp = toolbar::button(ui, r, &item, p).on_hover_text(toolbar::tooltip(t("Settings"), Some(Cmd::Settings)));
        if resp.clicked() {
            action = Some(BarAction::Run(Cmd::Settings));
        }
        // The shell button and its narrow menu arrow stand together.
        let item = Item::icon("shell_menu", Glyph::Chevron);
        let r = from_right(&mut right, m::TOOL_CHEVRON + 4.0, cy);
        right += 2.0;
        let resp =
            toolbar::button(ui, r, &item, p).on_hover_text(t("Shell menu: open a shell, as a tab, default shell"));
        egui::Popup::menu(&resp).width(m::MENU_MIN_WIDTH).show(|ui| {
            let mut clicked = None;
            self.menu_items(ui, &ctx, shared, Menu::Shell, &mut clicked);
            let mut pick = None;
            shell_menus(ui, shared, &mut pick);
            if let Some(cmd) = clicked {
                action = Some(BarAction::Run(cmd));
            }
            if let Some(pick) = pick {
                action = Some(BarAction::Shell(pick));
                ui.close();
            }
        });
        let toggles = [
            ("shell", Glyph::Terminal, Cmd::ToggleShell, "Show or hide the shell"),
            ("hidden", Glyph::Eye, Cmd::HiddenItems, "Show hidden items"),
            ("favorite", Glyph::Star, Cmd::ToggleFavorite, "Add to favorites"),
        ];
        for (id, glyph, cmd, tip) in toggles {
            let checked = cmd != Cmd::ToggleShell && self.command_checked(&ctx, cmd, shared) == Some(true);
            let item = Item::icon(id, glyph).checked(checked).enabled(self.command_enabled(cmd, shared));
            let r = from_right(&mut right, item.width(ui), cy);
            if toolbar::button(ui, r, &item, p).on_hover_text(toolbar::tooltip(t(tip), Some(cmd))).clicked() {
                action = Some(BarAction::Run(cmd));
            }
        }
        right -= 5.0;
        toolbar::divider(ui, right, cy, p);
        right -= 7.0;
        let filtered = self.tabs.active_list().is_some_and(|l| !l.find().quick.is_empty());
        let item = Item::icon("quick_filters", Glyph::Filter).dropdown().checked(self.find.bar_pinned || filtered);
        let r = from_right(&mut right, item.width(ui), cy);
        if toolbar::button(ui, r, &item, p).on_hover_text(t("Quick filters: size, date, type")).clicked() {
            action = Some(BarAction::QuickFilters);
        }

        // ---- Left side, clipped where it meets the right side.
        let left_area = full.with_max_x(right - 4.0);
        let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_area));
        let ui = &mut left_ui;
        ui.set_clip_rect(left_area);
        let mut x = full.left() + 6.0;
        let mut item = Item::icon("new", Glyph::New).dropdown();
        item.label = (!compact).then(|| t("New"));
        let r = from_left(&mut x, item.width(ui), cy);
        let resp = toolbar::button(ui, r, &item, p).on_hover_text(t("New: folder, text document, tab, window"));
        self.command_menu(&ctx, &resp, NEW_MENU, shared, &mut action);
        x += 5.0;
        toolbar::divider(ui, x, cy, p);
        x += 7.0;
        let edits = [
            ("cut", Glyph::Cut, Cmd::Cut),
            ("copy", Glyph::Copy, Cmd::Copy),
            ("paste", Glyph::Paste, Cmd::Paste),
            ("rename", Glyph::Rename, Cmd::Rename),
            ("delete", Glyph::Delete, Cmd::Delete),
        ];
        for (id, glyph, cmd) in edits {
            let item = Item::icon(id, glyph).enabled(self.command_enabled(cmd, shared));
            let r = from_left(&mut x, item.width(ui), cy);
            let tip = toolbar::tooltip(Command::get(cmd).text(), Some(cmd));
            if toolbar::button(ui, r, &item, p).on_hover_text(tip).clicked() {
                action = Some(BarAction::Run(cmd));
            }
        }
        x += 5.0;
        toolbar::divider(ui, x, cy, p);
        x += 7.0;
        for (id, glyph, label, entries) in
            [("sort", Glyph::Sort, "Sort", SORT_MENU), ("view", Glyph::View, "View", VIEW_MENU)]
        {
            let mut item = Item::icon(id, glyph).dropdown();
            item.label = (!compact).then(|| t(label));
            let r = from_left(&mut x, item.width(ui), cy);
            let tip = if id == "view" { t("View (Ctrl+mouse wheel)") } else { t("Sort") };
            let resp = toolbar::button(ui, r, &item, p).on_hover_text(tip);
            self.command_menu(&ctx, &resp, entries, shared, &mut action);
        }
        self.custom_buttons(ui, &mut x, cy, shared, p, &mut action);

        match action {
            Some(BarAction::Run(cmd)) => self.run_command(&ctx, cmd, shared),
            Some(BarAction::Custom(index)) => self.run_custom_command(index, shared),
            Some(BarAction::Shell(pick)) => self.apply_shell_pick(&ctx, pick, shared),
            Some(BarAction::QuickFilters) => self.find.bar_pinned = !self.find.bar_pinned,
            None => {}
        }
    }

    /// The drop-down of New, Sort or View: registry commands with check marks, `None` = separator.
    fn command_menu(
        &self,
        ctx: &egui::Context,
        resp: &egui::Response,
        entries: &[Option<Cmd>],
        shared: &Shared,
        action: &mut Option<BarAction>,
    ) {
        egui::Popup::menu(resp).width(m::MENU_MIN_WIDTH).show(|ui| {
            let mut clicked = None;
            for entry in entries {
                match entry {
                    Some(cmd) if Command::get(*cmd).shown() => {
                        self.menu_item(ui, ctx, shared, Command::get(*cmd), true, &mut clicked);
                    }
                    Some(_) => {}
                    None => {
                        ui.separator();
                    }
                }
            }
            if let Some(cmd) = clicked {
                *action = Some(BarAction::Run(cmd));
            }
        });
    }

    /// Custom commands marked "Show as a button": the program's icon (its name when there is none).
    fn custom_buttons(
        &mut self,
        ui: &mut Ui,
        x: &mut f32,
        cy: f32,
        shared: &Shared,
        p: &theme::Palette,
        action: &mut Option<BarAction>,
    ) {
        let commands = &shared.settings.custom_commands;
        if !commands.iter().any(|c| c.on_toolbar && !c.program.trim().is_empty()) {
            return;
        }
        let px = (m::ICON_SMALL * ui.ctx().pixels_per_point()).round() as u32;
        for (i, command) in commands.iter().enumerate() {
            if !command.on_toolbar || command.program.trim().is_empty() {
                continue;
            }
            let program = std::path::Path::new(command.program.trim());
            let icon = self.icons.as_mut().and_then(|icons| match (program.parent(), program.file_name()) {
                (Some(dir), Some(name)) if program.is_absolute() => icons.item_icon(dir, name, px),
                _ => {
                    let ext = program.extension().and_then(|e| e.to_str()).unwrap_or("exe");
                    icons.type_icon(ext, false, px)
                }
            });
            let enabled = self.list().is_some_and(|l| l.custom_applies(command));
            let id = format!("custom{i}");
            let mut item = Item::icon(&id, Glyph::New).enabled(enabled);
            item.glyph = None;
            match icon {
                Some(icon) => item.image = Some(icon.id),
                None => item.label = Some(&command.name),
            }
            let r = from_left(x, item.width(ui), cy);
            if toolbar::button(ui, r, &item, p).on_hover_text(&command.name).clicked() {
                *action = Some(BarAction::Custom(i));
            }
        }
    }
}

/// The next button slot of width `w`, left to right from `x`.
fn from_left(x: &mut f32, w: f32, cy: f32) -> Rect {
    let r = Rect::from_min_size(pos2(*x, cy - m::TOOL_BUTTON / 2.0), vec2(w, m::TOOL_BUTTON));
    *x += w + 2.0;
    r
}

/// The next button slot of width `w`, right to left from `right`.
fn from_right(right: &mut f32, w: f32, cy: f32) -> Rect {
    *right -= w;
    let r = Rect::from_min_size(pos2(*right, cy - m::TOOL_BUTTON / 2.0), vec2(w, m::TOOL_BUTTON));
    *right -= 2.0;
    r
}
