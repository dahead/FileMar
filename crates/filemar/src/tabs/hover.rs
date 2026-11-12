//! The tab preview: a card under a hovered tab (like the browsers' hover cards) with the folder's name and path,
//! its group, and – once the tab's folder was read – the item count and the first items in the tab's order.

use super::{Tab, Tabs, menu};
use crate::theme::{metrics as m, mix};
use filemar_core::i18n::t;
use gpui::{
    AnyView, App, AppContext as _, Context, FontWeight, IntoElement, ParentElement as _, Render, Rgba, SharedString,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

/// Items listed on the card.
const PREVIEW_ITEMS: usize = 8;
const CARD_WIDTH: f32 = 280.0;

#[derive(Clone, Default)]
enum Content {
    #[default]
    NotOpened,
    Loading,
    /// A shell tab: the shell's title.
    Shell(String),
    /// The item count and the first items (name, is folder).
    Items(usize, Vec<(String, bool)>),
}

#[derive(Clone, Default)]
pub struct TabCard {
    title: SharedString,
    path: SharedString,
    group: Option<(String, Rgba)>,
    pinned: bool,
    content: Content,
}

/// The card of `tab`, built when the card is shown (the tooltip builder of a tab finds the tab and calls this).
pub fn card(tabs: &Tabs, tab: &Tab, cx: &App) -> TabCard {
    let shell = tab.terms.active_session().filter(|_| tab.terms.shell_tab);
    let content = match (&tab.list, shell) {
        (_, Some(session)) => Content::Shell(session.read(cx).title()),
        (None, None) => Content::NotOpened,
        (Some(list), None) if list.read(cx).is_loading() => Content::Loading,
        (Some(list), None) => {
            let (count, items) = list.read(cx).preview_items(PREVIEW_ITEMS);
            Content::Items(count, items.map(|(name, dir)| (name.to_owned(), dir)).collect())
        }
    };
    let group =
        tab.group.as_deref().and_then(|g| tabs.group(g)).map(|g| (menu::group_label(&g.name), menu::rgb(g.color)));
    TabCard {
        title: tab.short_title(cx).into_owned().into(),
        path: tab.path.to_string_lossy().into_owned().into(),
        group,
        pinned: tab.pinned,
        content,
    }
}

impl TabCard {
    pub fn into_view(self, cx: &mut App) -> AnyView {
        cx.new(|_| self).into()
    }
}

impl Render for TabCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.try_global::<crate::shared::Shared>().map(|s| s.settings.theme).unwrap_or_default();
        let p = crate::theme::palette(theme, window);
        let small = |text: String, color: Rgba| {
            div().text_size(px(m::FONT_SMALL)).text_color(color).overflow_hidden().whitespace_nowrap().child(text)
        };
        let mut card = div()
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
            .when(self.pinned, |d| d.child(small(t("Pinned tab").to_owned(), p.text_secondary)));
        match &self.content {
            Content::NotOpened => card = card.child(small(t("Not opened yet").to_owned(), p.text_secondary).italic()),
            Content::Loading => card = card.child(small(t("Loading …").to_owned(), p.text_secondary)),
            Content::Shell(title) => card = card.child(small(title.clone(), p.text_secondary)),
            Content::Items(count, items) => {
                card = card.child(div().my(px(3.0)).h(px(1.0)).bg(p.divider));
                if *count == 0 {
                    return card.child(small(t("This folder is empty.").to_owned(), p.text_secondary));
                }
                for (name, dir) in items {
                    // Folders end with a separator, like `ls -F`.
                    let line = small(name.clone(), p.text).text_ellipsis().flex().when(*dir, |d| {
                        d.child(div().text_color(p.text_secondary).child(std::path::MAIN_SEPARATOR_STR))
                    });
                    card = card.child(line);
                }
                if *count > PREVIEW_ITEMS {
                    let more = filemar_core::tf!("… and {} more", count - PREVIEW_ITEMS);
                    card = card.child(small(more, p.text_secondary));
                }
                let total = if *count == 1 { t("1 item").to_owned() } else { filemar_core::tf!("{} items", count) };
                card = card.child(small(total, p.text_secondary).font_weight(FontWeight::SEMIBOLD));
            }
        }
        card
    }
}
