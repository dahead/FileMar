//! What the running plugins show in the lists and the navigation pane (API 0.2): columns of the details view, marks
//! that their folder data assigns to items ([`super::folders`]), icons for drives, and the events they subscribed
//! to.

use super::registry::COMMAND_PREFIX;
use crate::icons::IconSet;
use filemar_platform::LocationKind;
use filemar_plugin_api::abi::{
    ALIGN_CENTER, ALIGN_RIGHT, COLUMN_FILTER, COLUMN_GROUP, COLUMN_SORT, DRIVE_FIXED, DRIVE_NETWORK, DRIVE_OPTICAL,
    DRIVE_REMOVABLE, MARK_COLOR_NAME, MARK_TINT_ROW,
};
use filemar_plugin_host::client::{Column, Icon as IconData, Mark};
use gpui::{Rgba, SharedString};
use std::collections::HashMap;
use std::sync::Arc;

/// Where a plugin column's text sits in its cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellAlign {
    Left,
    Center,
    Right,
}

/// A column of a running plugin.
#[derive(Clone, Debug)]
pub struct PluginColumn {
    /// Unique in this process (never reused), so the header can name the column with a `Copy` value.
    pub serial: u32,
    pub plugin: String,
    pub id: String,
    /// `plugin.<plugin id>.<column id>`: the settings' key (width, hidden, position).
    pub key: String,
    pub title: SharedString,
    pub description: String,
    /// Default width in points; 0: filemar's default.
    pub width: f32,
    pub align: CellAlign,
    /// How its values are formatted and compared: `FIELD_TEXT` for a column of API 0.2 – 0.8, else the kind of
    /// the field of API 0.9 it shows.
    pub kind: u32,
    /// "Sort by", "Group by" and a quick filter chip (API 0.4).
    pub sort: bool,
    pub group: bool,
    pub filter: bool,
    /// A field of API 0.9: its values are the nodes' own, in the containers whose profile lists it.
    pub field: bool,
}

/// A mark of a running plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginMark {
    pub plugin: String,
    pub id: String,
    /// Id of the plugin's column showing `text`; empty: none.
    pub column: String,
    pub text: SharedString,
    pub label: SharedString,
    color: Option<Rgba>,
    color_dark: Option<Rgba>,
    /// The item's name is drawn in the mark's color.
    pub color_name: bool,
    /// The item's row is tinted with the mark's color (API 0.5).
    pub tint_row: bool,
    /// Drawn instead of the item's icon.
    pub icon: Option<IconSet>,
    /// Drawn small over the item's icon.
    pub overlay: Option<IconSet>,
    /// The ids of the plugin's icons `icon` and `overlay` are.
    icon_ids: (String, String),
}

impl PluginMark {
    /// What groups and filter chips call the mark: its label, else its text, else its id.
    pub fn sort_label(&self) -> SharedString {
        [&self.label, &self.text].into_iter().find(|s| !s.is_empty()).cloned().unwrap_or_else(|| self.id.clone().into())
    }

    /// The mark's color in a light or dark theme; `None`: the theme's text color.
    pub fn color(&self, dark: bool) -> Option<Rgba> {
        if dark { self.color_dark.or(self.color) } else { self.color }
    }
}

/// An icon of a running plugin.
struct PluginIcon {
    plugin: String,
    id: String,
    icon: IconSet,
    /// `DRIVE_*` flags.
    drive_kinds: u32,
}

/// The view contributions of every running plugin.
#[derive(Default)]
pub struct ViewContributions {
    /// Shared with the lists' column headers; replaced (not changed) when a column comes or goes.
    columns: Arc<[PluginColumn]>,
    marks: Vec<Arc<PluginMark>>,
    icons: Vec<PluginIcon>,
    next_serial: u32,
    /// Plugin id → `EVENT_*` flags.
    subscriptions: HashMap<String, u32>,
    /// Bumped on every change of columns, marks or icons (the lists read them again).
    pub generation: u64,
}

/// `0xAARRGGBB` as a color; alpha 0: none.
pub fn argb(value: u32) -> Option<Rgba> {
    let [a, r, g, b] = value.to_be_bytes();
    (a != 0).then(|| Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: f32::from(a) / 255.0,
    })
}

/// The `DRIVE_*` flag of a location kind (0 for locations that are no drives).
pub fn drive_flag(kind: LocationKind) -> u32 {
    match kind {
        LocationKind::FixedDrive => DRIVE_FIXED,
        LocationKind::RemovableDrive => DRIVE_REMOVABLE,
        LocationKind::OpticalDrive => DRIVE_OPTICAL,
        LocationKind::NetworkDrive { .. } => DRIVE_NETWORK,
        _ => 0,
    }
}

impl ViewContributions {
    pub fn add_column(&mut self, plugin: &str, c: Column) {
        let mut columns: Vec<PluginColumn> =
            self.columns.iter().filter(|x| !(x.plugin == plugin && x.id == c.id)).cloned().collect();
        self.next_serial += 1;
        let align = match c.align {
            ALIGN_CENTER => CellAlign::Center,
            ALIGN_RIGHT => CellAlign::Right,
            _ => CellAlign::Left,
        };
        columns.push(PluginColumn {
            serial: self.next_serial,
            plugin: plugin.to_owned(),
            key: format!("{COMMAND_PREFIX}{plugin}.{}", c.id),
            id: c.id,
            title: c.title.into(),
            description: c.description,
            width: c.width as f32,
            align,
            kind: filemar_plugin_api::abi::FIELD_TEXT,
            sort: c.flags & COLUMN_SORT != 0,
            group: c.flags & COLUMN_GROUP != 0,
            filter: c.flags & COLUMN_FILTER != 0,
            field: false,
        });
        self.columns = columns.into();
        self.generation += 1;
    }

    /// A field of API 0.9: a column in the containers whose profile lists it; sorting, grouping and its filter
    /// chip work on the nodes' values.
    pub fn add_field(&mut self, plugin: &str, field: filemar_plugin_host::client::Field) {
        use filemar_plugin_api::abi::{FIELD_FILTER, FIELD_GROUP, FIELD_SORT};
        let (kind, flags) = (field.kind, field.flags);
        let column = Column {
            id: field.id,
            title: field.title,
            description: field.description,
            width: field.width,
            align: field.align,
            flags: 0,
        };
        self.add_column(plugin, column);
        let mut columns: Vec<PluginColumn> = self.columns.to_vec();
        if let Some(added) = columns.last_mut() {
            (added.kind, added.field) = (kind, true);
            added.sort = flags & FIELD_SORT != 0;
            (added.group, added.filter) = (flags & FIELD_GROUP != 0, flags & FIELD_FILTER != 0);
        }
        self.columns = columns.into();
    }

    pub fn add_mark(&mut self, plugin: &str, m: Mark) {
        self.marks.retain(|x| !(x.plugin == plugin && x.id == m.id));
        self.marks.push(Arc::new(PluginMark {
            plugin: plugin.to_owned(),
            id: m.id,
            column: m.column,
            text: m.text.into(),
            label: m.label.into(),
            color: argb(m.color),
            color_dark: argb(m.color_dark),
            color_name: m.flags & MARK_COLOR_NAME != 0,
            tint_row: m.flags & MARK_TINT_ROW != 0,
            icon: self.icon(plugin, &m.icon).cloned(),
            overlay: self.icon(plugin, &m.overlay).cloned(),
            icon_ids: (m.icon, m.overlay),
        }));
        self.generation += 1;
    }

    /// The drives of the kinds `drive_kinds` (`DRIVE_*` flags) are shown with `plugin`'s icon `id` (API 0.9).
    pub fn set_drive_icon(&mut self, plugin: &str, id: &str, drive_kinds: u32) {
        if let Some(icon) = self.icons.iter_mut().find(|i| i.plugin == plugin && i.id == id) {
            icon.drive_kinds = drive_kinds;
            self.generation += 1;
        }
    }

    /// Takes an image of an icon: the icon's only one (`only`, a plugin of API 0.8), else one more of the icon it
    /// has under that id. A malformed image (wrong pixel count) is dropped. The plugin's marks that show the icon
    /// follow.
    pub fn add_icon(&mut self, plugin: &str, i: IconData) {
        let Some(image) = crate::icons::icon_from_rgba(i.width, i.height, i.rgba) else { return };
        let known = self.icons.iter_mut().find(|x| x.plugin == plugin && x.id == i.id);
        let icon = match known {
            Some(known) => {
                known.icon = if i.only { IconSet::one(image, i.dark) } else { known.icon.with(image, i.dark) };
                known.icon.clone()
            }
            None => {
                let icon = IconSet::one(image, i.dark);
                let (plugin, drive_kinds) = (plugin.to_owned(), i.drive_kinds);
                self.icons.push(PluginIcon { plugin, id: i.id.clone(), icon: icon.clone(), drive_kinds });
                icon
            }
        };
        for mark in self.marks.iter_mut().filter(|m| m.plugin == plugin) {
            let (shown, over) = (mark.icon_ids.0 == i.id, mark.icon_ids.1 == i.id);
            if shown || over {
                let mark = Arc::make_mut(mark);
                if shown {
                    mark.icon = Some(icon.clone());
                }
                if over {
                    mark.overlay = Some(icon.clone());
                }
            }
        }
        self.generation += 1;
    }

    pub fn subscribe(&mut self, plugin: &str, events: u32) {
        if events == 0 {
            self.subscriptions.remove(plugin);
        } else {
            self.subscriptions.insert(plugin.to_owned(), events);
        }
    }

    /// Removes `plugin`'s contributions with these ids.
    pub fn withdraw(&mut self, plugin: &str, ids: &[String]) {
        let gone = |p: &str, id: &str| p == plugin && ids.iter().any(|x| x == id);
        self.retain_columns(|c| !gone(&c.plugin, &c.id));
        self.marks.retain(|m| !gone(&m.plugin, &m.id));
        self.icons.retain(|i| !gone(&i.plugin, &i.id));
        self.generation += 1;
    }

    /// Removes everything `plugin` contributed, its subscriptions included.
    pub fn remove_plugin(&mut self, plugin: &str) {
        self.retain_columns(|c| c.plugin != plugin);
        self.marks.retain(|m| m.plugin != plugin);
        self.icons.retain(|i| i.plugin != plugin);
        self.subscriptions.remove(plugin);
        self.generation += 1;
    }

    pub fn clear(&mut self) {
        self.columns = Arc::from(Vec::new());
        self.marks.clear();
        self.icons.clear();
        self.subscriptions.clear();
        self.generation += 1;
    }

    fn retain_columns(&mut self, keep: impl Fn(&PluginColumn) -> bool) {
        if !self.columns.iter().all(&keep) {
            self.columns = self.columns.iter().filter(|c| keep(c)).cloned().collect::<Vec<_>>().into();
        }
    }

    /// Every column, in the order the plugins registered them.
    pub fn columns(&self) -> &Arc<[PluginColumn]> {
        &self.columns
    }

    /// The column with settings key `key` (`plugin.<plugin id>.<column id>`).
    pub fn column(&self, key: &str) -> Option<&PluginColumn> {
        self.columns.iter().find(|c| c.key == key)
    }

    /// `plugin`'s mark with id `id`.
    pub fn mark(&self, plugin: &str, id: &str) -> Option<&Arc<PluginMark>> {
        self.marks.iter().find(|m| m.plugin == plugin && m.id == id)
    }

    /// Every icon `plugin` registered, with its id.
    pub fn icons_of<'a>(&'a self, plugin: &'a str) -> impl Iterator<Item = (&'a str, &'a IconSet)> + 'a {
        self.icons.iter().filter(move |i| i.plugin == plugin).map(|i| (i.id.as_str(), &i.icon))
    }

    /// `plugin`'s icon `id`.
    pub fn icon(&self, plugin: &str, id: &str) -> Option<&IconSet> {
        self.icons.iter().find(|i| i.plugin == plugin && i.id == id).map(|i| &i.icon)
    }

    /// The icon for drives of `kind`: the first one a plugin registered for it.
    pub fn drive_icon(&self, kind: LocationKind) -> Option<&IconSet> {
        let flag = drive_flag(kind);
        (flag != 0).then(|| self.icons.iter().find(|i| i.drive_kinds & flag != 0)).flatten().map(|i| &i.icon)
    }

    /// The plugins subscribed to `event` (an `EVENT_*` flag).
    pub fn subscribers(&self, event: u32) -> impl Iterator<Item = &str> {
        self.subscriptions.iter().filter(move |&(_, &e)| e & event != 0).map(|(p, _)| p.as_str())
    }
}
