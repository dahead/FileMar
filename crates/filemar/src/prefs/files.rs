//! The Files and folders page (items, view, sliders, sort, columns, panes) and the Shell page.

use super::SettingsDialog;
use super::rows::{Rows, update_settings};
use crate::commands::{Cmd, Command};
use crate::shared::Shared;
use crate::widgets::button;
use crate::widgets::slider::{Slider, SliderEvent};
use filemar_core::i18n::t;
use filemar_core::listing::sort::SortKey;
use filemar_core::settings::{Column, Settings, ViewMode};
use filemar_core::tf;
use gpui::{
    AppContext as _, Context, Entity, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription,
    Window, div,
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
        let scroll_lines = cx.new(|cx| Slider::new(i64::from(s.scroll_lines), 1, 10, 1, t(" rows"), cx));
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

pub fn files(
    r: &mut Rows,
    s: &Settings,
    d: &mut SettingsDialog,
    _window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    r.section(t("Items"));
    r.toggle(Command::get(Cmd::HiddenItems).text(), "", s.show_hidden, |s, v| s.show_hidden = v);
    r.toggle(
        Command::get(Cmd::ShowThumbnails).text(),
        t("Pictures and videos show a preview instead of their icon."),
        s.show_thumbnails,
        |s, v| s.show_thumbnails = v,
    );
    r.toggle(
        Command::get(Cmd::GitStatus).text(),
        t("In Git repositories names are colored by their state, with the Git column and the branch. Off: git never runs."),
        s.git_status,
        |s, v| s.git_status = v,
    );
    r.toggle(
        t("Hide the card of a finished file operation by itself"),
        t("5 seconds after it ends; cards with failed items stay, and none goes while the pointer is on it."),
        s.ops_panel_auto_close,
        |s, v| s.ops_panel_auto_close = v,
    );
    let algorithms = filemar_core::hash::HashAlgorithm::ALL.map(|a| (a, a.name()));
    r.choice(
        t("Hash algorithm"),
        t("Used by Copy hash and in Properties."),
        s.hash_algorithm,
        &algorithms,
        |s, v| s.hash_algorithm = v,
        cx,
    );

    r.section(t("View"));
    let views = [ViewMode::Details, ViewMode::List, ViewMode::Tiles, ViewMode::MediumIcons, ViewMode::LargeIcons]
        .map(|v| (v, Command::get(Cmd::View(v)).text()));
    r.choice(
        t("Default view"),
        t("Folders keep the view you chose there last."),
        s.default_view,
        &views,
        |s, v| s.default_view = v,
        cx,
    );
    if !s.folder_views.is_empty() {
        let label = filemar_core::tf!("Forget the views of {} folders", s.folder_views.len());
        if r.visible(&[&label, t("Default view")]) {
            let p = r.p;
            r.add(div().flex().child(
                button("forget-views", label, p).on_click(|_, _, cx| update_settings(cx, |s| s.folder_views.clear())),
            ));
        }
    }
    let sliders = d.sliders.get_or_insert_with(|| Sliders::new(s, cx));
    sliders.large_icons.update(cx, |sl, cx| sl.set_value(i64::from(s.large_icon_size), cx));
    sliders.scroll_lines.update(cx, |sl, cx| {
        sl.set_suffixes(t(" row"), t(" rows"));
        sl.set_value(i64::from(s.scroll_lines), cx)
    });
    let (large, lines) = (sliders.large_icons.clone(), sliders.scroll_lines.clone());
    let label = t("Size of large icons");
    if r.visible(&[label]) {
        r.labeled(label, large);
    }
    let label = t("Scroll speed");
    if r.visible(&[label, t("Rows per mouse wheel notch")]) {
        r.labeled(label, lines);
        r.help_at(t("Rows per mouse wheel notch"), crate::theme::metrics::SETTINGS_LABEL_WIDTH);
    }
    let keys = [
        SortKey::Name,
        SortKey::Modified,
        SortKey::Type,
        SortKey::Size,
        SortKey::Created,
        SortKey::Accessed,
        SortKey::Changed,
    ]
    .map(|k| (k, Command::get(Cmd::SortBy(k)).text()));
    r.choice(t("Sort by"), "", s.sort.key, &keys, |s, v| s.sort.key = v, cx);
    let directions = [
        (false, Command::get(Cmd::SortDescending(false)).text()),
        (true, Command::get(Cmd::SortDescending(true)).text()),
    ];
    r.choice(t("Sort direction"), "", s.sort.descending, &directions, |s, v| s.sort.descending = v, cx);

    r.section(t("Columns of the details view"));
    for column in Column::ALL.into_iter().filter(|&c| c != Column::Name) {
        let on = s.columns.contains(&column);
        let help = match column {
            Column::Status => t("Shown only in cloud folders (OneDrive)."),
            Column::Git => t("Shown only in Git repositories, with Show Git status on (needs git)."),
            _ => "",
        };
        let label = column_label(column);
        if !r.visible(&[label, help]) {
            continue;
        }
        let p = r.p;
        r.add(crate::widgets::checkbox(("column", column as usize), on, label, p).on_click(move |_, _, cx| {
            update_settings(cx, |s| {
                if on {
                    s.columns.retain(|&c| c != column);
                } else if !s.columns.contains(&column) {
                    s.columns.push(column);
                }
            })
        }));
        r.help(help);
    }

    r.section(t("Panes"));
    r.toggle(Command::get(Cmd::Sidebar).text(), "", s.show_sidebar, |s, v| s.show_sidebar = v);
    r.toggle(Command::get(Cmd::PreviewPane).text(), "", s.show_preview, |s, v| s.show_preview = v);
    if Shared::get(cx).platform.capabilities().preview_handlers {
        r.toggle(
            t("Use Windows previews in the preview pane"),
            t("PDF, Office documents and mail as in Explorer. Each preview starts a program, which costs time and memory; quick look always uses them."),
            s.pane_system_previews,
            |s, v| s.pane_system_previews = v,
        );
    }
    r.toggle(Command::get(Cmd::CommandBar).text(), "", s.show_command_bar, |s, v| s.show_command_bar = v);
    r.toggle(Command::get(Cmd::StatusBar).text(), "", s.show_status_bar, |s, v| s.show_status_bar = v);
}

fn column_label(c: Column) -> &'static str {
    t(match c {
        Column::Name => "Name",
        Column::Modified => "Date modified",
        Column::Type => "Type",
        Column::Size => "Size",
        Column::Created => "Date created",
        Column::Accessed => "Date accessed",
        Column::Changed => "Date changed",
        Column::Attributes => "Attributes",
        Column::Status => "Status",
        Column::Folder => "Folder",
        Column::Match => "Match",
        Column::Git => "Git",
        Column::Dimensions => "Dimensions",
        Column::Duration => "Duration",
    })
}

pub fn shell(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("Default shell"));
    let shells = Shared::get(cx).shells.get().cloned().unwrap_or_default();
    if shells.is_empty() {
        if r.visible(&[t("Default shell")]) {
            let p = r.p;
            r.add(div().text_color(p.text_tertiary).child(t("Looking for installed shells …")));
        }
    } else {
        let current = filemar_core::terminal::shell::find(&shells, &s.default_shell);
        let index = current.and_then(|c| shells.iter().position(|x| x.id == c.id)).unwrap_or(0);
        let options: Vec<(usize, &str)> = shells.iter().enumerate().map(|(i, sh)| (i, sh.name.as_str())).collect();
        let help = match Command::get(Cmd::ToggleShell).shortcut_label() {
            Some(keys) => tf!("Opened by {} and the + button of the shell strip.", keys),
            None => t("Opened by the + button of the shell strip.").to_owned(),
        };
        let ids: Vec<String> = shells.iter().map(|sh| sh.id.clone()).collect();
        let set = move |s: &mut Settings, i: usize| {
            if let Some(id) = ids.get(i) {
                s.default_shell = id.clone();
            }
        };
        r.choice(t("Shell"), &help, index, &options, set, cx);
    }
    r.section(t("Shells beside the list"));
    let places = [(true, t("Below the list")), (false, t("Right of the list"))];
    r.choice(t("Place"), "", s.terminal_below, &places, |s, v| s.terminal_below = v, cx);
    r.toggle(
        Command::get(Cmd::ShellFollowsFolder).text(),
        t("When the tab changes folders, its shells change along (cd), unless a full-screen program runs."),
        s.terminal_follows_folder,
        |s, v| s.terminal_follows_folder = v,
    );
}
