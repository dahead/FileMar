//! The quick filter chips bar below the command bar: it slides in while the search box has the keyboard, a filter,
//! quick filter or search is active, or the command bar's quick filter button pins it. Chips for kind, size, date
//! modified and file type; the summary at the right end says what the list shows ("12 of 340 items",
//! "Searching … 120 results") with Stop while a search runs.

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
    AnyElement, ClickEvent, Context, Entity, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, point, prelude::FluentBuilder as _, px,
};

impl Root {
    /// The chips bar at its animated height; `None` while it is hidden.
    pub(super) fn chips_bar(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let list = self.tabs.active_list().cloned();
        let focused = self.search_focused(window, cx);
        let menu_open = self.menu.is_some();
        let wanted = list.as_ref().is_some_and(|l| self.find.wants_bar(l.read(cx), focused, menu_open));
        let now = crate::anim::now();
        let duration = crate::anim::duration(m::MOTION_MOVE, &Shared::get(cx).settings);
        self.find.bar.set(if wanted { 1.0 } else { 0.0 }, now, duration);
        let shown = self.find.bar.get(now, duration);
        if self.find.bar.is_moving(now, duration) {
            crate::anim::request_frame(window, cx);
        }
        let list = list?;
        if shown <= 0.0 {
            self.find.bar_hovered = false;
            return None;
        }
        let (quick, running) = {
            let l = list.read(cx);
            (l.find().quick.clone(), l.is_search_running())
        };
        let mut row = div().flex().items_center().h(px(m::CHIPS_BAR_HEIGHT)).px(px(12.0)).gap(px(6.0));
        for chip in CHIPS {
            row = row.child(self.chip(chip, &quick, &list, p, cx));
        }
        row = row.children(self.plugin_chips(&list, p, cx));
        let mut summary = String::new();
        find::summary(list.read(cx), &mut summary);
        row = row.child(
            div()
                .flex_1()
                .min_w(px(40.0))
                .ml(px(4.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .flex()
                .justify_end()
                .text_size(px(m::FONT_SMALL))
                .text_color(p.text_secondary)
                .child(summary),
        );
        if running {
            let stop_list = list.clone();
            row = row.child(
                chip_frame("stop_search", false, p)
                    .w(px(56.0))
                    .justify_center()
                    .ml(px(4.0))
                    .tooltip(Tooltip::text(t("Stop searching (the results found so far stay)")))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        stop_list.update(cx, |l, cx| {
                            l.stop_search();
                            cx.notify();
                        });
                    }))
                    .child(t("Stop")),
            );
        }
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
                let mut entries =
                    vec![choice(t("Any type").to_owned(), q.extension.is_none(), Box::new(|q| q.extension = None))];
                if top.is_empty() {
                    entries.push(MenuEntry::item(t("No files here"), |_, _| {}).enabled(false));
                }
                for (ext, count) in top {
                    let checked = q.extension.as_deref() == Some(ext.as_str());
                    let label = format!(".{ext}   ({count})");
                    entries.push(choice(label, checked, Box::new(move |q| q.extension = Some(ext.clone()))));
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

    /// The command bar's quick filter button: pins the chips bar open or lets it go.
    pub(super) fn toggle_quick_filters(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.find.bar_pinned = !self.find.bar_pinned;
        cx.notify();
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
