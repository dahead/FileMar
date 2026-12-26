//! The status bar as one part: each shown list's status (items, selection, free space, how far a search is, compare
//! totals, the library's books below, the timeline's date, the thumbnails made ahead and its message; split where a split view's halves
//! meet), the file operations' message and summary, and the update's entry. The part owns the command Status bar. It
//! keeps no state: the window hands it what other parts show in the bar ([`StatusInputs`]) and makes the bar a handle
//! that moves the window.

use super::dialog;
use super::part::{CommandTarget, WinCx, WinRead};
use crate::app::views::registry;
use crate::commands::{Cmd, Command};
use crate::list::ListPane;
use crate::prefs::Page;
use crate::update::Phase;
use crate::update::Updater;
use crate::widgets::Tooltip;
use filemar_core::settings::ModeId;
use filemar_i18n::{t, tf};
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m};
use gpui::{
    AnyElement, App, Div, Entity, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};

#[derive(Default)]
pub(super) struct StatusBar;

/// What the bar shows of other parts: the widths that place a split view's divider, the file operations' message and
/// summary.
pub(super) struct StatusInputs {
    /// The navigation pane's width (0 while hidden).
    pub(super) sidebar: f32,
    /// The content row's width as the splitter last measured it (0 before the first measure).
    pub(super) row: f32,
    pub(super) message: Option<AnyElement>,
    pub(super) ops: Option<AnyElement>,
}

impl StatusBar {
    /// The bar, without the window's move handle and resize grip (the window adds them).
    pub(super) fn render(&self, p: &Palette, inputs: StatusInputs, wcx: &mut WinCx<'_, '_>) -> Stateful<Div> {
        // A split view splits the bar where its halves meet: each half's status under it.
        let tabs = wcx.read.tabs();
        let halves = tabs.splits().pair_of(tabs.strip().tabs(), tabs.strip().active());
        let (first, second) = match halves {
            Some((left, right)) => (left, Some(right)),
            None => (tabs.strip().active(), None),
        };
        let split_x = second.map(|_| {
            let row = if inputs.row > 0.0 {
                inputs.row
            } else {
                f32::from(wcx.window.viewport_size().width) - 2.0 * super::frame::margin(p, wcx.window) - inputs.sidebar
            };
            inputs.sidebar + row * tabs.splits().ratio(tabs.strip().tabs(), first).get()
        });
        let left = Self::section(first, p, wcx);
        let right = second.map(|i| Self::section(i, p, wcx));
        div()
            .id("status_bar")
            .relative()
            .flex()
            .flex_none()
            // Across the window: without it the bar took only its content's width, so the items meant for its
            // right end (progress, the resize grip) followed the text at the left.
            .w_full()
            .items_center()
            .h(px(m::STATUS_BAR_HEIGHT))
            .px(px(12.0))
            .gap(px(16.0))
            .border_t_1()
            .text_color(p.text_secondary)
            .dress(&p.surface(Part::StatusBar, State::Rest))
            .text_size(px(m::FONT_SMALL))
            .on_mouse_down(MouseButton::Right, wcx.cx.listener(|_, _, _, _| {}))
            .map(|bar| match (split_x, right) {
                (Some(x), Some(right)) => bar
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(16.0))
                            .w(px((x - 12.0).max(0.0)))
                            .h_full()
                            .overflow_hidden()
                            .border_r_1()
                            .border_color(p.divider)
                            .children(left),
                    )
                    .child(div().flex().items_center().gap(px(16.0)).min_w_0().overflow_hidden().children(right)),
                _ => bar.children(left),
            })
            .children(inputs.message)
            .child(div().flex_1())
            .children(inputs.ops)
            .children(Self::update_entry(p, wcx))
            // Room for the resize grip in the corner.
            .child(div().flex_none().w(px(m::RESIZE_GRIP - 8.0)))
    }

    /// What the bar shows of tab `index`'s list: items, selection, free space, compare totals, the timeline's date
    /// and unit, how far its thumbnails made ahead are and its message.
    fn section(index: usize, p: &Palette, wcx: &mut WinCx<'_, '_>) -> Vec<AnyElement> {
        let Some(pane) = wcx.read.tabs().strip().tabs()[index].content().pane().cloned() else { return Vec::new() };
        let text = pane.read(wcx.cx).shown(wcx.cx).status_text();
        // What it says of the folder comes with the list's page.
        let fade = pane.read(wcx.cx).list().read(wcx.cx).page_fade();
        fade.follow(wcx.window, wcx.cx);
        let visible = fade.coming();
        let compare = text.compare.map(|text| Self::compare_totals(text, pane.clone(), p, wcx));
        let below =
            (text.below.zip(registry().deep_maker())).map(|(text, mode)| Self::below(text, mode, pane.clone(), p, wcx));
        let mut parts = vec![div().flex_none().opacity(visible).child(text.main).into_any_element()];
        // It grows while the search runs: cut off at the end, before the parts after it are.
        parts.extend(text.search.map(|text| div().min_w_0().truncate().child(text).into_any_element()));
        parts.extend(below.map(IntoElement::into_any_element));
        parts.extend(compare.map(IntoElement::into_any_element));
        parts.extend(text.view.map(|text| div().flex_none().opacity(visible).child(text).into_any_element()));
        parts.extend(text.thumbnails.map(|text| div().flex_none().child(text).into_any_element()));
        parts.extend(text.message.map(|shown| {
            let error = shown.is_error();
            div()
                .min_w_0()
                .truncate()
                .when(error, |d| d.text_color(crate::list::ERROR))
                .child(shown.text)
                .into_any_element()
        }));
        parts
    }

    /// A text that acts on `list` when clicked (`act`), then gives the list the focus.
    fn link(
        id: &'static str,
        text: String,
        tooltip: Cmd,
        pane: Entity<ListPane>,
        act: impl Fn(&mut ListPane, &mut gpui::Context<ListPane>) + 'static,
        p: &Palette,
        wcx: &mut WinCx<'_, '_>,
    ) -> Stateful<Div> {
        let hover = p.text;
        div()
            .id((id, pane.entity_id().as_u64()))
            .flex_none()
            .cursor_pointer()
            .hover(move |s| s.text_color(hover).underline())
            .tooltip(Tooltip::text(Command::get(tooltip).text()))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(wcx.cx.listener(move |root, _, window, cx| {
                pane.update(cx, |p, cx| act(p, cx));
                root.focus_list(window, cx);
            }))
            .child(text)
    }

    /// The compare totals: a click selects the differences in that list (Edit → Select differences).
    fn compare_totals(text: String, pane: Entity<ListPane>, p: &Palette, wcx: &mut WinCx<'_, '_>) -> Stateful<Div> {
        let select = |p: &mut ListPane, cx: &mut gpui::Context<ListPane>| {
            p.list().update(cx, |l, cx| l.select_differences(cx));
        };
        Self::link("status_compare", text, Cmd::SelectDifferences, pane, select, p, wcx)
    }

    /// How many items below the folder are selected (the library's books): a click shows `mode` again, the view that
    /// selects them.
    fn below(
        text: String,
        mode: ModeId,
        pane: Entity<ListPane>,
        p: &Palette,
        wcx: &mut WinCx<'_, '_>,
    ) -> Stateful<Div> {
        Self::link("status_below", text, Cmd::View(mode), pane, move |p, cx| p.set_mode(mode, cx), p, wcx)
    }

    /// The update's entry: shown only while an update is available, downloading or ready; a click opens the updates
    /// page of the settings.
    fn update_entry(p: &Palette, wcx: &mut WinCx<'_, '_>) -> Option<AnyElement> {
        let text = match Updater::get(wcx.cx).state().phase() {
            Phase::Available(release) => tf!("update.update_available", release.version),
            Phase::Downloading { done, total: Some(total), .. } => {
                tf!("update.downloading_percent", (*done * 100 / *total).min(100))
            }
            Phase::Downloading { .. } => t("update.downloading").to_owned(),
            Phase::Ready { .. } => t("update.restart_update").to_owned(),
            _ => return None,
        };
        let entry = div()
            .id("update_status")
            .flex_none()
            .px(px(6.0))
            .rounded(px(p.control_radius()))
            .text_color(p.accent)
            .cursor_pointer()
            .hover(|s| s.underline())
            .tooltip(Tooltip::text(t("update.show_update_settings")))
            .on_click(wcx.cx.listener(|root, _, window, cx| {
                root.with_part(dialog::at, window, cx, |d, wcx| d.open_settings(Page::Updates, wcx))
            }))
            .child(text);
        Some(entry.into_any_element())
    }
}

impl CommandTarget for StatusBar {
    /// Its one command, Status bar, is a setting's toggle the window runs.
    fn run(&mut self, _: Cmd, _: &mut WinCx<'_, '_>) {}

    fn enabled(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }

    fn checked(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }
}

pub(super) use super::bars::status_at as at;
