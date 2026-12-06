//! The Files and folders page (items, search box), the View page (view, sliders, sort, columns), the panes of the
//! Layout page and the Shell page.

use super::dialog::SettingsDialog;
use super::parts::fields::Sliders;
use super::rows::Rows;
use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::widgets::slider::{Slider, SliderEvent};
use crate::widgets::{Tooltip, button, checkbox};
use filemar_core::launch::ShellId;
use filemar_core::settings::{ClassicMode, Column, ResultsIn, Settings, TerminalPlacement};
use filemar_fs::listing::GroupBy;
use filemar_fs::listing::{FolderPlacement, SortDirection, SortKey};
use filemar_i18n::t;
use filemar_i18n::{tf, tr_mark};
use filemar_ui_base::theme::metrics as m;
use gpui::{
    AppContext as _, Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px, relative,
};

/// The two sliders of the View page; they save when released (not on every step of a drag).
fn sliders(s: &Settings, cx: &mut Context<SettingsDialog>) -> Sliders {
    let large = i64::from(s.list.icon_sizes.get(ClassicMode::LargeIcons));
    let large_icons = cx.new(|cx| Slider::new(large, 64, 512, 16, " px", cx));
    let scroll_lines =
        cx.new(|cx| Slider::new(i64::from(s.list.scroll_lines.get()), 1, 10, 1, t("prefs.rows_suffix"), cx));
    let a = cx.subscribe(&large_icons, |_, _, e: &SliderEvent, cx| {
        if let SliderEvent::Committed(v) = e {
            let v = *v as u32;
            SettingsStore::update(cx, |s| s.list.icon_sizes.set(ClassicMode::LargeIcons, v));
        }
    });
    let b = cx.subscribe(&scroll_lines, |_, _, e: &SliderEvent, cx| {
        if let SliderEvent::Committed(v) = e {
            let v = *v as u32;
            SettingsStore::update(cx, |s| s.list.scroll_lines = v.into());
        }
    });
    Sliders::new(large_icons, scroll_lines, [a, b])
}

/// The Files and folders page: deleting, the operation cards, the search box. Hidden items and thumbnails are
/// switched where they show (View menu, command bar, shortcut, palette), not here.
pub(crate) fn files(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("prefs.items"));
    r.toggle(
        t("prefs.confirm_delete_permanently"),
        t("prefs.trash_never_asks"),
        s.windows.confirm_delete_permanently,
        |s, v| s.windows.confirm_delete_permanently = v,
    );
    r.toggle(
        t("prefs.hide_card_finished_file"),
        t("prefs.cards_disappear_help"),
        s.windows.ops_panel_auto_close,
        |s, v| s.windows.ops_panel_auto_close = v,
    );

    r.section(t("prefs.search_box"));
    r.toggle(
        t("prefs.search_subfolders_too"),
        t("prefs.subfolders_button_switches"),
        s.search.search_recursive,
        |s, v| s.search.search_recursive = v,
    );
    let places = [(ResultsIn::CurrentTab, t("prefs.current_tab")), (ResultsIn::NewTab, t("common.new_tab"))];
    r.choice(t("prefs.show_search_results_in"), "", s.search.results_in, &places, |s, v| s.search.results_in = v, cx);
}

/// The View page: the default view, icon size and scrolling, sorting, the details view's columns.
pub(crate) fn view(r: &mut Rows, s: &Settings, d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    r.section(t("common.view"));
    let views: Vec<_> =
        crate::app::views::registry().modes().map(|m| (m.mode, Command::get(Cmd::View(m.mode)).text())).collect();
    r.choice(
        t("prefs.default_view"),
        t("prefs.default_view_help"),
        s.list.default_view,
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
    large.update(cx, |sl, cx| sl.set_value(i64::from(s.list.icon_sizes.get(ClassicMode::LargeIcons)), cx));
    lines.update(cx, |sl, cx| {
        sl.set_suffixes(t("prefs.row_suffix"), t("prefs.rows_suffix"));
        sl.set_value(i64::from(s.list.scroll_lines.get()), cx)
    });
    let label = t("prefs.size_large_icons");
    if r.visible(&[label]) {
        r.setting(label, "", large);
    }
    let (label, help) = (t("prefs.scroll_speed"), t("prefs.rows_per_mouse_wheel"));
    if r.visible(&[label, help]) {
        r.setting(label, help, lines);
    }
    let label = Command::get(Cmd::AlternatingRows).text();
    r.toggle(label, t("prefs.alternating_rows_help"), s.list.alternating_rows, |s, v| s.list.alternating_rows = v);

    r.section(t("prefs.sorting"));
    let keys = [
        SortKey::Name,
        SortKey::Modified,
        SortKey::Type,
        SortKey::Size,
        SortKey::Created,
        SortKey::Accessed,
        SortKey::Changed,
        SortKey::Tags,
    ]
    .map(|k| (k, Command::get(Cmd::SortBy(k)).text()));
    r.choice(t("common.sort_by"), "", s.list.sort.key, &keys, |s, v| s.list.sort.key = v, cx);
    let directions = [
        (SortDirection::Ascending, Command::get(Cmd::SortDirection(SortDirection::Ascending)).text()),
        (SortDirection::Descending, Command::get(Cmd::SortDirection(SortDirection::Descending)).text()),
    ];
    r.choice(t("prefs.sort_direction"), "", s.list.sort.direction, &directions, |s, v| s.list.sort.direction = v, cx);
    let placements =
        [FolderPlacement::First, FolderPlacement::Last].map(|f| (f, Command::get(Cmd::FolderPlacement(f)).text()));
    r.choice(
        t("prefs.folder_placement"),
        t("prefs.folder_placement_help"),
        s.list.folder_placement,
        &placements,
        |s, v| s.list.folder_placement = v,
        cx,
    );
    let groups = [
        GroupBy::None,
        GroupBy::Type,
        GroupBy::Modified,
        GroupBy::Created,
        GroupBy::Accessed,
        GroupBy::Changed,
        GroupBy::Size,
        GroupBy::Tags,
    ]
    .map(|g| (g, Command::get(Cmd::GroupBy(g)).text()));
    r.choice(
        t("common.group_by"),
        t("prefs.group_by_details_view"),
        s.list.group_by,
        &groups,
        |s, v| s.list.group_by = v,
        cx,
    );

    columns(r, s);
}

/// The details view's columns: a check box each, one block per kind (the file's own, dates, media, cloud). Name is
/// always shown: checked and dimmed.
fn columns(r: &mut Rows, s: &Settings) {
    r.section(t("prefs.columns_details_view"));
    let labels: Vec<&str> = Column::ALL.iter().map(|&c| column_label(c)).collect();
    let status = t("prefs.status_shown_only_cloud");
    let mut texts = labels.clone();
    texts.push(status);
    if !r.visible(&texts) {
        return;
    }
    let p = r.p();
    let new_grid = || div().flex().flex_wrap().gap_y(px(m::SETTINGS_SPACE_S));
    let mut groups = div().flex().flex_col().gap_y(px(m::SETTINGS_SPACE_S));
    let mut grid = new_grid();
    let mut group = Column::ALL[0].group();
    for (&column, label) in Column::ALL.iter().zip(labels) {
        if column.group() != group {
            group = column.group();
            groups = groups.child(std::mem::replace(&mut grid, new_grid()));
        }
        let on = s.list.columns.contains(&column);
        let check = checkbox(("column", column as usize), on || column == Column::Name, label, p);
        let check = if column == Column::Name {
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
    r.toggle(Command::get(Cmd::Sidebar).text(), "", s.layout.show_sidebar, |s, v| s.layout.show_sidebar = v);
    r.toggle(Command::get(Cmd::PreviewPane).text(), "", s.layout.show_preview, |s, v| s.layout.show_preview = v);
    if filemar_platform::current().previews().is_some() {
        r.toggle(
            t("prefs.use_windows_previews_preview"),
            t("prefs.pdf_office_documents_mail"),
            s.layout.pane_system_previews,
            |s, v| s.layout.pane_system_previews = v,
        );
    }
    r.toggle(Command::get(Cmd::CommandBar).text(), "", s.layout.show_command_bar, |s, v| s.layout.show_command_bar = v);
    r.toggle(Command::get(Cmd::StatusBar).text(), "", s.layout.show_status_bar, |s, v| s.layout.show_status_bar = v);
}

fn column_label(c: Column) -> &'static str {
    t(match c {
        Column::Name => tr_mark!("common.name"),
        Column::Modified => tr_mark!("common.date_modified"),
        Column::Type => tr_mark!("common.type"),
        Column::Size => tr_mark!("common.size"),
        Column::Created => tr_mark!("common.date_created"),
        Column::Accessed => tr_mark!("common.date_accessed"),
        Column::Changed => tr_mark!("common.date_changed"),
        Column::Attributes => tr_mark!("common.attributes"),
        Column::Status => tr_mark!("list.status"),
        Column::Folder => tr_mark!("list.folder"),
        Column::Match => tr_mark!("list.match"),
        Column::Dimensions => tr_mark!("list.dimensions"),
        Column::Duration => tr_mark!("list.duration"),
        Column::Compare => tr_mark!("list.compare_column"),
        Column::Tags => tr_mark!("common.tags"),
        Column::Hash => tr_mark!("compare.hash_column"),
        Column::Checksum => tr_mark!("compare.checksum_column"),
    })
}

pub(crate) fn shell(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("common.default_shell"));
    let shells = Discovery::get(cx).shell_list(&SettingsStore::read(cx).terminal.custom_shells).unwrap_or_default();
    if shells.is_empty() {
        if r.visible(&[t("common.default_shell")]) {
            let p = r.p();
            r.add(div().text_color(p.text_tertiary).child(t("prefs.looking_installed_shells")));
        }
    } else {
        let current = filemar_core::launch::find_shell(&shells, s.terminal.default_shell.as_ref());
        let index = current.and_then(|c| shells.iter().position(|x| x.id == c.id)).unwrap_or(0);
        let options: Vec<(usize, &str)> = shells.iter().enumerate().map(|(i, sh)| (i, sh.name.as_str())).collect();
        let help = match crate::commands::keymap::shortcut_label(Cmd::ToggleShell, cx) {
            Some(keys) => tf!("prefs.opened_by_key_and_button", keys),
            None => t("prefs.opened_button_shell_strip").to_owned(),
        };
        let ids: Vec<ShellId> = shells.iter().map(|sh| sh.id.clone()).collect();
        let set = move |s: &mut Settings, i: usize| {
            if let Some(id) = ids.get(i) {
                s.terminal.default_shell = Some(id.clone());
            }
        };
        r.choice(t("common.shell"), &help, index, &options, set, cx);
    }
    r.section(t("prefs.shells_beside_list"));
    let places =
        [(TerminalPlacement::Below, t("common.below_list")), (TerminalPlacement::Beside, t("common.right_list"))];
    r.choice(t("prefs.place"), "", s.terminal.placement, &places, |s, v| s.terminal.placement = v, cx);
}
