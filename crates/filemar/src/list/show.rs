//! The list's element: the painted canvas ([`super::canvas`]) with the inline rename field and the tooltips of
//! shortened names on top, and the status bar text of the list ([`FileList::status_text`]).

use super::geom::Rect;
use super::view::view_of;
use super::{FileList, canvas};
use crate::shared::Shared;
use crate::theme::{self, metrics as m};
use crate::widgets::{self, Tooltip};
use filemar_core::i18n::t;
use filemar_core::tf;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

/// What the window's status bar shows for the list.
pub struct StatusText {
    /// "1,234 items  ·  3 selected  ·  2.1 MB  ·  12 GB free".
    pub main: String,
    /// The last message (an error in the error color).
    pub message: Option<(String, bool)>,
    /// "Compare: 2 only here · 1 newer" while comparing (a click selects the differences).
    pub compare: Option<String>,
    /// "5 selected in subfolders" while the library's books below the folder are selected (a click shows the
    /// library).
    pub below: Option<String>,
    /// What a drawn view says of itself: "Timeline: Date created · months" (the date and unit the timeline
    /// shows), the sizes a space view shows.
    pub view: Option<String>,
}

impl Render for FileList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(Shared::get(cx).settings.theme, window);
        self.core.palette = p;
        self.ensure_rename_input(window, cx);
        let root = div()
            .id("file_list")
            .key_context("FileList")
            .track_focus(&self.core.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(p.content)
            .text_color(p.text)
            .text_size(px(m::FONT_BODY))
            .child(canvas::element(cx.entity()));
        let mut root = self.drag_and_drop(root, cx);
        let view = view_of(self.core.mode());
        let origin = view.origin(self);
        if let Some(tip) = view.tip(self) {
            root = root.child(overlay(tip.rect, origin).id(tip.id).tooltip(Tooltip::text(tip.text)));
        } else if let Some((rect, item)) = self.core.pointer.tip.filter(|t| (t.1 as usize) < self.core.listing.len()) {
            let name = view.item_tip(self, item);
            root = root.child(overlay(rect, origin).id(("name_tip", item as usize)).tooltip(Tooltip::text(name)));
        }
        if let Some(rect) = self.rename_rect()
            && let Some(r) = &self.rename
            && let Some((input, _)) = &r.input
        {
            let field: AnyElement = widgets::text_field(input, p, window, cx).size_full().into_any_element();
            root = root.child(overlay(rect, origin).child(field));
            if let Some(problem) = r.problem {
                let tip = div()
                    .absolute()
                    .left(px(rect.left() - origin.0))
                    .top(px(rect.bottom() - origin.1 + 2.0))
                    .px(px(6.0))
                    .py(px(3.0))
                    .rounded(px(m::RADIUS_CONTROL as f32))
                    .bg(p.popup)
                    .border_1()
                    .border_color(p.divider)
                    .text_size(px(m::FONT_SMALL))
                    .text_color(super::paint::ERROR)
                    .child(problem);
                root = root.child(tip);
            }
        }
        root
    }
}

/// An absolutely placed box over `rect` (window coordinates) inside the list at `origin`.
fn overlay(rect: Rect, origin: (f32, f32)) -> gpui::Div {
    div()
        .absolute()
        .left(px(rect.left() - origin.0))
        .top(px(rect.top() - origin.1))
        .w(px(rect.width()))
        .h(px(rect.height()))
}

impl FileList {
    /// Window position of the grid's top left corner (with the details' header) in the last paint.
    pub(super) fn grid_origin(&self) -> (f32, f32) {
        let top =
            if self.core.mode() == filemar_core::settings::ViewMode::Details { m::LIST_HEADER_HEIGHT } else { 0.0 };
        (self.core.body.left(), self.core.body.top() - top)
    }

    /// Status bar text: item count, selection with total size, loading state, free space, compare state, the
    /// timeline's date and unit and the last message.
    pub fn status_text(&self) -> StatusText {
        let mut number = String::new();
        super::format::thousands(self.core.view.len() as u64, &mut number);
        let mut text = filemar_core::tn!("common.items", self.core.view.len(), number);
        if self.is_loading() {
            text.push_str(t("list.loading_suffix"));
        }
        let count = self.core.sel.count();
        if count > 0 {
            number.clear();
            super::format::thousands(count as u64, &mut number);
            text.push_str("  ·  ");
            text.push_str(&tf!("list.selected", number));
            let summary = self.selection_summary();
            if summary.files > 0 {
                let mut size = String::new();
                super::format::size_human(summary.bytes, &mut size);
                text.push_str("  ·  ");
                text.push_str(&size);
            }
        }
        if let Some(disk) = self.disk {
            let mut free = String::new();
            super::format::size_human(disk.free, &mut free);
            text.push_str("  ·  ");
            text.push_str(&tf!("list.free", free));
        }
        let mut compare = String::new();
        self.compare_summary(&mut compare);
        StatusText {
            main: text,
            message: self.message.clone(),
            compare: (!compare.is_empty()).then_some(compare),
            below: self.deep_status(),
            view: self
                .read_views(|v, vcx| v.timeline.status(vcx))
                .or_else(|| self.read_views(|v, vcx| v.space.status(vcx)))
                .or_else(|| self.read_views(|v, vcx| v.calendar.status(vcx))),
        }
    }
}
