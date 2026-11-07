//! The tab preview: a card under a hovered tab (like the browsers' hover cards) with the folder's name and path,
//! its group, whether it is pinned and – once the tab's folder was read – its item count.

use super::{Tab, Tabs, menu};
use crate::theme::{metrics as m, mix};
use filemar_core::i18n::t;
use gpui::{
    AnyView, App, AppContext as _, Context, FontWeight, IntoElement, ParentElement as _, Render, Rgba, SharedString,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

const CARD_WIDTH: f32 = 280.0;

#[derive(Clone)]
enum Content {
    NotOpened,
    Loading,
    Items(usize),
}

#[derive(Clone)]
pub struct TabCard {
    title: SharedString,
    path: SharedString,
    group: Option<(String, Rgba)>,
    pinned: bool,
    content: Content,
}

/// The tooltip builder for tab `index` (`.tooltip(card(..))`).
pub fn card(tabs: &Tabs, tab: &Tab, cx: &App) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let content = match &tab.list {
        None => Content::NotOpened,
        Some(list) if list.read(cx).is_loading() => Content::Loading,
        Some(list) => Content::Items(list.read(cx).shown_count()),
    };
    let group =
        tab.group.as_deref().and_then(|g| tabs.group(g)).map(|g| (menu::group_label(&g.name), menu::rgb(g.color)));
    let card = TabCard {
        title: tab.title().into_owned().into(),
        path: tab.path.to_string_lossy().into_owned().into(),
        group,
        pinned: tab.pinned,
        content,
    };
    move |_, cx| {
        let card = card.clone();
        cx.new(|_| card).into()
    }
}

impl Render for TabCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.try_global::<crate::shared::Shared>().map(|s| s.settings.theme).unwrap_or_default();
        let p = crate::theme::palette(theme, window);
        let small = |text: String, color: Rgba| div().text_size(px(m::FONT_SMALL)).text_color(color).child(text);
        let state = match self.content {
            Content::NotOpened => t("Not opened yet").to_owned(),
            Content::Loading => t("Loading …").to_owned(),
            Content::Items(0) => t("This folder is empty.").to_owned(),
            Content::Items(1) => t("1 item").to_owned(),
            Content::Items(n) => filemar_core::tf!("{} items", n),
        };
        div()
            .w(px(CARD_WIDTH))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .px(px(10.0))
            .py(px(8.0))
            .rounded(px(m::RADIUS_OVERLAY as f32))
            .bg(p.popup)
            .border_1()
            .border_color(mix(p.divider, p.text, 0.2))
            .shadow_md()
            .text_color(p.text)
            .text_size(px(m::FONT_BODY))
            .child(div().font_weight(FontWeight::SEMIBOLD).overflow_hidden().text_ellipsis().child(self.title.clone()))
            .child(small(self.path.to_string(), p.text_secondary))
            .when_some(self.group.clone(), |d, (name, color)| d.child(small(format!("●  {name}"), color)))
            .when(self.pinned, |d| d.child(small(t("Pinned tab").to_owned(), p.text_secondary)))
            .child(small(state, p.text_secondary))
    }
}
