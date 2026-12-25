//! The compare bar: while the two lists are compared it slides open below the command bar with one chip per mark
//! (its color, symbol and count; a click shows only those items in the focused list), a chip that hides the same
//! items, buttons to the previous / next difference and to copy the differences to the right / left list, the compare
//! mode (View → Compare options ▸), while files are compared byte by byte how far it is with an × that
//! stops it, and an × that ends comparing.

use super::Root;
use super::compare;
use super::compare::CompareSession;
use super::part::{MenuRequest, WinCx, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::list::{CompareShow, filter_mark_label};
use crate::tabs::Half;
use crate::toolbar::{self, Glyph, Item};
use crate::widgets::Tooltip;
use filemar_core::step::Step;
use filemar_fs::compare::{CompareMode, FilterMark, Progress};
use filemar_i18n::t;
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, point, prelude::FluentBuilder as _, px,
};

/// A button of the bar that runs a command.
#[derive(Clone, Copy)]
pub(super) struct BarButton {
    id: &'static str,
    glyph: Glyph,
    pub(super) cmd: Cmd,
    /// A divider stands before it: it starts a group of buttons.
    divider_before: bool,
}

impl BarButton {
    const fn new(id: &'static str, glyph: Glyph, cmd: Cmd) -> Self {
        BarButton { id, glyph, cmd, divider_before: false }
    }

    const fn after_divider(self) -> Self {
        BarButton { divider_before: true, ..self }
    }

    /// The button with whether its command can run now.
    pub(super) fn ready(self, enabled: bool) -> ReadyButton {
        ReadyButton { button: self, enabled }
    }
}

/// A [`BarButton`] and whether its command can run now.
#[derive(Clone, Copy)]
pub(super) struct ReadyButton {
    button: BarButton,
    enabled: bool,
}

/// The bar's buttons: previous / next difference, copy the differences to the right / left list.
pub(super) const BUTTONS: [BarButton; 4] = [
    BarButton::new("compare_prev", Glyph::ArrowUp, Cmd::GoToDifference(Step::Previous)),
    BarButton::new("compare_next", Glyph::ArrowDown, Cmd::GoToDifference(Step::Next)),
    BarButton::new("compare_copy_right", Glyph::ArrowRight, Cmd::CopyDifferences(Half::Right)).after_divider(),
    BarButton::new("compare_copy_left", Glyph::ArrowLeft, Cmd::CopyDifferences(Half::Left)),
];

impl CompareSession {
    /// The compare bar at its animated height (`buttons`: [`BUTTONS`] with whether each can run); `None` while it
    /// is closed.
    pub(super) fn bar(
        &mut self,
        buttons: [ReadyButton; 4],
        p: &'static Palette,
        wcx: &mut WinCx<'_, '_>,
    ) -> Option<AnyElement> {
        let comparing = self.is_on() && wcx.read.tabs().other_half().is_some();
        let shown = self.bar_shown(comparing, wcx.window, wcx.cx);
        // Closing keeps the last row while it slides away (the lists may have no marks any more).
        if shown <= 0.0 {
            return None;
        }
        let list = wcx.read.active_list()?;
        let cx = &mut *wcx.cx;
        let (totals, show, progress) = {
            let l = list.read(cx);
            (l.compare_totals(), l.compare_show(), l.compare_progress())
        };
        let c = totals.unwrap_or_default();
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(m::CHIPS_BAR_HEIGHT))
            .px(px(12.0))
            .child(div().flex_none().mr(px(4.0)).text_color(p.text_secondary).child(t("list.compare_bar")));
        for (k, mark) in FilterMark::ALL.into_iter().enumerate() {
            let count = c.of(mark);
            let chosen = show.only.contains(mark);
            let toggled = CompareShow { only: show.only.toggled(mark), ..show };
            let target = list.clone();
            let chip = super::chips::chip_frame(("compare_chip", k), chosen, p)
                .px(px(10.0))
                .gap(px(6.0))
                .when(count == 0 && !chosen, |d| d.text_color(p.text_tertiary))
                .tooltip(Tooltip::text(t("list.compare_chip_tip")))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| target.update(cx, |l, cx| l.set_compare_show(toggled, cx)))
                .child(dot(crate::list::mark_color(mark.mark(), p)))
                .child(div().whitespace_nowrap().child(filter_mark_label(mark, count)));
            row = row.child(chip);
        }
        let target = list.clone();
        let hide = CompareShow { hide_same: !show.hide_same, ..show };
        row = row.child(
            super::chips::chip_frame("compare_hide_same", show.hide_same, p)
                .px(px(10.0))
                .whitespace_nowrap()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| target.update(cx, |l, cx| l.set_compare_show(hide, cx)))
                .child(filemar_i18n::tf!("list.compare_hide_same", c.same)),
        );
        for ReadyButton { button, enabled } in buttons {
            if button.divider_before {
                row = row.child(toolbar::divider(p));
            }
            let tooltip = Command::get(button.cmd).tooltip(cx);
            let item = Item::icon(button.id, button.glyph).enabled(enabled).tooltip(tooltip);
            row = row.child(super::toolbar::run_button(item, button.cmd, p, cx));
        }
        row = row.child(div().flex_1());
        if let Some(progress) = progress {
            row = row.child(progress_chip(progress, p, cx));
        }
        row = row.child(mode_chip(p, cx)).child(close_button(p, cx));
        let bar = div()
            .id("compare_bar")
            .flex_none()
            .h(px(m::CHIPS_BAR_HEIGHT * shown))
            .overflow_hidden()
            .border_b_1()
            .dress(&p.surface(Part::Bar, State::Rest))
            .border_color(p.divider)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(row);
        Some(bar.into_any_element())
    }
}

/// The compare mode with a chevron; its menu is the options of View → Compare ▸.
fn mode_chip(p: &'static Palette, cx: &mut Context<Root>) -> impl IntoElement {
    let options = SettingsStore::read(cx).search.compare;
    let mode = crate::commands::Command::get(Cmd::CompareMode(options.mode)).text();
    super::chips::chip_frame("compare_mode", !options.is_default(), p)
        .pl(px(10.0))
        .tooltip(Tooltip::text(t("cmd.compare_by")))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|root, e: &ClickEvent, window, cx| root.ask(mode_menu(e), window, cx)))
        .child(div().whitespace_nowrap().child(mode))
        .child(
            div().flex().items_center().justify_center().w(px(22.0)).child(crate::find::chevron(p.text_secondary, p)),
        )
}

/// The options of View → Compare ▸ as a menu below the pointer.
fn mode_menu(e: &ClickEvent) -> WindowRequest {
    let cmds = vec![
        Some(Cmd::CompareMode(CompareMode::Fast)),
        Some(Cmd::CompareMode(CompareMode::Content)),
        Some(Cmd::CompareMode(CompareMode::Size)),
        None,
        Some(Cmd::CompareIgnoreHour),
        Some(Cmd::CompareSubfolders),
        None,
        Some(Cmd::CompareNavigateTogether),
    ];
    WindowRequest::Menu(MenuRequest::Commands(cmds, point(e.position().x - px(16.0), e.position().y + px(16.0))))
}

/// "Contents 3 of 40" with an × that stops the byte comparison (the times decide for the rest).
fn progress_chip(progress: Progress, p: &'static Palette, cx: &mut Context<Root>) -> impl IntoElement {
    super::chips::chip_frame("compare_progress", true, p)
        .pl(px(10.0))
        .child(div().whitespace_nowrap().text_color(p.accent).child(filemar_i18n::tf!(
            "list.compare_contents",
            progress.done,
            progress.total
        )))
        .child(
            div()
                .id("compare_stop")
                .flex()
                .items_center()
                .justify_center()
                .w(px(22.0))
                .h_full()
                .tooltip(Tooltip::text(t("list.compare_stop_contents")))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|root, _, window, cx| {
                    cx.stop_propagation();
                    root.with_part(compare::at, window, cx, |c, wcx| c.stop_content(wcx));
                }))
                .child(crate::find::cross(p.accent)),
        )
}

/// Ends comparing (View → Compare the two lists).
fn close_button(p: &'static Palette, cx: &mut Context<Root>) -> impl IntoElement {
    let (hover, pressed) = (mix(p.layer, p.text, 0.08), mix(p.layer, p.text, 0.14));
    div()
        .id("compare_close")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(m::CHIP_HEIGHT))
        .rounded(px(p.control_radius()))
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
        .tooltip(Tooltip::text(t("list.compare_end")))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|root, _, window, cx| root.run_command(Cmd::CompareLists, window, cx)))
        .child(crate::find::cross(p.text_secondary))
}

/// The mark's color as a small dot (the bar in the list has the same color).
fn dot(color: Option<gpui::Rgba>) -> impl IntoElement {
    let size = m::FONT_SMALL - 2.0;
    div().flex_none().size(px(size)).rounded(px(size / 2.0)).when_some(color, |d, c| d.bg(c))
}
