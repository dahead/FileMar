//! Typing an address (Ctrl+L, a click on the address bar, a new tab): a text field with the whole path selected,
//! folder name completion below it (read on a thread of its own) under the field's notes (what a paste replaced,
//! why Enter went nowhere), Enter goes (`address_go`), Esc and losing the focus go back to the breadcrumbs. Also the
//! breadcrumbs' subfolder picker, whose folders are read the same way.

use super::Root;
use super::navigator;
use super::navigator::Navigator;
use super::part::{MenuRequest, WinCx, WindowRequest};
use crate::app_state::settings_store::SettingsStore;
use crate::nav::NavAction;
use crate::nav::picker::{self, OpenPicker, Subfolders};
use crate::widgets::InputEvent;
use crate::widgets::menu::{MenuEntry, MenuSize};
use filemar_core::step::Step;
use filemar_fs::listing::Hidden;
use filemar_fs::path::Place;
use filemar_i18n::t;
use filemar_ui_base::notice::Severity;
use filemar_ui_base::place_label::PlaceLabel as _;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, Styled as _,
    deferred, div, prelude::FluentBuilder as _, px,
};
use std::path::MAIN_SEPARATOR;

impl Navigator {
    /// What the address field reports: typing, choosing a suggestion, Tab, a paste, Enter, Esc, losing the keyboard.
    pub(super) fn address_event(&mut self, e: &InputEvent, wcx: &mut WinCx<'_, '_>) {
        let Some(edit) = self.bar.edit_mut() else { return };
        match e {
            InputEvent::Changed => self.update_completion(wcx),
            InputEvent::Key(filemar_core::keys::Key::ArrowDown | filemar_core::keys::Key::ArrowUp) => {
                let down = matches!(e, InputEvent::Key(filemar_core::keys::Key::ArrowDown));
                edit.completion.step(if down { Step::Next } else { Step::Previous })
            }
            InputEvent::Key(filemar_core::keys::Key::Tab) => {
                // Takes the chosen folder and goes on with its subfolders; without a suggestion Tab moves on to
                // the next pane.
                if let Some(chosen) = edit.completion.chosen() {
                    let mut text = chosen.place.typed_text().into_owned();
                    text.push(MAIN_SEPARATOR);
                    edit.input.update(wcx.cx, |input, cx| input.set_text(text, cx));
                    self.update_completion(wcx);
                } else {
                    wcx.request(WindowRequest::CycleFocus(Step::Next));
                }
            }
            InputEvent::BackTab => wcx.request(WindowRequest::CycleFocus(Step::Previous)),
            InputEvent::Paste => self.address_paste(wcx),
            InputEvent::Submit => self.address_submit(wcx),
            InputEvent::Cancel => {
                self.bar.end_edit();
                wcx.request(WindowRequest::FocusList);
            }
            // GPUI may report a blur while the field still has the focus (focus set during a key press).
            InputEvent::Blur if !edit.input.read(wcx.cx).is_focused(wcx.window) => self.bar.end_edit(),
            InputEvent::Blur => {}
            InputEvent::Key(_) => {}
        }
        wcx.request(WindowRequest::Notify);
    }

    /// Recomputes the suggestions; reads the typed folder's subfolders on a thread of their own when needed.
    fn update_completion(&mut self, wcx: &mut WinCx<'_, '_>) {
        let folder = wcx.read.tabs().strip().active_tab().place().clone();
        let Some(edit) = self.bar.edit_mut() else { return };
        let text = edit.input.read(wcx.cx).text().to_owned();
        let Some(dir) = edit.completion.update(&text, Some(&folder)) else { return };
        let settings = SettingsStore::read(wcx.cx);
        let hidden = Hidden::from_show_hidden(settings.list.show_hidden);
        let task = picker::read_in_thread(dir.clone(), hidden, filemar_platform::current().dir_reader());
        wcx.cx
            .spawn_in(wcx.window, async move |root, cx| {
                let result = task.await;
                let _ = root.update_in(cx, |root, window, cx| {
                    root.with_part(navigator::at, window, cx, |n, wcx| {
                        let Some(edit) = n.bar.edit_mut() else { return };
                        let subfolders = match result {
                            Subfolders::Ready(subfolders) => subfolders,
                            Subfolders::Failed(_) => Default::default(),
                        };
                        edit.completion.arrived(dir, subfolders);
                        n.update_completion(wcx);
                        wcx.request(WindowRequest::Notify);
                    });
                });
            })
            .detach();
    }

    /// The text field and its suggestions.
    pub(super) fn address_edit(&self, p: &'static Palette, cx: &mut Context<Root>) -> AnyElement {
        let Some(edit) = self.bar.edit() else { return div().into_any_element() };
        let completion = &edit.completion;
        let mut field = div().relative().flex_1().min_w_0().px(px(8.0)).child(edit.input.clone());
        let note = edit.note_for(edit.input.read(cx).text());
        if !completion.items().is_empty() || note.is_some() || !edit.more.is_empty() {
            let mut list = div()
                .id("completion")
                .occlude()
                .absolute()
                .top(px(m::CONTROL_HEIGHT))
                .left_0()
                .right_0()
                .flex()
                .flex_col()
                .p(px(4.0))
                .rounded(px(m::RADIUS_OVERLAY as f32))
                .bg(p.popup)
                .border_1()
                .border_color(mix(p.divider, p.text, 0.2))
                .shadow_lg();
            let line = |text: String, color| {
                div().flex().items_center().min_h(px(m::MENU_ITEM_HEIGHT)).px(px(8.0)).text_color(color).child(text)
            };
            if let Some(note) = note {
                let color = match note.severity {
                    Severity::Error => crate::list::ERROR,
                    Severity::Info => p.text_secondary,
                };
                list = list.children(note.lines.iter().map(|l| line(l.clone(), color)));
            }
            if !edit.more.is_empty() {
                list =
                    list.child(line(filemar_i18n::tn!("nav.more_paths_new_tabs", edit.more.len()), p.text_secondary));
                list = list.children(edit.more.iter().take(5).map(|m| line(m.clone(), p.text_tertiary)));
            }
            for (i, item) in completion.items().iter().enumerate() {
                let target = item.place.clone();
                let selected = completion.selected() == Some(i);
                list = list.child(
                    div()
                        .id(("suggestion", i))
                        .flex()
                        .items_center()
                        .h(px(m::MENU_ITEM_HEIGHT))
                        .px(px(8.0))
                        .rounded(px(m::RADIUS_CONTROL as f32))
                        .when(selected, |d| d.bg(mix(p.popup, p.text, 0.08)))
                        .hover(|s| s.bg(mix(p.popup, p.text, 0.08)))
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |root, _, window, cx| {
                                cx.stop_propagation();
                                let target = target.clone();
                                root.with_part(navigator::at, window, cx, |n, wcx| {
                                    n.bar.end_edit();
                                    Self::nav_action(NavAction::Go(target), wcx);
                                });
                            }),
                        )
                        .child(item.place.typed_text().into_owned()),
                );
            }
            field = field.child(deferred(list).with_priority(1));
        }
        field.into_any_element()
    }

    /// Opens the subfolder picker of crumb `index` (place `folder`) at `at`.
    pub(super) fn open_picker(&mut self, index: usize, folder: Place, at: Point<Pixels>, wcx: &mut WinCx<'_, '_>) {
        let hidden = Hidden::from_show_hidden(SettingsStore::read(wcx.cx).list.show_hidden);
        let open = OpenPicker { crumb: index, folder: folder.clone() };
        self.bar.picker_mut().set_open(Some(open.clone()));
        // What was read last shows at once; the folder is read again all the same, and the menu follows when
        // its subfolders are others by now.
        let cached = self.bar.picker().cached(&folder, hidden);
        match &cached {
            Some(result) => self.show_picker(index, &folder, result.clone(), at, wcx),
            None => {
                let loading = MenuEntry::note(t("nav.reading_subfolders"));
                wcx.request(WindowRequest::Menu(MenuRequest::Entries(vec![loading], at, None)));
            }
        }
        let task = picker::read_in_thread(folder.clone(), hidden, filemar_platform::current().dir_reader());
        wcx.cx
            .spawn_in(wcx.window, async move |root, cx| {
                let result = task.await;
                let _ = root.update_in(cx, |root, window, cx| {
                    root.with_part(navigator::at, window, cx, |n, wcx| {
                        n.bar.picker_mut().store(folder.clone(), hidden, result.clone());
                        // Only while the menu of this chevron is still open.
                        let still_open = n.bar.picker().open() == Some(&open);
                        if still_open && wcx.read.popup_open() && cached.as_ref() != Some(&result) {
                            n.show_picker(index, &folder, result, at, wcx);
                        }
                    });
                });
            })
            .detach();
    }

    fn show_picker(
        &mut self,
        index: usize,
        folder: &Place,
        result: Subfolders,
        at: Point<Pixels>,
        wcx: &mut WinCx<'_, '_>,
    ) {
        // The folder the path goes on to below this crumb is highlighted.
        let next = self.bar.crumbs().list().get(index + 1).map(|c| &c.place);
        let mut selected = None;
        let entries: Vec<MenuEntry> = match result {
            Subfolders::Failed(e) => vec![MenuEntry::note(Subfolders::failure_text(&e))],
            Subfolders::Ready(subfolders) if subfolders.is_empty() => {
                vec![MenuEntry::note(t("nav.no_subfolders"))]
            }
            Subfolders::Ready(subfolders) => {
                let weak = wcx.cx.weak_entity();
                selected = next.and_then(|next| subfolders.iter().position(|s| s.place == *next));
                subfolders
                    .iter()
                    .map(|sub| {
                        let (go, tab) = (weak.clone(), weak.clone());
                        let (a, b) = (sub.place.clone(), sub.place.clone());
                        MenuEntry::item(sub.name.clone(), move |window, cx| {
                            let _ =
                                go.update(cx, |root, cx| Navigator::act(root, NavAction::Go(a.clone()), window, cx));
                        })
                        .on_middle(move |window, cx| {
                            let _ = tab.update(cx, |root, cx| {
                                Navigator::act(root, NavAction::GoNewTab(b.clone()), window, cx)
                            });
                        })
                    })
                    .collect()
            }
        };
        self.bar.picker_mut().set_open(Some(OpenPicker { crumb: index, folder: folder.clone() }));
        wcx.request(WindowRequest::Menu(MenuRequest::Entries(
            entries,
            at,
            Some(MenuSize { width: px(240.0), max_height: Some(px(m::PICKER_MAX_HEIGHT)) }),
        )));
        if let Some(i) = selected {
            wcx.request(WindowRequest::Menu(MenuRequest::Highlight(i)));
        }
    }
}
