//! The Files and folders page (items, search box), the View page (view, sliders, sort, columns), the panes of the
//! Layout page and the Shell page.

use super::dialog::SettingsDialog;
use super::parts::fields::{LargeIconSize, Sliders};
use super::rows::Rows;
use super::setting_id::AppSetting;
use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::widgets::bounded::Bounded as _;
use crate::widgets::slider::{Slider, SliderEvent};
use crate::widgets::{Tooltip, button, checkbox};
use filemar_core::launch::ShellId;
use filemar_core::settings::{
    ClassicMode, ColumnId, ResultsIn, RowThumbnailMin, ScrollLines, Settings, TerminalPlacement,
};
use filemar_fs::listing::GroupBy;
use filemar_fs::listing::{FolderPlacement, SortDirection};
use filemar_i18n::{t, tf, tn};
use filemar_ui_base::theme::metrics as m;
use filemar_view::columns::ColumnSpec;
use filemar_view::rows::ListColumns;
use gpui::{
    AppContext as _, Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px, relative,
};

/// The two sliders of the View page; they save when released (not on every step of a drag).
fn sliders(s: &Settings, cx: &mut Context<SettingsDialog>) -> Sliders {
    let large_icons = cx.new(|cx| Slider::new(large_icon_size(s), cx));
    let scroll_lines = cx.new(|cx| Slider::new(s.list.scroll_lines, cx));
    let a = cx.subscribe(&large_icons, |_, _, e: &SliderEvent<LargeIconSize>, cx| {
        if let SliderEvent::Committed(LargeIconSize(size)) = *e {
            SettingsStore::update(cx, |s| s.list.icon_sizes.set(ClassicMode::LargeIcons, size));
        }
    });
    let b = cx.subscribe(&scroll_lines, |_, _, e: &SliderEvent<ScrollLines>, cx| {
        if let SliderEvent::Committed(lines) = *e {
            SettingsStore::update(cx, |s| s.list.scroll_lines = lines);
        }
    });
    Sliders::new(large_icons, scroll_lines, [a, b])
}

/// The large icons' size as its slider shows it.
fn large_icon_size(s: &Settings) -> LargeIconSize {
    LargeIconSize::snapped(i64::from(s.list.icon_sizes.get(ClassicMode::LargeIcons)))
}

/// The Files and folders page: deleting, the operation cards, the search box. Hidden items and thumbnails are
/// switched where they show (View menu, command bar, shortcut, palette), not here.
pub(crate) fn files(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("prefs.items"));
    r.toggle(
        AppSetting::ConfirmDeletePermanently,
        t("prefs.confirm_delete_permanently"),
        t("prefs.trash_never_asks"),
        s.windows.confirm_delete_permanently,
        |s, v| s.windows.confirm_delete_permanently = v,
    );
    r.toggle(
        AppSetting::CloseFinishedCards,
        t("prefs.hide_card_finished_file"),
        t("prefs.cards_disappear_help"),
        s.windows.ops_panel_auto_close,
        |s, v| s.windows.ops_panel_auto_close = v,
    );

    r.section(t("prefs.search_box"));
    r.toggle(
        AppSetting::SearchSubfolders,
        t("prefs.search_subfolders_too"),
        t("prefs.subfolders_button_switches"),
        s.search.search_recursive,
        |s, v| s.search.search_recursive = v,
    );
    let label = t("prefs.show_search_results_in");
    r.choice(
        AppSetting::SearchResultsIn,
        label,
        "",
        s.search.results_in,
        |s, v: ResultsIn| s.search.results_in = v,
        cx,
    );

    r.section(t("prefs.batch_rename"));
    r.toggle(
        AppSetting::BuiltinRenamePresets,
        t("prefs.show_builtin_rename_presets"),
        t("prefs.builtin_rename_presets_help"),
        s.tools.show_builtin_rename_presets,
        |s, v| s.tools.show_builtin_rename_presets = v,
    );
}

/// The View page: the default view, icon size and scrolling, sorting, the details view's columns.
pub(crate) fn view(r: &mut Rows, s: &Settings, d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    r.section(t("common.view"));
    let views: Vec<_> =
        crate::app::views::registry().modes().map(|m| (m.mode, Command::get(Cmd::View(m.mode)).text())).collect();
    r.choice_among(
        AppSetting::DefaultView,
        t("prefs.default_view"),
        t("prefs.default_view_help"),
        &s.list.default_view,
        &views,
        |s, v| s.list.default_view = v,
        cx,
    );
    if !s.list.saved_views.is_empty() {
        let label = filemar_i18n::tn!("prefs.forget_views_folders", s.list.saved_views.len());
        if r.visible(&[&label, t("prefs.default_view")]) {
            let p = r.p();
            r.add(
                div().flex().child(
                    button("forget-views", label, p)
                        .on_click(|_, _, cx| SettingsStore::update(cx, |s| s.list.saved_views.clear())),
                ),
            );
            r.end_row();
        }
    }
    let sliders = d.parts_mut().fields.sliders.get_or_insert_with(|| sliders(s, cx));
    let (large, lines) = (sliders.large_icons().clone(), sliders.scroll_lines().clone());
    large.update(cx, |sl, cx| sl.set_value(large_icon_size(s), cx));
    lines.update(cx, |sl, cx| sl.set_value(s.list.scroll_lines, cx));
    let label = t("prefs.size_large_icons");
    if r.visible(&[label]) {
        r.setting(label, "", large);
    }
    let (label, help) = (t("prefs.scroll_speed"), t("prefs.rows_per_mouse_wheel"));
    if r.visible(&[label, help]) {
        r.setting(label, help, lines);
    }
    let (label, help) = (Command::get(Cmd::AlternatingRows).text(), t("prefs.alternating_rows_help"));
    r.toggle(AppSetting::AlternatingRows, label, help, s.list.alternating_rows, |s, v| s.list.alternating_rows = v);
    row_thumbnail_min(r, s, cx);

    r.section(t("prefs.sorting"));
    let offered = crate::app::columns::registry().specs().iter().filter(|spec| spec.offered(ListColumns::default()));
    let options: Vec<(ColumnId, &str)> = offered.map(|spec| (spec.id, t(spec.label))).collect();
    let set = |s: &mut Settings, v: ColumnId| s.list.sort.key = v;
    r.choice_among(AppSetting::SortColumn, t("common.sort_by"), "", &s.list.sort.key, &options, set, cx);
    let label = t("prefs.sort_direction");
    r.choice(
        AppSetting::SortDirection,
        label,
        "",
        s.list.sort.direction,
        |s, v: SortDirection| s.list.sort.direction = v,
        cx,
    );
    r.choice(
        AppSetting::FolderPlacement,
        t("prefs.folder_placement"),
        t("prefs.folder_placement_help"),
        s.list.folder_placement,
        |s, v: FolderPlacement| s.list.folder_placement = v,
        cx,
    );
    r.choice(
        AppSetting::GroupBy,
        t("common.group_by"),
        t("prefs.group_by_details_view"),
        s.list.group_by,
        |s, v: GroupBy| s.list.group_by = v,
        cx,
    );

    columns(r, s);
}

/// From which icon size the details, list and columns views show thumbnails: one choice per zoom step.
fn row_thumbnail_min(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    let labels: Vec<(RowThumbnailMin, String)> =
        RowThumbnailMin::steps().iter().map(|&px| (RowThumbnailMin::new(px), tn!("prefs.pixels", px))).collect();
    let options: Vec<(RowThumbnailMin, &str)> = labels.iter().map(|(min, text)| (*min, text.as_str())).collect();
    r.choice_among(
        AppSetting::RowThumbnailMin,
        t("prefs.row_thumbnail_min"),
        t("prefs.row_thumbnail_min_help"),
        &s.list.row_thumbnail_min,
        &options,
        |s, v| s.list.row_thumbnail_min = v,
        cx,
    );
}

/// The details view's columns that a folder offers: a check box each, one block per kind (the file's own, dates,
/// media, cloud). Name is always shown: checked and dimmed.
fn columns(r: &mut Rows, s: &Settings) {
    r.section(t("prefs.columns_details_view"));
    let offered: Vec<&ColumnSpec> = crate::app::columns::registry()
        .specs()
        .iter()
        .copied()
        .filter(|spec| spec.offered(ListColumns::default()))
        .collect();
    let status = t("prefs.status_shown_only_cloud");
    let mut texts: Vec<&str> = offered.iter().map(|spec| t(spec.label)).collect();
    texts.push(status);
    if !r.visible(&texts) {
        return;
    }
    let p = r.p();
    let new_grid = || div().flex().flex_wrap().gap_y(px(m::SETTINGS_SPACE_S));
    let mut groups = div().flex().flex_col().gap_y(px(m::SETTINGS_SPACE_S));
    let mut grid = new_grid();
    let mut group = offered.first().map(|spec| spec.group);
    for (ix, spec) in offered.iter().enumerate() {
        if group != Some(spec.group) {
            group = Some(spec.group);
            groups = groups.child(std::mem::replace(&mut grid, new_grid()));
        }
        let column = spec.id;
        let name = column == ColumnId::NAME;
        let on = s.list.columns.contains(&column);
        let check = checkbox(("column", ix), on || name, t(spec.label), p);
        let check = if name {
            check.passive().opacity(0.5).tooltip(Tooltip::text(t("prefs.name_always_shown")))
        } else {
            check.on_click(move |_, _, cx| SettingsStore::update(cx, |s| s.list.columns.set_shown(column, !on)))
        };
        grid = grid.child(div().w(relative(1.0 / 3.0)).child(check));
    }
    r.add(groups.child(grid));
    r.help(status);
    r.end_row();
}

/// The Layout page's panes (the navigation pane's sections follow).
pub(crate) fn panes(r: &mut Rows, s: &Settings) {
    r.section(t("prefs.panes"));
    let label = Command::get(Cmd::Sidebar).text();
    r.toggle(AppSetting::Sidebar, label, "", s.layout.show_sidebar, |s, v| s.layout.show_sidebar = v);
    let label = Command::get(Cmd::PreviewPane).text();
    r.toggle(AppSetting::PreviewPane, label, "", s.layout.show_preview, |s, v| s.layout.show_preview = v);
    if filemar_platform::current().previews().is_some() {
        r.toggle(
            AppSetting::SystemPreviews,
            t("prefs.use_windows_previews_preview"),
            t("prefs.pdf_office_documents_mail"),
            s.layout.pane_system_previews,
            |s, v| s.layout.pane_system_previews = v,
        );
    }
    let label = Command::get(Cmd::CommandBar).text();
    r.toggle(AppSetting::CommandBar, label, "", s.layout.show_command_bar, |s, v| s.layout.show_command_bar = v);
    let label = Command::get(Cmd::StatusBar).text();
    r.toggle(AppSetting::StatusBar, label, "", s.layout.show_status_bar, |s, v| s.layout.show_status_bar = v);
}

pub(crate) fn shell(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("common.default_shell"));
    let shells = Discovery::get(cx).shell_list(&SettingsStore::read(cx).terminal.custom_shells).unwrap_or_default();
    // The shell that starts: the chosen one, or the first when it is gone; none while the list is not known.
    match filemar_core::launch::find_shell(&shells, s.terminal.default_shell.as_ref()) {
        None => {
            if r.visible(&[t("common.default_shell")]) {
                let p = r.p();
                r.add(div().text_color(p.text_tertiary).child(t("prefs.looking_installed_shells")));
            }
        }
        Some(current) => {
            let options: Vec<(ShellId, &str)> = shells.iter().map(|sh| (sh.id.clone(), sh.name.text())).collect();
            let help = match crate::commands::keymap::shortcut_label(Cmd::ToggleShell, cx) {
                Some(keys) => tf!("prefs.opened_by_key_and_button", keys),
                None => t("prefs.opened_button_shell_strip").to_owned(),
            };
            let set = |s: &mut Settings, id: ShellId| s.terminal.default_shell = Some(id);
            r.choice_among(AppSetting::DefaultShell, t("common.shell"), &help, &current.id, &options, set, cx);
        }
    }
    r.section(t("prefs.shells_beside_list"));
    r.choice(
        AppSetting::TerminalPlacement,
        t("prefs.place"),
        "",
        s.terminal.placement,
        |s, v: TerminalPlacement| s.terminal.placement = v,
        cx,
    );
    r.section(t("prefs.shell_tabs"));
    r.toggle(
        AppSetting::ShellTabsWithoutBars,
        t("prefs.shell_tabs_without_bars"),
        t("prefs.shell_tabs_without_bars_help"),
        s.terminal.shell_tabs_without_bars,
        |s, v| s.terminal.shell_tabs_without_bars = v,
    );
}
