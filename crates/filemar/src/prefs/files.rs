//! The Files and folders page (items, search box), the View page (view, sliders, sort, columns), the panes of the
//! Layout page and the Shell page.

use super::SettingsDialog;
use super::rows::{Rows, update_settings};
use crate::commands::{Cmd, Command};
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::slider::{Slider, SliderEvent};
use crate::widgets::{Tooltip, button, checkbox};
use filemar_core::i18n::t;
use filemar_core::listing::group::GroupBy;
use filemar_core::listing::sort::{FolderPlacement, SortKey};
use filemar_core::settings::{Column, Settings, ViewMode};
use filemar_core::{tf, tr_mark};
use gpui::{
    AppContext as _, Context, Entity, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription,
    div, px, relative,
};

/// The two sliders of the page; they save when released (not on every step of a drag).
pub struct Sliders {
    large_icons: Entity<Slider>,
    scroll_lines: Entity<Slider>,
    _subs: [Subscription; 2],
}

impl Sliders {
    fn new(s: &Settings, cx: &mut Context<SettingsDialog>) -> Self {
        let large_icons = cx.new(|cx| Slider::new(i64::from(s.large_icon_size), 64, 512, 16, " px", cx));
        let scroll_lines = cx.new(|cx| Slider::new(i64::from(s.scroll_lines), 1, 10, 1, t("prefs.rows_suffix"), cx));
        let a = cx.subscribe(&large_icons, |_, _, e: &SliderEvent, cx| {
            if let SliderEvent::Committed(v) = e {
                let v = *v as u32;
                update_settings(cx, |s| s.large_icon_size = v);
            }
        });
        let b = cx.subscribe(&scroll_lines, |_, _, e: &SliderEvent, cx| {
            if let SliderEvent::Committed(v) = e {
                let v = *v as u32;
                update_settings(cx, |s| s.scroll_lines = v);
            }
        });
        Sliders { large_icons, scroll_lines, _subs: [a, b] }
    }
}

/// The Files and folders page: deleting, the operation cards, the search box. Hidden items and thumbnails are
/// switched where they show (View menu, command bar, shortcut, palette), not here.
pub fn files(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("prefs.items"));
    r.toggle(
        t("prefs.confirm_delete_permanently"),
        t("prefs.trash_never_asks"),
        s.confirm_delete_permanently,
        |s, v| s.confirm_delete_permanently = v,
    );
    r.toggle(t("prefs.hide_card_finished_file"), t("prefs.cards_disappear_help"), s.ops_panel_auto_close, |s, v| {
        s.ops_panel_auto_close = v
    });

    r.section(t("prefs.search_box"));
    r.toggle(t("prefs.search_subfolders_too"), t("prefs.subfolders_button_switches"), s.search_recursive, |s, v| {
        s.search_recursive = v
    });
    let places = [(false, t("prefs.current_tab")), (true, t("common.new_tab"))];
    r.choice(t("prefs.show_search_results_in"), "", s.search_new_tab, &places, |s, v| s.search_new_tab = v, cx);
}

/// The View page: the default view, icon size and scrolling, sorting, the details view's columns.
pub fn view(r: &mut Rows, s: &Settings, d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    r.section(t("common.view"));
    let views = [
        ViewMode::Details,
        ViewMode::List,
        ViewMode::Tiles,
        ViewMode::MediumIcons,
        ViewMode::LargeIcons,
        ViewMode::Landscape,
        ViewMode::Fsn,
        ViewMode::Timeline,
        ViewMode::Metro,
        ViewMode::Fps,
        ViewMode::Platformer,
        ViewMode::Icicle,
        ViewMode::Treemap,
        ViewMode::Sunburst,
        ViewMode::Calendar,
        ViewMode::Library,
    ]
    .map(|v| (v, Command::get(Cmd::View(v)).text()));
    r.choice(
        t("prefs.default_view"),
        t("prefs.default_view_help"),
        s.default_view,
        &views,
        |s, v| s.default_view = v,
        cx,
    );
    if !s.saved_views.is_empty() {
        let label = filemar_core::tn!("prefs.forget_views_folders", s.saved_views.len());
        if r.visible(&[&label, t("prefs.default_view")]) {
            let p = r.p;
            r.add(div().flex().child(
                button("forget-views", label, p).on_click(|_, _, cx| update_settings(cx, |s| s.saved_views.clear())),
            ));
            r.end_row();
        }
    }
    let sliders = d.sliders.get_or_insert_with(|| Sliders::new(s, cx));
    sliders.large_icons.update(cx, |sl, cx| sl.set_value(i64::from(s.large_icon_size), cx));
    sliders.scroll_lines.update(cx, |sl, cx| {
        sl.set_suffixes(t("prefs.row_suffix"), t("prefs.rows_suffix"));
        sl.set_value(i64::from(s.scroll_lines), cx)
    });
    let (large, lines) = (sliders.large_icons.clone(), sliders.scroll_lines.clone());
    let label = t("prefs.size_large_icons");
    if r.visible(&[label]) {
        r.setting(label, "", large);
    }
    let (label, help) = (t("prefs.scroll_speed"), t("prefs.rows_per_mouse_wheel"));
    if r.visible(&[label, help]) {
        r.setting(label, help, lines);
    }
    let label = Command::get(Cmd::AlternatingRows).text();
    r.toggle(label, t("prefs.alternating_rows_help"), s.alternating_rows, |s, v| s.alternating_rows = v);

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
    r.choice(t("common.sort_by"), "", s.sort.key, &keys, |s, v| s.sort.key = v, cx);
    let directions = [
        (false, Command::get(Cmd::SortDescending(false)).text()),
        (true, Command::get(Cmd::SortDescending(true)).text()),
    ];
    r.choice(t("prefs.sort_direction"), "", s.sort.descending, &directions, |s, v| s.sort.descending = v, cx);
    let placements =
        [FolderPlacement::First, FolderPlacement::Last].map(|f| (f, Command::get(Cmd::FolderPlacement(f)).text()));
    r.choice(
        t("prefs.folder_placement"),
        t("prefs.folder_placement_help"),
        s.folder_placement,
        &placements,
        |s, v| s.folder_placement = v,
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
    r.choice(t("common.group_by"), t("prefs.group_by_details_view"), s.group_by, &groups, |s, v| s.group_by = v, cx);

    columns(r, s);
    super::fps::view(r, s, cx);
    super::plat::view(r, s, cx);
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
    let p = r.p;
    let new_grid = || div().flex().flex_wrap().gap_y(px(m::SETTINGS_SPACE_S));
    let mut groups = div().flex().flex_col().gap_y(px(m::SETTINGS_SPACE_S));
    let mut grid = new_grid();
    let mut group = Column::ALL[0].group();
    for (&column, label) in Column::ALL.iter().zip(labels) {
        if column.group() != group {
            group = column.group();
            groups = groups.child(std::mem::replace(&mut grid, new_grid()));
        }
        let on = s.columns.contains(&column);
        let check = checkbox(("column", column as usize), on || column == Column::Name, label, p);
        let check = if column == Column::Name {
            check.passive().opacity(0.5).tooltip(Tooltip::text(t("prefs.name_always_shown")))
        } else {
            check.on_click(move |_, _, cx| {
                update_settings(cx, |s| {
                    if on {
                        s.columns.retain(|&c| c != column);
                    } else if !s.columns.contains(&column) {
                        s.columns.push(column);
                    }
                })
            })
        };
        grid = grid.child(div().w(relative(1.0 / 3.0)).child(check));
    }
    r.add(groups.child(grid));
    r.help(status);
    r.end_row();
}

/// The Layout page's panes (the navigation pane's sections follow).
pub fn panes(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("prefs.panes"));
    r.toggle(Command::get(Cmd::Sidebar).text(), "", s.show_sidebar, |s, v| s.show_sidebar = v);
    r.toggle(Command::get(Cmd::PreviewPane).text(), "", s.show_preview, |s, v| s.show_preview = v);
    if Shared::get(cx).platform.capabilities().preview_handlers {
        r.toggle(
            t("prefs.use_windows_previews_preview"),
            t("prefs.pdf_office_documents_mail"),
            s.pane_system_previews,
            |s, v| s.pane_system_previews = v,
        );
    }
    r.toggle(Command::get(Cmd::CommandBar).text(), "", s.show_command_bar, |s, v| s.show_command_bar = v);
    r.toggle(Command::get(Cmd::StatusBar).text(), "", s.show_status_bar, |s, v| s.show_status_bar = v);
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

pub fn shell(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("common.default_shell"));
    let shells = Shared::get(cx).shell_list().unwrap_or_default();
    if shells.is_empty() {
        if r.visible(&[t("common.default_shell")]) {
            let p = r.p;
            r.add(div().text_color(p.text_tertiary).child(t("prefs.looking_installed_shells")));
        }
    } else {
        let current = filemar_core::terminal::shell::find(&shells, &s.default_shell);
        let index = current.and_then(|c| shells.iter().position(|x| x.id == c.id)).unwrap_or(0);
        let options: Vec<(usize, &str)> = shells.iter().enumerate().map(|(i, sh)| (i, sh.name.as_str())).collect();
        let help = match Command::get(Cmd::ToggleShell).shortcut_label() {
            Some(keys) => tf!("prefs.opened_by_key_and_button", keys),
            None => t("prefs.opened_button_shell_strip").to_owned(),
        };
        let ids: Vec<String> = shells.iter().map(|sh| sh.id.clone()).collect();
        let set = move |s: &mut Settings, i: usize| {
            if let Some(id) = ids.get(i) {
                s.default_shell = id.clone();
            }
        };
        r.choice(t("common.shell"), &help, index, &options, set, cx);
    }
    r.section(t("prefs.shells_beside_list"));
    let places = [(true, t("common.below_list")), (false, t("common.right_list"))];
    r.choice(t("prefs.place"), "", s.terminal_below, &places, |s, v| s.terminal_below = v, cx);
}
