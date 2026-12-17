//! The quick filter chips: kind, size, date modified and file type, and the summary right of them that says what the
//! filter shows ("12 of 340 items"); with search results "Save search" or "Edit search" (how far the search is,
//! the status bar says). They stand in the
//! command bar right of its filter field; while the command bar is hidden they slide in as a bar
//! of their own below the navigation bar. Both open while the search box or the filter field has the keyboard, or a
//! filter, quick filter or search is active.

use super::Root;
use super::part::{MenuRequest, WinCx, WindowRequest};
use super::search_ui;
use super::search_ui::SearchUi;
use super::toolbar_fit::{BarFit, Measure};
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::find::chips::{CHIPS, Chip, ChipChoice};
use crate::find::{self};
use crate::list::{FileList, ListPane, SearchKind};
use crate::widgets::Tooltip;
use filemar_fs::listing::{ExtCount, QuickFilter};
use filemar_i18n::t;
use filemar_ui_base::color::RgbExt as _;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, point, prelude::FluentBuilder as _, px,
};
use gpui_popup_menu::{MenuEntry, MenuItem, MenuSize};

/// The filter with its chips, as far as it is open.
pub(super) struct FilterOpen {
    /// The active tab's list.
    pub(super) list: Option<Entity<FileList>>,
    /// How far it is open (0 … 1, animated).
    pub(super) shown: f32,
}

impl SearchUi {
    /// How far the filter with its chips is open, and the active tab's list.
    pub(super) fn filter_open(&mut self, wcx: &mut WinCx<'_, '_>) -> FilterOpen {
        let list = wcx.read.active_list();
        let focused = self.search_focused(wcx.window, wcx.cx) || self.filter_focused(wcx.window, wcx.cx);
        // A chip's menu, or a command bar button's (a group collapsed for the filter's width), keeps it open.
        let menu_open = wcx.read.popup_open() || wcx.read.bar_menu_open();
        let wanted = list.as_ref().is_some_and(|l| self.wants_bar(l.read(wcx.cx), focused, menu_open));
        let shown = self.animate_bar(wanted, wcx.window, wcx.cx);
        FilterOpen { list, shown }
    }

    /// The pointer entered or left the filter's section or the chips bar (they stay open while it is over them).
    pub(super) fn bar_hovered(&mut self, hovered: bool, wcx: &mut WinCx<'_, '_>) {
        self.set_bar_hovered(hovered);
        wcx.request(WindowRequest::Notify);
    }

    /// The chips bar below the navigation bar while the command bar or its filter is hidden, at its animated height; `None` while
    /// it is closed.
    pub(super) fn chips_bar(&mut self, p: &'static Palette, wcx: &mut WinCx<'_, '_>) -> Option<AnyElement> {
        let FilterOpen { list, shown } = self.filter_open(wcx);
        let (list, pane) = (list?, wcx.read.active_pane()?);
        if shown <= 0.0 {
            return None;
        }
        let cx = &mut *wcx.cx;
        let row = chips_row(&list, p, cx).h(px(m::CHIPS_BAR_HEIGHT)).px(px(12.0));
        let row = add_summary(row, &list, &pane, p, None, cx);
        let bar = div()
            .id("chips_bar")
            .flex_none()
            .h(px(m::CHIPS_BAR_HEIGHT * shown))
            .overflow_hidden()
            .bg(p.layer)
            .on_hover(cx.listener(|root, hovered: &bool, window, cx| {
                root.with_part(search_ui::at, window, cx, |s, wcx| s.bar_hovered(*hovered, wcx))
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(row);
        Some(bar.into_any_element())
    }
}

/// The five chips in a row.
pub(super) fn chips_row(list: &Entity<FileList>, p: &'static Palette, cx: &mut Context<Root>) -> Div {
    let quick = list.read(cx).find().quick().clone();
    let mut row = div().flex().items_center().gap(px(6.0));
    for chip in CHIPS {
        row = row.child(chip_element(chip, &quick, list, p, cx));
    }
    row
}

/// Adds the summary (cut off first) and, with search results, "Save search" or "Edit search" to `row`. In the
/// command bar (`fit`: its fit to the window's width, which measures the search's action) the summary takes the
/// width it has; in the chips bar it takes the free width.
pub(super) fn add_summary(
    mut row: Div,
    list: &Entity<FileList>,
    pane: &Entity<ListPane>,
    p: &'static Palette,
    fit: Option<&BarFit>,
    cx: &mut Context<Root>,
) -> Div {
    let grow = fit.is_none();
    let mut summary = String::new();
    find::summary(&pane.read(cx).shown(cx), &mut summary);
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
    // A running search says how far it is in the status bar and is stopped there, in the operations panel or with
    // Esc: nothing here comes and goes with it.
    if let Some((cmd, label)) = search_action(list, cx) {
        let tip = crate::commands::Command::get(cmd).tooltip(cx);
        row = row.child(
            chip_frame("saved_search_action", false, p)
                .px(px(10.0))
                .ml(px(4.0))
                .whitespace_nowrap()
                .tooltip(Tooltip::text(tip))
                .on_click(cx.listener(move |root, _, window, cx| root.run_command(cmd, window, cx)))
                .child(label)
                .when_some(fit, |d, fit| d.relative().child(fit.measure(Measure::SearchAction))),
        );
    }
    row
}

/// What the button after the summary does with search results, and its label: a search can be kept as a saved
/// search, a saved search's view edits its search; `None` without search results.
pub(super) fn search_action(list: &Entity<FileList>, cx: &App) -> Option<(Cmd, &'static str)> {
    list.read(cx).search_state().kind().map(|kind| match kind {
        SearchKind::Saved => (Cmd::EditSavedSearch, t("find.edit_search")),
        SearchKind::Typed => (Cmd::NewSavedSearch, t("find.save_search")),
    })
}

/// One chip: an inactive one shows its name with a chevron, an active one its choice with a remove button.
fn chip_element(
    chip: Chip,
    quick: &QuickFilter,
    list: &Entity<FileList>,
    p: &'static Palette,
    cx: &mut Context<Root>,
) -> AnyElement {
    let active = chip.is_active(quick);
    let label = if active { chip.value(quick) } else { chip.name().to_owned() };
    let open_list = list.clone();
    let mut frame = chip_frame(("chip", chip as usize), active, p)
        .on_click(cx.listener(move |root, e: &ClickEvent, window, cx| {
            root.with_part(search_ui::at, window, cx, |_, wcx| chip_menu(chip, &open_list, e, wcx))
        }))
        .child(
            div().pl(px(10.0)).pr(px(2.0)).whitespace_nowrap().when(active, |d| d.text_color(p.accent)).child(label),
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
                            let mut q = l.find().quick().clone();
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

/// A menu entry's label, check and change for each choice of a chip whose value is `now` (`set` puts a choice).
type Choice = (String, bool, Box<dyn Fn(&mut QuickFilter)>);

fn choices<T: ChipChoice>(now: T, set: fn(&mut QuickFilter, T)) -> impl Iterator<Item = Choice> {
    T::ALL.iter().map(move |&v| (v.label().to_owned(), now == v, Box::new(move |q: &mut QuickFilter| set(q, v)) as _))
}

/// The choices of `chip`, checked where they apply.
fn chip_menu(chip: Chip, list: &Entity<FileList>, e: &ClickEvent, wcx: &mut WinCx<'_, '_>) {
    let cx = &mut *wcx.cx;
    let q = list.read(cx).find().quick().clone();
    let choice = |label: String, checked: bool, apply: Box<dyn Fn(&mut QuickFilter)>| {
        let list = list.clone();
        MenuItem::new(label, move |_, cx| {
            list.update(cx, |l, cx| {
                let mut q = l.find().quick().clone();
                apply(&mut q);
                l.set_quick(q, cx);
            });
        })
        .checked(checked)
    };
    let entries: Vec<MenuEntry> = match chip {
        Chip::Kind => choices(q.kind, |q, v| q.kind = v).map(|(l, c, f)| choice(l, c, f).into()).collect(),
        Chip::Size => choices(q.min_size, |q, v| q.min_size = v).map(|(l, c, f)| choice(l, c, f).into()).collect(),
        Chip::Age => choices(q.age, |q, v| q.age = v).map(|(l, c, f)| choice(l, c, f).into()).collect(),
        Chip::Type => {
            let top = list.read(cx).top_extensions();
            let mut entries = vec![
                choice(t("find.any_type").to_owned(), q.extension.is_none(), Box::new(|q| q.extension = None)).into(),
            ];
            if top.is_empty() {
                entries.push(MenuItem::note(t("find.no_files_here")).into());
            }
            for ExtCount { ext, count } in top {
                let checked = q.extension.as_ref() == Some(&ext);
                let label = format!(".{ext}   ({count})");
                entries.push(choice(label, checked, Box::new(move |q| q.extension = Some(ext.clone()))).into());
            }
            entries
        }
        Chip::Tag => {
            let mut entries =
                vec![choice(t("find.any_tag").to_owned(), q.tag.is_none(), Box::new(|q| q.tag = None)).into()];
            for def in SettingsStore::read(cx).list.tags.iter().flatten() {
                let (tag, checked) = (def.id(), q.tag.as_ref().is_some_and(|t| def.is(t)));
                let entry = choice(def.name.to_string(), checked, Box::new(move |q| q.tag = Some(tag.clone())));
                entries.push(entry.dot(def.color.to_rgba()).into());
            }
            entries
        }
    };
    let at = point(e.position().x - px(16.0), e.position().y + px(16.0));
    wcx.request(WindowRequest::Menu(MenuRequest::Entries(entries, at, Some(MenuSize::wide(px(200.0))))));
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
