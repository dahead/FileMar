//! The column menu (right click on the details view's header: built-in and plugin columns with check marks) and
//! moving a column to another place.

use super::FileList;
use super::columns::{Col, label};
use crate::plugins::view::PluginColumn;
use crate::shared::Shared;
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use filemar_core::settings::{Column, Settings};
use gpui::BorrowAppContext as _;

impl FileList {
    /// Entries of the column menu: every column with a check mark (Name stays), then the running plugins' columns
    /// (shown where their plugin has data).
    pub fn column_menu_entries(&self, cx: &gpui::App) -> Vec<MenuEntry> {
        let shared = Shared::get(cx);
        let settings = &shared.settings;
        let mut entries: Vec<MenuEntry> = Column::ALL
            .iter()
            .map(|&c| {
                let on = settings.columns.contains(&c);
                let text = match c {
                    Column::Status => t("Status (cloud folders)"),
                    _ => label(c),
                };
                MenuEntry::item(text, move |_, cx| {
                    cx.update_global::<Shared, _>(|s, _| {
                        if on {
                            s.settings.columns.retain(|&x| x != c);
                        } else {
                            s.settings.columns.push(c);
                        }
                        s.save_settings();
                    });
                })
                .checked(on)
                .enabled(c != Column::Name)
            })
            .collect();
        let plugins = shared.plugins.view.columns();
        if !plugins.is_empty() {
            entries.push(MenuEntry::Separator);
        }
        for column in plugins.iter() {
            let on = !settings.hidden_plugin_columns.contains(&column.key);
            let key = column.key.clone();
            let mut entry = MenuEntry::item(column.title.clone(), move |_, cx| {
                cx.update_global::<Shared, _>(|s, _| {
                    if on {
                        s.settings.hidden_plugin_columns.insert(key.clone());
                    } else {
                        s.settings.hidden_plugin_columns.remove(&key);
                    }
                    s.save_settings();
                });
            })
            .checked(on);
            let plugin = shared.plugins.name(&column.plugin);
            let tip = match column.description.as_str() {
                "" => filemar_core::tf!("Plugin “{}”", plugin),
                text => filemar_core::tf!("{} (plugin “{}”)", text, plugin),
            };
            entry = entry.tooltip(tip);
            entries.push(entry);
        }
        entries
    }
}

/// Moves column `c` before the shown column at `slot` (or to the end). A built-in column moves in the settings'
/// order; a plugin column follows the built-in column now left of it.
pub(super) fn move_column(
    settings: &mut Settings,
    shown: &[(Col, f32, f32)],
    plugins: &[PluginColumn],
    c: Col,
    slot: usize,
) {
    let from = shown.iter().position(|e| e.0 == c).unwrap_or(0);
    let target = if slot > from { slot - 1 } else { slot };
    let others: Vec<Col> = shown.iter().map(|e| e.0).filter(|&x| x != c).collect();
    let std = |x: &Col| if let Col::Std(x) = *x { Some(x) } else { None };
    match c {
        Col::Std(c) => {
            let before = others.iter().skip(target).find_map(std);
            settings.columns.retain(|&x| x != c);
            match before.and_then(|b| settings.columns.iter().position(|&x| x == b)) {
                Some(pos) => settings.columns.insert(pos, c),
                None => settings.columns.push(c),
            }
        }
        Col::Plugin(serial) => {
            let Some(column) = plugins.iter().find(|p| p.serial == serial) else { return };
            let left = others.iter().take(target).rev().find_map(std).or_else(|| others.iter().find_map(std));
            if let Some(left) = left {
                settings.plugin_column_after.insert(column.key.clone(), left.id().to_owned());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_column() -> PluginColumn {
        PluginColumn {
            serial: 1,
            plugin: "git".into(),
            id: "state".into(),
            key: "plugin.git.state".into(),
            title: "Git".into(),
            description: String::new(),
            width: 40.0,
            align: crate::plugins::view::CellAlign::Center,
            kind: 0,
            sort: false,
            group: false,
            filter: false,
            field: false,
        }
    }

    fn shown(cols: &[Col]) -> Vec<(Col, f32, f32)> {
        cols.iter().enumerate().map(|(i, &c)| (c, i as f32 * 100.0, 100.0)).collect()
    }

    #[test]
    fn a_plugin_column_follows_the_built_in_column_left_of_it() {
        let mut settings =
            Settings { columns: vec![Column::Name, Column::Modified, Column::Size], ..Settings::default() };
        let cols = shown(&[Col::Std(Column::Name), Col::Std(Column::Modified), Col::Std(Column::Size), Col::Plugin(1)]);
        // Dropped between Name and Date modified.
        move_column(&mut settings, &cols, &[git_column()], Col::Plugin(1), 1);
        assert_eq!(settings.plugin_column_after.get("plugin.git.state").map(String::as_str), Some("name"));
        assert_eq!(settings.columns, [Column::Name, Column::Modified, Column::Size], "built-in order unchanged");
    }

    #[test]
    fn a_built_in_column_moves_past_plugin_columns() {
        let mut settings =
            Settings { columns: vec![Column::Name, Column::Modified, Column::Size], ..Settings::default() };
        let cols = shown(&[Col::Std(Column::Name), Col::Plugin(1), Col::Std(Column::Modified), Col::Std(Column::Size)]);
        // Size dropped in front of the plugin column.
        move_column(&mut settings, &cols, &[git_column()], Col::Std(Column::Size), 1);
        assert_eq!(settings.columns, [Column::Name, Column::Size, Column::Modified]);
    }
}
