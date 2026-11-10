//! What plugins put into a window besides menus and lists (API 0.3): their buttons in the command bar, their own
//! toolbars below it, their status bar items, and – in the window the user works in – their notifications and
//! progress cards. Also where a window notices what plugins hear about: its theme, its tab and selection changes.

use super::Root;
use crate::ops::progress;
use crate::plugins::notes::NoteLevel;
use crate::plugins::ui::PluginButton;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::toolbar::{self, Glyph, Item};
use crate::widgets::{Tooltip, controls};
use filemar_core::i18n::t;
use filemar_core::settings::ReduceMotion;
use filemar_plugin_api::abi::{PANE_SECOND, PANE_TAB};
use filemar_plugin_host::client::Event;
use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, img, prelude::FluentBuilder as _, px,
};
use std::time::Duration;

/// A changed selection is told to the plugins once it rests this long.
const SELECTION_REST: Duration = Duration::from_millis(250);

/// What the plugins last heard about this window.
#[derive(Default)]
pub(super) struct PluginSeen {
    tab: u64,
    /// The list commands act on, its selection version and folder.
    selection: Option<(gpui::EntityId, u64, std::path::PathBuf)>,
    /// A selection change waits to be told.
    pending: bool,
}

impl Root {
    /// The plugins' command bar buttons (after filemar's own).
    pub(super) fn plugin_command_buttons(
        &self,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let buttons: Vec<PluginButton> = Shared::get(cx).plugins.ui.command_bar().cloned().collect();
        buttons.iter().map(|b| self.plugin_button(b, p, window, cx)).collect()
    }

    fn plugin_button(&self, b: &PluginButton, p: &Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let shared = Shared::get(cx);
        let plugins = &shared.plugins;
        let command = plugins.contributions.command(&b.command);
        let title = command.map_or_else(|| b.command.clone(), |c| c.title.clone());
        let mut tip = match command.and_then(|c| plugins.contributions.shortcut(c, &shared.settings.shortcuts)) {
            Some(keys) => format!("{title}  {}", crate::commands::keymap::label(keys)),
            None => title.clone(),
        };
        if let Some(description) = command.map(|c| &c.description).filter(|d| !d.is_empty()) {
            tip = format!("{tip}\n{description}");
        }
        let icon = (!b.icon.is_empty()).then(|| plugins.view.icon(&b.plugin, &b.icon).cloned()).flatten();
        let mut item = Item::icon(SharedString::from(format!("plugin-{}-{}", b.plugin, b.id)), Glyph::New)
            .enabled(command.is_some())
            .tooltip(tip);
        item.glyph = None;
        let size = (m::ICON_SMALL * window.scale_factor()).round();
        item.image = icon.map(|icon| img(icon.image).size(px(size / window.scale_factor())).into_any_element());
        let label = if b.label.is_empty() && item.image.is_none() { title } else { b.label.clone() };
        if !label.is_empty() {
            item.label = Some(label.into());
        }
        let (key, enabled) = (b.command.clone(), item.enabled);
        toolbar::button(item, p)
            .on_click(cx.listener(move |root, _, _, cx| {
                if enabled {
                    root.run_plugin_command(&key, None, cx);
                }
            }))
            .into_any_element()
    }

    /// The row of the plugins' own toolbars below the command bar; `None` when none is shown.
    pub(super) fn plugin_toolbars(&self, p: &Palette, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shared = Shared::get(cx);
        let ui = &shared.plugins.ui;
        let hidden = &shared.settings.hidden_plugin_toolbars;
        let bars: Vec<(String, Vec<PluginButton>)> = ui
            .toolbars()
            .iter()
            .filter(|t| !hidden.contains(&t.key))
            .map(|t| (t.title.clone(), ui.toolbar_buttons(t).cloned().collect::<Vec<_>>()))
            .filter(|(_, buttons)| !buttons.is_empty())
            .collect();
        if bars.is_empty() {
            return None;
        }
        let mut row = div().flex().flex_none().items_center().h(px(m::COMMAND_BAR_HEIGHT)).px(px(6.0)).bg(p.layer);
        for (i, (title, buttons)) in bars.iter().enumerate() {
            if i > 0 {
                row = row.child(toolbar::divider(p));
            }
            let mut bar = div()
                .id(("plugin-toolbar", i))
                .flex()
                .items_center()
                .gap(px(2.0))
                .tooltip(Tooltip::text(title.clone()));
            for b in buttons {
                bar = bar.child(self.plugin_button(b, p, window, cx));
            }
            row = row.child(bar);
        }
        Some(row.border_t_1().border_color(p.divider).into_any_element())
    }

    /// The plugins' status bar items (right end of the status bar).
    pub(super) fn plugin_status_items(&self, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let plugins = &Shared::get(cx).plugins;
        let items = plugins.ui.status_items().to_vec();
        items
            .into_iter()
            .map(|s| {
                let icon = (!s.icon.is_empty()).then(|| plugins.view.icon(&s.plugin, &s.icon).cloned()).flatten();
                let clickable = !s.command.is_empty();
                let command = s.command.clone();
                div()
                    .id(SharedString::from(format!("plugin-status-{}-{}", s.plugin, s.id)))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(4.0))
                    .rounded(px(m::RADIUS_CONTROL as f32))
                    .when(clickable, |d| {
                        d.cursor_pointer()
                            .hover(|st| st.bg(mix(p.layer, p.text, 0.08)))
                            .on_click(cx.listener(move |root, _, _, cx| root.run_plugin_command(&command, None, cx)))
                    })
                    .when(!s.tooltip.is_empty(), |d| d.tooltip(Tooltip::text(s.tooltip.clone())))
                    .children(icon.map(|i| img(i.image).size(px(12.0))))
                    .child(s.text.clone())
                    .into_any_element()
            })
            .collect()
    }

    /// The plugins' notifications and progress cards at the lower right, in the window the user works in.
    pub(super) fn plugin_notes(&self, p: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let windows = crate::windows::Windows::get(cx);
        if windows.focus_order.last().is_some_and(|id| *id != self.id) {
            return None;
        }
        let shared = Shared::get(cx);
        let notes = &shared.plugins.notes;
        if notes.notes.is_empty() && notes.progress.is_empty() {
            return None;
        }
        let reduced = shared.settings.reduce_motion == ReduceMotion::On;
        let mut stack = div().flex().flex_col().gap(px(8.0)).w(px(m::CONFIRM_WIDTH * 0.8));
        for card in &notes.progress {
            let (plugin, id) = (card.plugin.clone(), card.id);
            let bar = progress::bar(&card.glide, card.fraction.is_none(), 4.0, p, reduced);
            let cancel = (card.cancellable && !card.cancelled).then(|| {
                controls::small_button(("plugin-progress-cancel", id), t("Cancel"), true, p).on_click(cx.listener(
                    move |_, _, _, cx| {
                        gpui::BorrowAppContext::update_global::<Shared, _>(cx, |s, _| {
                            s.plugins.cancel_progress(&plugin, id)
                        });
                        cx.notify();
                    },
                ))
            });
            let text = if card.cancelled { t("Cancelling …").to_owned() } else { card.text.clone() };
            stack = stack.child(
                note_frame(p)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(div().flex_1().truncate().child(card.title.clone()))
                            .children(cancel),
                    )
                    .child(div().text_size(px(m::FONT_SMALL)).text_color(p.text_secondary).truncate().child(text))
                    .child(div().mt(px(4.0)).child(bar)),
            );
        }
        for note in &notes.notes {
            let id = note.id;
            let color = match note.level {
                NoteLevel::Info => p.accent,
                NoteLevel::Warning => controls::warn_color(p),
                NoteLevel::Error => controls::error_color(p),
            };
            let close = div()
                .id(("plugin-note-close", id))
                .cursor_pointer()
                .child(crate::glyphs::glyph(crate::glyphs::Glyph::Close, 16.0, p.text_secondary))
                .on_click(cx.listener(move |_, _, _, cx| {
                    gpui::BorrowAppContext::update_global::<Shared, _>(cx, |s, _| s.plugins.notes.dismiss(id));
                    cx.notify();
                }));
            stack = stack.child(
                note_frame(p)
                    .child(div().absolute().left_0().top_0().bottom_0().w(px(3.0)).bg(color))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(note.title.clone()),
                            )
                            .child(close),
                    )
                    .when(!note.text.is_empty(), |d| d.child(div().child(note.text.clone())))
                    .child(div().text_size(px(m::FONT_SMALL)).text_color(p.text_tertiary).child(note.source.clone())),
            );
        }
        let bottom = m::STATUS_BAR_HEIGHT + 12.0;
        // Clicks on the cards stay there (nothing behind them reacts).
        let stack = stack.id("plugin-notes").occlude();
        Some(div().absolute().right(px(16.0)).bottom(px(bottom)).child(stack).into_any_element())
    }

    /// Tells the plugins what changed in this window since the last frame: the theme, the active tab, the
    /// selection (once it rests).
    pub(super) fn sync_plugin_events(&mut self, p: &Palette, cx: &mut Context<Self>) {
        crate::plugins::events::check_theme(p, cx);
        if !Shared::get(cx).plugins.wants_view_events() {
            return;
        }
        let tab = self.tabs.active_tab();
        if self.plugin_seen.tab != tab.id {
            let first = self.plugin_seen.tab == 0;
            self.plugin_seen.tab = tab.id;
            if !first {
                let folder = tab.path.to_string_lossy().into_owned();
                Shared::get(cx).plugins.tab_changed(&self.id, tab.id, &folder);
            }
        }
        let Some(list) = self.active_list() else { return };
        let key = {
            let (version, folder) = list.read(cx).selection_key();
            (list.entity_id(), version, folder.to_path_buf())
        };
        if self.plugin_seen.selection.as_ref() == Some(&key) {
            return;
        }
        let first = self.plugin_seen.selection.is_none();
        self.plugin_seen.selection = Some(key);
        if first || self.plugin_seen.pending {
            return;
        }
        self.plugin_seen.pending = true;
        cx.spawn(async move |root, cx| {
            cx.background_executor().timer(SELECTION_REST).await;
            let _ = root.update(cx, |root, cx| root.tell_selection(cx));
        })
        .detach();
    }

    /// The selection rested: the plugins hear it (again later if it changed meanwhile).
    fn tell_selection(&mut self, cx: &mut Context<Self>) {
        self.plugin_seen.pending = false;
        let Some(list) = self.active_list() else { return };
        let list = list.read(cx);
        let folder = list.folder().to_string_lossy().into_owned();
        let paths = list.selected_paths().iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let pane = if self.second_has_focus() { PANE_SECOND } else { PANE_TAB };
        // Every list and the focused item: work package 6 (`docs/plugin-api-0.5-plan.md`).
        let event = Event::Selection {
            window: self.id.clone(),
            tab: self.tabs.active_tab().id,
            pane,
            folder,
            paths,
            focused: String::new(),
        };
        Shared::get(cx).plugins.selection_changed(&event);
    }
}

fn note_frame(p: &Palette) -> gpui::Div {
    div()
        .relative()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .p(px(10.0))
        .bg(p.popup)
        .rounded(px(m::RADIUS_CONTROL as f32 * 2.0))
        .border_1()
        .border_color(p.divider)
        .shadow_md()
        .text_size(px(m::FONT_BODY))
}

/// View → Toolbars: the plugins' toolbars with a check mark while shown.
pub(super) fn toolbars_menu(cx: &App) -> Option<crate::widgets::menu::MenuEntry> {
    use crate::widgets::menu::MenuEntry;
    let shared = Shared::get(cx);
    let toolbars = shared.plugins.ui.toolbars();
    if toolbars.is_empty() {
        return None;
    }
    let entries = toolbars
        .iter()
        .map(|t| {
            let key = t.key.clone();
            let shown = !shared.settings.hidden_plugin_toolbars.contains(&key);
            MenuEntry::item(t.title.clone(), move |_, cx| {
                crate::prefs::rows::update_settings(cx, |s| {
                    if !s.hidden_plugin_toolbars.remove(&key) {
                        s.hidden_plugin_toolbars.insert(key.clone());
                    }
                });
            })
            .checked(shown)
        })
        .collect();
    Some(MenuEntry::Submenu { label: t("Toolbars").into(), entries })
}
