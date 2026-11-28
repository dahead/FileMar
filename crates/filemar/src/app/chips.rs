//! The quick filter chips: kind, size, date modified and file type, and the summary right of them that says what the
//! list shows ("12 of 340 items", "Searching … 120 results") with Stop while a search runs. They stand in the
//! command bar right of its filter field (`filter_field.rs`); while the command bar is hidden they slide in as a bar
//! of their own below the navigation bar. Both open while the search box or the filter field has the keyboard, or a
//! filter, quick filter or search is active.

use super::Root;
use crate::find::chips::{AGES, CHIPS, Chip, KINDS, SIZES};
use crate::find::{self};
use crate::list::FileList;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::Tooltip;
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use filemar_core::listing::filter::QuickFilter;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, point, prelude::FluentBuilder as _,
    px,
};

impl Root {
    /// How far the filter with its chips is open (0 … 1, animated), and the active tab's list.
    pub(super) fn filter_open(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<Entity<FileList>>, f32) {
        let list = self.tabs.active_list().cloned();
        let focused = self.search_focused(window, cx) || self.filter_focused(window, cx);
        let menu_open = self.menu.is_some();
        let wanted = list.as_ref().is_some_and(|l| self.find.wants_bar(l.read(cx), focused, menu_open));
        let now = crate::anim::now();
        let duration = crate::anim::duration(m::MOTION_MOVE, &Shared::get(cx).settings);
        self.find.bar.set(if wanted { 1.0 } else { 0.0 }, now, duration);
        let shown = self.find.bar.get(now, duration);
        if self.find.bar.is_moving(now, duration) {
            crate::anim::request_frame(window, cx);
        }
        if shown <= 0.0 {
            self.find.bar_hovered = false;
        }
        (list, shown)
    }

    /// The chips bar below the navigation bar while the command bar is hidden, at its animated height; `None` while
    /// it is closed.
    pub(super) fn chips_bar(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (list, shown) = self.filter_open(window, cx);
        let list = list?;
        if shown <= 0.0 {
            return None;
        }
        let row = self.chips_row(&list, p, cx).h(px(m::CHIPS_BAR_HEIGHT)).px(px(12.0));
        let row = self.add_summary(row, &list, p, true, cx);
        let bar = div()
            .id("chips_bar")
            .flex_none()
            .h(px(m::CHIPS_BAR_HEIGHT * shown))
            .overflow_hidden()
            .bg(p.layer)
            .on_hover(cx.listener(|root, hovered: &bool, _, cx| {
                root.find.bar_hovered = *hovered;
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(row);
        Some(bar.into_any_element())
    }

    /// The five chips in a row.
    pub(super) fn chips_row(&self, list: &Entity<FileList>, p: &'static Palette, cx: &mut Context<Self>) -> Div {
        let quick = list.read(cx).find().quick.clone();
        let mut row = div().flex().items_center().gap(px(6.0));
        for chip in CHIPS {
            row = row.child(self.chip(chip, &quick, list, p, cx));
        }
        row
    }

    /// Adds the summary (cut off first; with `grow` it takes the free width) and, while a search runs, Stop to `row`.
    pub(super) fn add_summary(
        &self,
        mut row: Div,
        list: &Entity<FileList>,
        p: &'static Palette,
        grow: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut summary = String::new();
        find::summary(list.read(cx), &mut summary);
        row = row.child(
            div()
                .when(grow, |d| d.flex_1())
                .min_w_0()
                .ml(px(8.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .flex()
                .justify_end()
                .text_size(px(m::FONT_SMALL))
                .text_color(p.text_secondary)
                .child(summary),
        );
        if list.read(cx).is_search_running() {
            // A calm bar sliding along while the search goes on (its length is not known).
            row = row.child(
                div().flex_none().ml(px(8.0)).child(crate::widgets::controls::busy_indicator(m::SEARCH_BUSY_WIDTH, p)),
            );
            let stop_list = list.clone();
            row = row.child(
                chip_frame("stop_search", false, p)
                    .w(px(56.0))
                    .justify_center()
                    .ml(px(4.0))
                    .tooltip(Tooltip::text(t("find.stop_searching_results_found")))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        stop_list.update(cx, |l, cx| {
                            l.stop_search();
                            cx.notify();
                        });
                    }))
                    .child(t("find.stop")),
            );
        }
        // A search can be kept as a saved search, a saved search's view edits its search.
        let (saved, searching) = (list.read(cx).in_saved_search(), list.read(cx).search_scope().is_some());
        let action = match (saved, searching) {
            (true, true) => Some((crate::commands::Cmd::EditSavedSearch, t("find.edit_search"))),
            (false, true) => Some((crate::commands::Cmd::NewSavedSearch, t("find.save_search"))),
            _ => None,
        };
        if let Some((cmd, label)) = action {
            let tip = crate::commands::Command::get(cmd);
            let tip = match tip.shortcut_label(cx) {
                Some(keys) => format!("{}  {keys}", tip.text()),
                None => tip.text().to_owned(),
            };
            row = row.child(
                chip_frame("saved_search_action", false, p)
                    .px(px(10.0))
                    .ml(px(4.0))
                    .whitespace_nowrap()
                    .tooltip(Tooltip::text(tip))
                    .on_click(cx.listener(move |root, _, window, cx| root.run_command(cmd, window, cx)))
                    .child(label),
            );
        }
        row
    }

    /// One chip: an inactive one shows its name with a chevron, an active one its choice with a remove button.
    fn chip(
        &self,
        chip: Chip,
        quick: &QuickFilter,
        list: &Entity<FileList>,
        p: &'static Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = chip.is_active(quick);
        let label = if active { chip.value(quick) } else { chip.name().to_owned() };
        let open_list = list.clone();
        let mut frame = chip_frame(("chip", chip as usize), active, p)
            .on_click(cx.listener(move |root, e: &ClickEvent, window, cx| {
                root.open_chip_menu(chip, &open_list, e, window, cx);
            }))
            .child(
                div()
                    .pl(px(10.0))
                    .pr(px(2.0))
                    .whitespace_nowrap()
                    .when(active, |d| d.text_color(p.accent))
                    .child(label),
            );
        let tail = div().flex().flex_none().items_center().justify_center().w(px(22.0)).h_full();
        if active {
            let remove_list = list.clone();
            let hover = mix(p.layer, p.text, 0.08);
            frame = frame.child(
                tail.child(
                    div()
                        .id(("chip_x", chip as usize))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(m::CHIP_HEIGHT - 6.0))
                        .rounded(px(m::RADIUS_CONTROL as f32))
                        .hover(move |s| s.bg(hover))
                        .tooltip(Tooltip::text(chip.remove_tip()))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            remove_list.update(cx, |l, cx| {
                                let mut q = l.find().quick.clone();
                                chip.remove(&mut q);
                                l.set_quick(q, cx);
                            });
                        })
                        .child(find::cross(p.accent)),
                ),
            );
        } else {
            frame = frame.child(tail.child(find::chevron(p.text_secondary)));
        }
        frame.into_any_element()
    }

    /// The choices of `chip`, checked where they apply.
    fn open_chip_menu(
        &mut self,
        chip: Chip,
        list: &Entity<FileList>,
        e: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let q = list.read(cx).find().quick.clone();
        let choice = |label: String, checked: bool, apply: Box<dyn Fn(&mut QuickFilter)>| {
            let list = list.clone();
            MenuEntry::item(label, move |_, cx| {
                list.update(cx, |l, cx| {
                    let mut q = l.find().quick.clone();
                    apply(&mut q);
                    l.set_quick(q, cx);
                });
            })
            .checked(checked)
        };
        let entries: Vec<MenuEntry> = match chip {
            Chip::Kind => KINDS
                .iter()
                .map(|&(v, l)| choice(t(l).to_owned(), q.kind == v, Box::new(move |q| q.kind = v)))
                .collect(),
            Chip::Size => SIZES
                .iter()
                .map(|&(v, l)| choice(t(l).to_owned(), q.min_size == v, Box::new(move |q| q.min_size = v)))
                .collect(),
            Chip::Age => {
                AGES.iter().map(|&(v, l)| choice(t(l).to_owned(), q.age == v, Box::new(move |q| q.age = v))).collect()
            }
            Chip::Type => {
                let top = list.read(cx).top_extensions();
                let mut entries = vec![choice(
                    t("find.any_type").to_owned(),
                    q.extension.is_none(),
                    Box::new(|q| q.extension = None),
                )];
                if top.is_empty() {
                    entries.push(MenuEntry::note(t("find.no_files_here")));
                }
                for (ext, count) in top {
                    let checked = q.extension.as_deref() == Some(ext.as_str());
                    let label = format!(".{ext}   ({count})");
                    entries.push(choice(label, checked, Box::new(move |q| q.extension = Some(ext.clone()))));
                }
                entries
            }
            Chip::Tag => {
                let mut entries =
                    vec![choice(t("find.any_tag").to_owned(), q.tag.is_none(), Box::new(|q| q.tag = None))];
                for def in Shared::get(cx).settings.tags.iter().flatten() {
                    let (name, checked) = (def.name.clone(), q.tag.as_deref() == Some(def.name.as_str()));
                    let entry = choice(def.name.clone(), checked, Box::new(move |q| q.tag = Some(name.clone())));
                    entries.push(entry.dot(crate::tabs::menu::rgb(def.color)));
                }
                entries
            }
        };
        let at = point(e.position().x - px(16.0), e.position().y + px(16.0));
        self.open_menu(entries, at, window, cx);
        if let Some((menu, _, _)) = &self.menu {
            menu.update(cx, |menu, _| menu.set_size(px(200.0), None));
        }
    }
}

/// The rounded frame of a chip (and of the Stop button).
pub(super) fn chip_frame(id: impl Into<gpui::ElementId>, active: bool, p: &Palette) -> gpui::Stateful<gpui::Div> {
    let base = if active { mix(p.layer, p.accent, 0.14) } else { p.layer };
    let (hover, pressed) = (mix(base, p.text, 0.06), mix(base, p.text, 0.12));
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h(px(m::CHIP_HEIGHT))
        .rounded(px(m::CHIP_HEIGHT / 2.0))
        .bg(base)
        .border_1()
        .border_color(if active { mix(p.layer, p.accent, 0.6) } else { p.divider })
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
}
