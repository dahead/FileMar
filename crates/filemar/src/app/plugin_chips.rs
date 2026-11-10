//! Quick filter chips of the plugins' filterable columns (API 0.4), after the built-in chips: a chip per column
//! with data in the shown folder. Its menu lists the values the shown folder's items have in the column – cell texts
//! and marks (with their counts and colors); picking one shows only the items with that value. Like the other chips it is reset when the folder changes.

use super::Root;
use super::chips::chip_frame;
use crate::find;
use crate::list::FileList;
use crate::plugins::view::PluginColumn;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::Tooltip;
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use filemar_core::listing::filter::MarkFilter;
use gpui::{
    AnyElement, ClickEvent, Context, Entity, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, point, prelude::FluentBuilder as _, px,
};

impl Root {
    /// The chips of the plugins' filterable columns for `list`.
    pub(super) fn plugin_chips(
        &self,
        list: &Entity<FileList>,
        p: &'static Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let columns = Shared::get(cx).plugins.view.columns().clone();
        let l = list.read(cx);
        let shown: Vec<(PluginColumn, Option<MarkFilter>)> = columns
            .iter()
            .filter(|c| c.filter)
            .map(|c| (c.clone(), l.find().quick.marks.iter().find(|f| f.column == c.key).cloned()))
            .filter(|(c, active)| active.is_some() || l.plugin_has_data(&c.plugin))
            .collect();
        shown.into_iter().map(|(c, active)| self.plugin_chip(c, active, list, p, cx)).collect()
    }

    fn plugin_chip(
        &self,
        column: PluginColumn,
        active: Option<MarkFilter>,
        list: &Entity<FileList>,
        p: &'static Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = match &active {
            Some(f) => format!("{}: {}", column.title, f.label),
            None => column.title.to_string(),
        };
        let (open_list, serial, key) = (list.clone(), column.serial, column.key.clone());
        let open_column = column.clone();
        let mut frame = chip_frame(("plugin_chip", serial as usize), active.is_some(), p)
            .on_click(cx.listener(move |root, e: &ClickEvent, window, cx| {
                root.open_plugin_chip_menu(&open_column, &open_list, e, window, cx);
            }))
            .child(
                div()
                    .pl(px(10.0))
                    .pr(px(2.0))
                    .whitespace_nowrap()
                    .when(active.is_some(), |d| d.text_color(p.accent))
                    .child(label),
            );
        let tail = div().flex().flex_none().items_center().justify_center().w(px(22.0)).h_full();
        if active.is_none() {
            return frame.child(tail.child(find::chevron(p.text_secondary))).into_any_element();
        }
        let remove_list = list.clone();
        let hover = mix(p.layer, p.text, 0.08);
        frame = frame.child(
            tail.child(
                div()
                    .id(("plugin_chip_x", serial as usize))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(m::CHIP_HEIGHT - 6.0))
                    .rounded(px(m::RADIUS_CONTROL as f32))
                    .hover(move |s| s.bg(hover))
                    .tooltip(Tooltip::text(filemar_core::tf!("Remove the {} filter", column.title)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        remove_list.update(cx, |l, cx| {
                            let mut q = l.find().quick.clone();
                            q.marks.retain(|f| f.column != key);
                            l.set_quick(q, cx);
                        });
                    })
                    .child(find::cross(p.accent)),
            ),
        );
        frame.into_any_element()
    }

    /// The choices of a plugin column's chip: any, then the marks the shown items have.
    fn open_plugin_chip_menu(
        &mut self,
        column: &PluginColumn,
        list: &Entity<FileList>,
        e: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (marks, chosen) = {
            let l = list.read(cx);
            let chosen = l.find().quick.marks.iter().find(|f| f.column == column.key).map(|f| f.value.clone());
            (l.plugin_column_values(&column.plugin, &column.id), chosen)
        };
        let dark = crate::theme::palette(Shared::get(cx).settings.theme, window).dark;
        let choose = |filter: Option<MarkFilter>| {
            let (list, key) = (list.clone(), column.key.clone());
            move |_: &mut Window, cx: &mut gpui::App| {
                list.update(cx, |l, cx| {
                    let mut q = l.find().quick.clone();
                    q.marks.retain(|f| f.column != key);
                    q.marks.extend(filter.clone());
                    l.set_quick(q, cx);
                });
            }
        };
        let mut entries = vec![MenuEntry::item(t("Any"), choose(None)).checked(chosen.is_none())];
        if marks.is_empty() {
            entries.push(MenuEntry::item(t("None here"), |_, _| {}).enabled(false));
        }
        for value in marks {
            let filter = MarkFilter {
                column: column.key.clone(),
                plugin: column.plugin.clone(),
                value: value.filter_value(&column.id),
                label: value.label.to_string(),
            };
            let checked = chosen.as_ref() == Some(&filter.value);
            let entry = MenuEntry::item(format!("{}   ({})", value.label, value.count), choose(Some(filter)));
            let mut entry = entry.checked(checked);
            if let Some(color) = value.color(dark) {
                entry = entry.dot(color);
            }
            entries.push(entry);
        }
        let at = point(e.position().x - px(16.0), e.position().y + px(16.0));
        self.open_menu(entries, at, window, cx);
        if let Some((menu, _, _)) = &self.menu {
            menu.update(cx, |menu, _| menu.set_size(px(200.0), None));
        }
    }
}
