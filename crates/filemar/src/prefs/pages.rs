//! The settings pages. Each returns true when it changed a setting (the window then saves and every window
//! follows). Labels of choices that are also commands (themes, views, sort keys) come from the command registry,
//! so menus and settings always use the same words.

use super::autostart::OsSwitch;
use super::rows::{Rows, label_column};
use crate::app::Shared;
use crate::commands::{Cmd, Command};
use crate::theme::{self, metrics as m};
use egui::{Rect, Sense, Stroke, Ui, vec2};
use filemar_core::i18n::{Language, t};
use filemar_core::listing::sort::SortKey;
use filemar_core::settings::{Column, ReduceMotion, RendererChoice, Theme, ViewMode};

const THEMES: [Theme; 11] = [
    Theme::System,
    Theme::Light,
    Theme::Dark,
    Theme::Graphite,
    Theme::Midnight,
    Theme::Slate,
    Theme::Sand,
    Theme::Sage,
    Theme::Cyberpunk,
    Theme::Neon,
    Theme::Miami,
];

pub fn general(
    r: &mut Rows,
    ui: &mut Ui,
    shared: &mut Shared,
    autostart: &mut OsSwitch,
    default_fm: &mut OsSwitch,
) -> bool {
    let s = &mut shared.settings;
    let mut changed = false;
    r.section(ui, t("Startup"));
    changed |= r.toggle(ui, t("Restore open windows and tabs"), "", &mut s.restore_tabs);
    let label = t("Start filemar when you sign in");
    os_switch(r, ui, autostart, label, "", t("Could not change the autostart entry: {}"));
    let label = t("Open folders with filemar");
    let help = t("Folders and drives open in filemar instead of the system's file manager. Can be undone at any time.");
    os_switch(r, ui, default_fm, label, help, t("Could not change the folder association: {}"));

    r.section(ui, t("Language"));
    let system = Language::from_code(&shared.system_language).native_name();
    let follow = filemar_core::tf!("Use system setting ({})", system);
    let mut code: &str = match s.language.as_str() {
        "en" => "en",
        "de" => "de",
        _ => "",
    };
    let options =
        [("", follow.as_str()), ("en", Language::English.native_name()), ("de", Language::German.native_name())];
    if r.choice(ui, t("Language of filemar"), "", &mut code, &options) {
        s.language = code.to_owned();
        changed = true;
    }
    changed
}

pub fn appearance(r: &mut Rows, ui: &mut Ui, shared: &mut Shared) -> bool {
    let s = &mut shared.settings;
    let mut changed = false;
    r.section(ui, t("Theme"));
    let names: Vec<&str> = THEMES.iter().map(|&th| Command::get(Cmd::Theme(th)).text()).collect();
    let mut texts = names.clone();
    texts.extend([t("Theme"), t("Colors")]);
    if r.visible(ui, &texts) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
            for (&th, name) in THEMES.iter().zip(&names) {
                if theme_card(ui, th, name, s.theme == th, r.palette) && s.theme != th {
                    s.theme = th;
                    changed = true;
                }
            }
        });
    }

    r.section(ui, t("Menu bar"));
    changed |= r.toggle(
        ui,
        Command::get(Cmd::AlwaysShowMenuBar).text(),
        t("Otherwise Alt or F10 shows it. Every function of filemar is in the menu bar."),
        &mut s.always_show_menu,
    );

    r.section(ui, t("Motion and rendering"));
    let motion = [
        (ReduceMotion::Automatic, t("Automatic (fewer frames without a graphics card)")),
        (ReduceMotion::On, t("On")),
        (ReduceMotion::Off, t("Off")),
    ];
    changed |= r.choice(
        ui,
        t("Reduce motion"),
        t("On skips animations such as tabs sliding aside and groups collapsing. Automatic keeps them without a graphics card, at 20 frames per second, and turns off menu effects."),
        &mut s.reduce_motion,
        &motion,
    );
    let renderers = [
        (RendererChoice::Automatic, t("Automatic")),
        (RendererChoice::Cpu, t("Processor (CPU)")),
        (RendererChoice::Gpu, t("Graphics card (GPU)")),
    ];
    changed |= r.choice(
        ui,
        t("Renderer"),
        t("Automatic starts on the processor and switches to a real graphics card when there is one. Takes effect after restarting filemar."),
        &mut s.renderer,
        &renderers,
    );
    changed
}

/// A small picture of the theme: title bar, sidebar, list with an accent selection; "System" is half light, half
/// dark. Returns true when clicked.
fn theme_card(ui: &mut Ui, th: Theme, name: &str, selected: bool, p: &theme::Palette) -> bool {
    let size = vec2(m::THEME_CARD_WIDTH, m::THEME_CARD_HEIGHT + 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let card = Rect::from_min_size(rect.min, vec2(m::THEME_CARD_WIDTH, m::THEME_CARD_HEIGHT));
    let painter = ui.painter();
    let halves: [(&theme::Palette, Rect); 2] = match theme::palettes::of(th) {
        Some(pal) => [(pal, card), (pal, Rect::NOTHING)],
        None => {
            let mid = card.center().x;
            let (l, d) = (Rect::from_min_max(card.min, egui::pos2(mid, card.max.y)), card);
            [
                (theme::palettes::light(), l),
                (theme::palettes::dark(), Rect::from_min_max(egui::pos2(mid, d.min.y), d.max)),
            ]
        }
    };
    for (pal, part) in halves {
        if part == Rect::NOTHING {
            continue;
        }
        let clip = painter.with_clip_rect(part);
        clip.rect_filled(card, m::RADIUS_CONTROL, pal.window);
        let body = Rect::from_min_max(card.min + vec2(0.0, 14.0), card.max);
        clip.rect_filled(body, 0.0, pal.layer);
        let list = Rect::from_min_max(body.min + vec2(34.0, 0.0), body.max);
        clip.rect_filled(list, 0.0, pal.content);
        for (i, w) in [52.0, 70.0, 44.0].into_iter().enumerate() {
            let y = list.min.y + 10.0 + i as f32 * 14.0;
            let row = Rect::from_min_size(egui::pos2(list.min.x + 8.0, y), vec2(w, 8.0));
            if i == 1 {
                clip.rect_filled(row.expand2(vec2(4.0, 3.0)), 2.0, pal.accent.gamma_multiply(0.45));
            }
            clip.rect_filled(row, 2.0, pal.text_secondary.gamma_multiply(0.7));
        }
        clip.circle_filled(card.min + vec2(10.0, 7.0), 3.0, pal.accent);
    }
    let stroke = if selected {
        Stroke::new(2.0, p.accent)
    } else if resp.hovered() {
        Stroke::new(1.0, theme::mix(p.divider, p.text, 0.4))
    } else {
        Stroke::new(1.0, p.divider)
    };
    painter.rect_stroke(card, m::RADIUS_CONTROL, stroke, egui::StrokeKind::Outside);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let color = if selected { p.text } else { p.text_secondary };
    painter.text(card.center_bottom() + vec2(0.0, 5.0), egui::Align2::CENTER_TOP, name, font, color);
    resp.clicked()
}

/// A check box for a setting kept by the OS, disabled until its state is known.
fn os_switch(r: &mut Rows, ui: &mut Ui, switch: &mut OsSwitch, label: &str, help: &str, error: &'static str) {
    if !r.visible(ui, &[label, help, "autostart"]) {
        return;
    }
    let mut on = switch.enabled.unwrap_or(false);
    let known = switch.enabled.is_some();
    if ui.add_enabled(known, egui::Checkbox::new(&mut on, label)).changed() {
        switch.set(on);
    }
    match &switch.error {
        Some(e) => r.help(ui, &error.replacen("{}", e, 1)),
        None if known => r.help(ui, help),
        None => r.help(ui, t("Checking …")),
    }
}

pub fn files(r: &mut Rows, ui: &mut Ui, shared: &mut Shared) -> bool {
    let s = &mut shared.settings;
    let mut changed = false;
    r.section(ui, t("Items"));
    changed |= r.toggle(ui, Command::get(Cmd::HiddenItems).text(), "", &mut s.show_hidden);
    changed |= r.toggle(
        ui,
        Command::get(Cmd::ShowThumbnails).text(),
        t("Pictures and videos show a preview instead of their icon."),
        &mut s.show_thumbnails,
    );
    let algorithms = filemar_core::hash::HashAlgorithm::ALL.map(|a| (a, a.name()));
    changed |= r.choice(
        ui,
        t("Hash algorithm"),
        t("Used by Copy hash and in Properties."),
        &mut s.hash_algorithm,
        &algorithms,
    );

    r.section(ui, t("View"));
    let views = [ViewMode::Details, ViewMode::List, ViewMode::Tiles, ViewMode::MediumIcons, ViewMode::LargeIcons]
        .map(|v| (v, Command::get(Cmd::View(v)).text()));
    changed |=
        r.choice(ui, t("Default view"), t("Folders keep the view you chose there last."), &mut s.default_view, &views);
    if !s.folder_views.is_empty() {
        let label = filemar_core::tf!("Forget the views of {} folders", s.folder_views.len());
        if r.visible(ui, &[&label, t("Default view")]) && ui.button(label).clicked() {
            s.folder_views.clear();
            changed = true;
        }
    }
    let label = t("Size of large icons");
    if r.visible(ui, &[label]) {
        ui.horizontal(|ui| {
            label_column(ui, label, m::SETTINGS_LABEL_WIDTH, m::CONTROL_HEIGHT);
            let slider = egui::Slider::new(&mut s.large_icon_size, 64..=512).step_by(16.0).suffix(" px");
            let resp = ui.add(slider);
            changed |= resp.drag_stopped() || (resp.changed() && !resp.dragged());
        });
    }
    let label = t("Scroll speed");
    if r.visible(ui, &[label, t("Rows per mouse wheel notch")]) {
        ui.horizontal(|ui| {
            label_column(ui, label, m::SETTINGS_LABEL_WIDTH, m::CONTROL_HEIGHT);
            let slider = egui::Slider::new(&mut s.scroll_lines, 1..=10).suffix(t(" rows"));
            let resp = ui.add(slider);
            changed |= resp.drag_stopped() || (resp.changed() && !resp.dragged());
        });
        r.help(ui, t("Rows per mouse wheel notch"));
    }
    let keys = [SortKey::Name, SortKey::Modified, SortKey::Type, SortKey::Size, SortKey::Created]
        .map(|k| (k, Command::get(Cmd::SortBy(k)).text()));
    changed |= r.choice(ui, t("Sort by"), "", &mut s.sort.key, &keys);
    let directions = [
        (false, Command::get(Cmd::SortDescending(false)).text()),
        (true, Command::get(Cmd::SortDescending(true)).text()),
    ];
    changed |= r.choice(ui, t("Sort direction"), "", &mut s.sort.descending, &directions);

    r.section(ui, t("Columns of the details view"));
    for column in Column::ALL.into_iter().filter(|&c| c != Column::Name) {
        let mut on = s.columns.contains(&column);
        let help = match column {
            Column::Status => t("Shown only in cloud folders (OneDrive)."),
            Column::Git => t("Shown only in Git repositories (needs git)."),
            _ => "",
        };
        if r.toggle(ui, column_label(column), help, &mut on) {
            if on {
                s.columns.push(column);
            } else {
                s.columns.retain(|&c| c != column);
            }
            changed = true;
        }
    }

    r.section(ui, t("Panes"));
    changed |= r.toggle(ui, Command::get(Cmd::Sidebar).text(), "", &mut s.show_sidebar);
    changed |= r.toggle(ui, Command::get(Cmd::PreviewPane).text(), "", &mut s.show_preview);
    changed |= r.toggle(ui, Command::get(Cmd::StatusBar).text(), "", &mut s.show_status_bar);
    changed
}

fn column_label(c: Column) -> &'static str {
    t(match c {
        Column::Name => "Name",
        Column::Modified => "Date modified",
        Column::Type => "Type",
        Column::Size => "Size",
        Column::Created => "Date created",
        Column::Attributes => "Attributes",
        Column::Status => "Status",
        Column::Folder => "Folder",
        Column::Match => "Match",
        Column::Git => "Git",
    })
}

pub fn shell(r: &mut Rows, ui: &mut Ui, shared: &mut Shared) -> bool {
    let mut changed = false;
    r.section(ui, t("Default shell"));
    let shells = shared.shells.get().map(Vec::as_slice).unwrap_or_default();
    if shells.is_empty() {
        if r.visible(ui, &[t("Default shell")]) {
            ui.weak(t("Looking for installed shells …"));
        }
    } else {
        let s = &mut shared.settings;
        let current = filemar_core::terminal::shell::find(shells, &s.default_shell);
        let mut index = current.and_then(|c| shells.iter().position(|x| x.id == c.id)).unwrap_or(0);
        let options: Vec<(usize, &str)> = shells.iter().enumerate().map(|(i, sh)| (i, sh.name.as_str())).collect();
        let help = t("Opened by Ctrl+` and the + button of the shell strip.");
        if r.choice(ui, t("Shell"), help, &mut index, &options) {
            s.default_shell = shells[index].id.clone();
            changed = true;
        }
    }
    let s = &mut shared.settings;
    r.section(ui, t("Shells beside the list"));
    let places = [(true, t("Below the list")), (false, t("Right of the list"))];
    changed |= r.choice(ui, t("Place"), "", &mut s.terminal_below, &places);
    changed |= r.toggle(
        ui,
        Command::get(Cmd::ShellFollowsFolder).text(),
        t("When the tab changes folders, its shells change along (cd), unless a full-screen program runs."),
        &mut s.terminal_follows_folder,
    );
    changed
}

pub fn windows(r: &mut Rows, ui: &mut Ui, shared: &mut Shared) -> bool {
    let s = &mut shared.settings;
    let mut changed = false;
    r.section(ui, t("Notification area (tray)"));
    changed |= r.toggle(ui, t("Show an icon in the notification area"), "", &mut s.show_tray_icon);
    let tray = s.show_tray_icon;
    changed |= r.toggle_enabled(ui, t("Minimize to the notification area"), "", &mut s.minimize_to_tray, tray);
    changed |= r.toggle_enabled(
        ui,
        t("Keep running in the notification area when the last window closes"),
        t("Folders opened from outside then appear at once."),
        &mut s.keep_running_in_tray,
        tray,
    );
    changed |= r.toggle_enabled(ui, t("Start minimized when started at sign-in"), "", &mut s.start_minimized, tray);

    r.section(ui, t("Tabs"));
    changed |= r.toggle(
        ui,
        t("Ask before closing three or more tabs at once"),
        t("Close other tabs, close tabs to the right and close group."),
        &mut s.confirm_close_tabs,
    );

    r.section(ui, t("Instances"));
    changed |= r.toggle(
        ui,
        t("Single instance – further starts open in the running filemar"),
        t("Otherwise every start runs its own filemar. Takes effect after restarting filemar."),
        &mut s.single_instance,
    );
    changed
}
