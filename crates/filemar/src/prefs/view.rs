//! Drawing of the settings window: search box and page list on the left, the page (or the search results over
//! all pages) on the right in a scroll area, "Close" at the bottom. Keys: Esc clears the search or closes, Tab
//! moves through the search box, the page list (one stop, like a list in Windows: Up, Down, Home and End choose the
//! page) and the page's controls, a recorded shortcut takes every key first.

use super::rows::Rows;
use super::{
    Page, SettingsDialog, SettingsEvent, about, custom, dates, favorites, files, folder_apps, icons, pages, sections,
    shortcuts, updates,
};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use crate::widgets::controls::{help_text, nav_item};
use crate::widgets::{button, modal, scroll, text_field};
use filemar_core::i18n::t;
use filemar_core::settings::Settings;
use gpui::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

impl Render for SettingsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
        // The language may have changed since the field was made.
        self.search.update(cx, |s, _| s.set_placeholder(t("prefs.find_settings")));
        let screen = window.viewport_size();
        let width = m::SETTINGS_WIDTH.min(f32::from(screen.width) - 96.0);
        let height = m::SETTINGS_HEIGHT.min(f32::from(screen.height) - 96.0);
        let column = self.pages(p, window, cx);
        let content = scroll::scroll_area("settings-page", &self.scroll, column, m::SETTINGS_SPACE_L, p);
        modal::dialog_frame(width, p)
            .id("settings")
            .h(px(height))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(m::SETTINGS_SPACE_M))
                    .child(self.nav(p, window, cx))
                    .child(div().w(px(1.0)).h_full().bg(p.divider).mx(px(m::SETTINGS_SPACE_M)))
                    .child(div().flex().flex_col().flex_1().min_w_0().child(content).child(self.footer(p, cx))),
            )
    }
}

impl SettingsDialog {
    fn key_down(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.shortcuts.recording() {
            cx.stop_propagation();
            if shortcuts::capture(&mut self.shortcuts, &e.keystroke, cx) {
                cx.notify();
            }
            cx.notify();
            return;
        }
        match e.keystroke.key.as_str() {
            "escape" => {
                if self.search.read(cx).text().is_empty() {
                    cx.emit(SettingsEvent::Close);
                } else {
                    self.search.update(cx, |s, cx| s.set_text("", cx));
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn nav(&mut self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let searching = !self.search.read(cx).text().trim().is_empty();
        let mut nav = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(m::SETTINGS_NAV_WIDTH))
            .gap(px(m::SETTINGS_SPACE_S / 2.0))
            .child(text_field(&self.search, p, window, cx).mb(px(m::SETTINGS_SPACE_M)));
        for page in Page::ALL.into_iter() {
            let selected = !searching && page == self.page;
            let color = if selected { p.text } else { p.text_secondary };
            let item = nav_item(("page", page as usize), icons::page_icon(page, color), page.title(), selected, p);
            // Only the shown page's entry is a Tab stop; a click on another one moves it there.
            let item = if page == self.page {
                item.focus_handle(&self.nav_focus).on_key_down(cx.listener(Self::nav_key))
            } else {
                item.passive()
            };
            nav = nav.child(item.on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.nav_focus, cx);
                this.show_page(page, window, cx);
            })));
        }
        nav
    }

    /// Up, Down, Home and End on the page list show the page above, below, first or last.
    fn nav_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = e.keystroke.modifiers;
        if m.control || m.alt || m.shift || m.platform {
            return;
        }
        let pages: Vec<Page> = Page::ALL.into_iter().collect();
        let (at, last) = (pages.iter().position(|&page| page == self.page).unwrap_or(0), pages.len().saturating_sub(1));
        let to = match e.keystroke.key.as_str() {
            "up" => at.saturating_sub(1),
            "down" => (at + 1).min(last),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        cx.stop_propagation();
        let searching = !self.search.read(cx).text().trim().is_empty();
        if let Some(&page) = pages.get(to)
            && (to != at || searching)
        {
            self.show_page(page, window, cx);
            // `show_page` gives the Shortcuts page's recorder the focus; the list keeps it while it is walked.
            window.focus(&self.nav_focus, cx);
        }
    }

    fn footer(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S))
            .pt(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S))
            .child(help_text(t("prefs.changes_take_effect_immediately"), p))
            .child(
                button("close", t("common.close"), p)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Close))),
            )
    }

    /// The shown page, or every page through the search filter.
    fn pages(&mut self, p: &'static Palette, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let search = self.search.read(cx).text().trim().to_owned();
        let filter = search.to_lowercase();
        let mut rows = Rows::new(&filter, p, self.menus.view());
        if !rows.searching() {
            rows.anchor = self.anchor.map(t);
        }
        // One copy per render, not one per page (the pages need `cx` while they read the settings).
        let settings = Shared::get(cx).settings.clone();
        if rows.searching() {
            for page in Page::ALL.into_iter() {
                self.page_rows(page, &settings, &mut rows, window, cx);
            }
            if rows.shown == 0 {
                let text = filemar_core::tf!("prefs.no_settings_match", search);
                rows.add(div().pt(px(m::SETTINGS_SPACE_XL)).text_color(p.text_secondary).child(text));
            }
        } else {
            self.page_rows(self.page, &settings, &mut rows, window, cx);
            // Opened for one section: scrolled there once its heading is laid out.
            if let Some(ix) = rows.anchor_ix.take() {
                self.scroll.scroll_to_top_of_item(ix);
                self.anchor = None;
            }
        }
        let mut column = rows.finish();
        column.push(div().flex_none().h(px(m::SETTINGS_SPACE_L)).into_any_element());
        column
    }

    fn page_rows(&mut self, page: Page, s: &Settings, r: &mut Rows, window: &mut Window, cx: &mut Context<Self>) {
        r.page(page.title());
        match page {
            Page::General => pages::general(r, s, self, cx),
            Page::Appearance => {
                pages::appearance(r, s, cx);
                files::panes(r, s, cx);
            }
            Page::Files => {
                files::files(r, s, cx);
                folder_apps::rows(self, r, s, window, cx);
            }
            Page::View => {
                files::view(r, s, self, cx);
                dates::rows(r, s, self, window, cx);
            }
            Page::SpecialViews => {
                super::fps::view(r, s, cx);
                super::plat::view(r, s, cx);
            }
            Page::Navigation => {
                sections::sections(r, s);
                favorites::favorites(self, r, s, cx);
                if let Some(host) = self.tag_host.clone() {
                    let mut page = std::mem::take(&mut self.tags);
                    page.rows(r, s, host, window, cx);
                    self.tags = page;
                }
                super::saved_searches::rows(self, r, s, cx);
            }
            Page::Shell => {
                files::shell(r, s, cx);
                super::custom_shells::rows(self, r, s, window, cx);
            }
            Page::Cloud => {
                super::cloud::rows(r, s, cx);
                super::cloud_rsync::rows(self, r, s, window, cx);
            }
            Page::Windows => {
                pages::windows(r, s, cx);
                let host = self.group_host.clone();
                self.groups.rows(r, host, window, cx);
                pages::instances(r, s);
            }
            Page::Shortcuts => {
                shortcuts::rows(self, r, s, window, cx);
                super::fps::keys(r, s, cx);
                super::plat::keys(r, s, cx);
            }
            Page::Commands => custom::rows(self, r, s, window, cx),
            Page::Expert => {
                pages::motion(r, s, cx);
                pages::folder_views(r, s, cx);
            }
            Page::Updates => updates::rows(r, s, self, window, cx),
            Page::Settings => {
                let tx = self.tx.clone();
                self.backup.rows(r, s, tx, cx);
                super::backup::folder_rows(r, cx);
            }
            Page::About => {
                about::rows(r, &self.renderer, cx);
            }
        }
    }
}
