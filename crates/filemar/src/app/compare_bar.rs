//! The compare bar: while the two lists are compared it slides open below the command bar with one chip per mark
//! (its color, symbol and count; a click shows only those items in the focused list), a chip that hides the same
//! items, buttons to the previous / next difference and to copy the differences to the right / left list, the compare
//! mode (View → Compare options ▸), while files are compared byte by byte how far it is with an × that
//! stops it, and an × that ends comparing.

use super::Root;
use crate::commands::{Cmd, Command};
use crate::list::{CompareShow, FILTER_MARKS};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::toolbar::{self, Glyph, Item};
use crate::widgets::Tooltip;
use filemar_core::compare::{CompareCounts, CompareMark, CompareMode};
use filemar_core::i18n::t;
use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, point, prelude::FluentBuilder as _, px,
};

impl Root {
    /// The compare bar at its animated height; `None` while it is closed.
    pub(super) fn compare_bar(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let comparing = self.compare.on && self.tabs.active_partner().is_some();
        let now = crate::anim::now();
        let duration = crate::anim::duration(m::MOTION_MOVE, &Shared::get(cx).settings);
        self.compare.bar.set(if comparing { 1.0 } else { 0.0 }, now, duration);
        let shown = self.compare.bar.get(now, duration);
        if self.compare.bar.is_moving(now, duration) {
            crate::anim::request_frame(window, cx);
        }
        // Closing keeps the last row while it slides away (the lists may have no marks any more).
        if shown <= 0.0 {
            return None;
        }
        let list = self.active_list()?;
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
        for (k, mark) in FILTER_MARKS.into_iter().enumerate() {
            let (count, label) = mark_label(mark, &c);
            let toggled = CompareShow { only: toggle(show.only, k), ..show };
            let target = list.clone();
            let chip = super::chips::chip_frame(("compare_chip", k), show.only[k], p)
                .px(px(10.0))
                .gap(px(6.0))
                .when(count == 0 && !show.only[k], |d| d.text_color(p.text_tertiary))
                .tooltip(Tooltip::text(t("list.compare_chip_tip")))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| target.update(cx, |l, cx| l.set_compare_show(toggled, cx)))
                .child(dot(crate::list::mark_color(mark, p)))
                .child(div().whitespace_nowrap().child(label));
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
                .child(filemar_core::tf!("list.compare_hide_same", c.same)),
        );
        let buttons = [
            ("compare_prev", Glyph::ArrowUp, Cmd::GoToDifference(false)),
            ("compare_next", Glyph::ArrowDown, Cmd::GoToDifference(true)),
            ("compare_copy_right", Glyph::ArrowRight, Cmd::CopyDifferences(true)),
            ("compare_copy_left", Glyph::ArrowLeft, Cmd::CopyDifferences(false)),
        ];
        for (id, glyph, cmd) in buttons {
            if id == "compare_copy_right" {
                row = row.child(toolbar::divider(p));
            }
            let item = Item::icon(id, glyph).enabled(self.command_enabled(cmd, cx)).tooltip(toolbar::tooltip(
                Command::get(cmd).text(),
                Some(cmd),
                cx,
            ));
            row = row.child(self.run_button(item, cmd, p, cx));
        }
        row = row.child(div().flex_1());
        if let Some((done, total)) = progress {
            row = row.child(self.compare_progress_chip(done, total, p, cx));
        }
        row = row.child(self.compare_mode_chip(p, cx)).child(close_button(p, cx));
        let bar = div()
            .id("compare_bar")
            .flex_none()
            .h(px(m::CHIPS_BAR_HEIGHT * shown))
            .overflow_hidden()
            .bg(p.layer)
            .border_b_1()
            .border_color(p.divider)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(row);
        Some(bar.into_any_element())
    }

    /// The compare mode with a chevron; its menu is the options of View → Compare ▸.
    fn compare_mode_chip(&self, p: &'static Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let options = Shared::get(cx).settings.compare;
        let mode = crate::commands::Command::get(Cmd::CompareMode(options.mode)).text();
        super::chips::chip_frame(
            "compare_mode",
            options.mode != CompareMode::Fast || options.ignore_hour || options.subfolders,
            p,
        )
        .pl(px(10.0))
        .tooltip(Tooltip::text(t("cmd.compare_by")))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|root, e: &ClickEvent, window, cx| root.open_compare_mode_menu(e, window, cx)))
        .child(div().whitespace_nowrap().child(mode))
        .child(div().flex().items_center().justify_center().w(px(22.0)).child(crate::find::chevron(p.text_secondary)))
    }

    fn open_compare_mode_menu(&mut self, e: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let cmds = [
            Cmd::CompareMode(CompareMode::Fast),
            Cmd::CompareMode(CompareMode::Content),
            Cmd::CompareMode(CompareMode::Size),
            Cmd::CompareIgnoreHour,
            Cmd::CompareSubfolders,
            Cmd::CompareNavigateTogether,
        ];
        let mut entries: Vec<_> = cmds.iter().map(|&c| self.command_entry(c, window, cx)).collect();
        entries.insert(3, crate::widgets::menu::MenuEntry::Separator);
        entries.insert(6, crate::widgets::menu::MenuEntry::Separator);
        let at = point(e.position().x - px(16.0), e.position().y + px(16.0));
        self.open_menu(entries, at, window, cx);
    }

    /// "Contents 3 of 40" with an × that stops the byte comparison (the times decide for the rest).
    fn compare_progress_chip(
        &self,
        done: usize,
        total: usize,
        p: &'static Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        super::chips::chip_frame("compare_progress", true, p)
            .pl(px(10.0))
            .child(div().whitespace_nowrap().text_color(p.accent).child(filemar_core::tf!(
                "list.compare_contents",
                done,
                total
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
                    .on_click(cx.listener(|root, _, _, cx| {
                        cx.stop_propagation();
                        root.stop_content_compare(cx);
                    }))
                    .child(crate::find::cross(p.accent)),
            )
    }
}

/// The count of `mark` and its chip text ("3 newer").
fn mark_label(mark: CompareMark, c: &CompareCounts) -> (usize, String) {
    use filemar_core::tf;
    match mark {
        CompareMark::OnlyHere => (c.only_here, tf!("list.only_here", c.only_here)),
        CompareMark::Newer => (c.newer, tf!("list.newer", c.newer)),
        CompareMark::Older => (c.older, tf!("list.older", c.older)),
        CompareMark::Different | CompareMark::Same => (c.different, tf!("list.different", c.different)),
    }
}

fn toggle(mut only: [bool; 4], k: usize) -> [bool; 4] {
    only[k] = !only[k];
    only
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
        .rounded(px(m::RADIUS_CONTROL as f32))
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
