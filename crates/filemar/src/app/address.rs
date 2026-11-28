//! Typing an address (Ctrl+L, a click on the address bar, a new tab): a text field with the whole path selected,
//! folder name completion below it (read on a thread of its own) under the field's notes (what a paste replaced,
//! why Enter went nowhere), Enter goes (`address_go`), Esc and losing the focus go back to the breadcrumbs. Also the
//! breadcrumbs' subfolder picker, whose folders are read the same way.

use super::Root;
use crate::nav::picker::{self, Subfolders};
use crate::nav::{Edit, NavAction};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::menu::MenuEntry;
use crate::widgets::{InputEvent, TextInput};
use filemar_i18n::t;
use gpui::{
    AnyElement, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point,
    Styled as _, Window, deferred, div, prelude::FluentBuilder as _, px,
};
use std::path::{MAIN_SEPARATOR, PathBuf};

impl Root {
    /// Turns the address bar into a text field with the whole path selected.
    pub(crate) fn begin_address_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chrome.tab_only() {
            return;
        }
        let path = crate::nav::address_text(self.tabs.strip().active_tab().place(), true).into_owned();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(t("nav.type_path_e_g"));
            input.options_mut().forward_keys = true;
            input.options_mut().owner_pastes = true;
            input.set_text(path, cx);
            input.select_all(cx);
            input
        });
        let subscription = cx
            .subscribe_in(&input, window, move |root, _, e: &InputEvent, window, cx| root.address_event(e, window, cx));
        let focus = gpui::Focusable::focus_handle(input.read(cx), cx);
        window.focus(&focus, cx);
        self.chrome.nav.start_edit(Edit::new(input, subscription));
        cx.notify();
    }

    fn address_event(&mut self, e: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.chrome.nav.edit_mut() else { return };
        match e {
            InputEvent::Changed => self.update_completion(cx),
            InputEvent::Key(crate::keys::Key::ArrowDown | crate::keys::Key::ArrowUp) => {
                edit.completion.step(matches!(e, InputEvent::Key(crate::keys::Key::ArrowDown)))
            }
            InputEvent::Key(crate::keys::Key::Tab) => {
                // Takes the chosen folder and goes on with its subfolders; without a suggestion Tab moves on to
                // the next pane.
                if let Some(chosen) = edit.completion.chosen().cloned() {
                    let mut text = chosen.to_string_lossy().into_owned();
                    text.push(MAIN_SEPARATOR);
                    edit.input.update(cx, |input, cx| input.set_text(text, cx));
                    self.update_completion(cx);
                } else {
                    self.cycle_focus(true, window, cx);
                }
            }
            InputEvent::BackTab => self.cycle_focus(false, window, cx),
            InputEvent::Paste => self.address_paste(cx),
            InputEvent::Submit => self.address_submit(window, cx),
            InputEvent::Cancel => {
                self.chrome.nav.end_edit();
                self.focus_list(window, cx);
            }
            // GPUI may report a blur while the field still has the focus (focus set during a key press).
            InputEvent::Blur if !edit.input.read(cx).is_focused(window) => self.chrome.nav.end_edit(),
            InputEvent::Blur => {}
            InputEvent::Key(_) => {}
        }
        cx.notify();
    }

    /// Recomputes the suggestions; reads the typed folder's subfolders on a thread of their own when needed.
    fn update_completion(&mut self, cx: &mut Context<Self>) {
        let folder = self.tabs.strip().active_tab().path().to_path_buf();
        let Some(edit) = self.chrome.nav.edit_mut() else { return };
        let text = edit.input.read(cx).text().to_owned();
        let Some(dir) = edit.completion.update(&text, &folder) else { return };
        let shared = Shared::get(cx);
        let task = picker::read_in_thread(
            dir.clone(),
            shared.settings().show_hidden,
            filemar_platform::current().dir_reader(),
        );
        cx.spawn(async move |root, cx| {
            let result = task.await;
            let _ = root.update(cx, |root, cx| {
                let Some(edit) = root.chrome.nav.edit_mut() else { return };
                let names = match result {
                    Subfolders::Ready(names) => names,
                    Subfolders::Failed(_) => Default::default(),
                };
                edit.completion.arrived(dir, names);
                root.update_completion(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The text field and its suggestions.
    pub(super) fn address_edit(&self, p: &'static Palette, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(edit) = self.chrome.nav.edit() else { return div().into_any_element() };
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
                let color = if note.error { crate::list::ERROR } else { p.text_secondary };
                list = list.children(note.lines.iter().map(|l| line(l.clone(), color)));
            }
            if !edit.more.is_empty() {
                list =
                    list.child(line(filemar_i18n::tn!("nav.more_paths_new_tabs", edit.more.len()), p.text_secondary));
                list = list.children(edit.more.iter().take(5).map(|m| line(m.clone(), p.text_tertiary)));
            }
            for (i, path) in completion.items().iter().enumerate() {
                let target = path.clone();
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
                                root.chrome.nav.end_edit();
                                root.nav_action(NavAction::Go(target.clone()), window, cx);
                            }),
                        )
                        .child(path.to_string_lossy().into_owned()),
                );
            }
            field = field.child(deferred(list).with_priority(1));
        }
        field.into_any_element()
    }

    /// Opens the subfolder picker of crumb `index` (folder `folder`) at `at`.
    pub(super) fn open_picker(
        &mut self,
        index: usize,
        folder: PathBuf,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hidden = Shared::get(cx).settings().show_hidden;
        self.chrome.nav.picker_mut().set_open(Some((index, folder.clone())));
        // What was read last shows at once; the folder is read again all the same, and the menu follows when
        // its subfolders are others by now.
        let cached = self.chrome.nav.picker().cached(&folder, hidden);
        match &cached {
            Some(result) => self.show_picker(index, &folder, result.clone(), at, window, cx),
            None => {
                let loading = MenuEntry::note(t("nav.reading_subfolders"));
                self.open_menu(vec![loading], at, window, cx);
            }
        }
        let task = picker::read_in_thread(folder.clone(), hidden, filemar_platform::current().dir_reader());
        cx.spawn_in(window, async move |root, cx| {
            let result = task.await;
            let _ = root.update_in(cx, |root, window, cx| {
                root.chrome.nav.picker_mut().store(folder.clone(), hidden, result.clone());
                // Only while the menu of this chevron is still open.
                let open = root.chrome.nav.picker().open().is_some_and(|(i, f)| *i == index && *f == folder);
                if open && root.menu.is_some() && cached.as_ref() != Some(&result) {
                    root.show_picker(index, &folder, result, at, window, cx);
                }
            });
        })
        .detach();
    }

    fn show_picker(
        &mut self,
        index: usize,
        folder: &std::path::Path,
        result: Subfolders,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = self.chrome.nav.crumbs().list().get(index + 1).map(|c| c.label.clone());
        let entries: Vec<MenuEntry> = match result {
            Subfolders::Failed(e) => vec![MenuEntry::note(e)],
            Subfolders::Ready(names) if names.is_empty() => {
                vec![MenuEntry::note(t("nav.no_subfolders"))]
            }
            Subfolders::Ready(names) => {
                let weak = cx.weak_entity();
                names
                    .iter()
                    .map(|name| {
                        let (go, tab) = (weak.clone(), weak.clone());
                        let (a, b) = (folder.join(name), folder.join(name));
                        MenuEntry::item(name.clone(), move |window, cx| {
                            let _ = go.update(cx, |root, cx| root.nav_action(NavAction::Go(a.clone()), window, cx));
                        })
                        .on_middle(move |window, cx| {
                            let _ =
                                tab.update(cx, |root, cx| root.nav_action(NavAction::GoNewTab(b.clone()), window, cx));
                        })
                    })
                    .collect()
            }
        };
        let selected = next.and_then(|n| {
            entries.iter().position(|e| matches!(e, MenuEntry::Item { label, .. } if label.as_ref() == n))
        });
        self.open_menu(entries, at, window, cx);
        self.chrome.nav.picker_mut().set_open(Some((index, folder.to_path_buf())));
        if let Some((menu, _, _)) = &self.menu {
            menu.update(cx, |menu, _| {
                menu.set_size(px(240.0), Some(px(m::PICKER_MAX_HEIGHT)));
                if let Some(i) = selected {
                    menu.highlight(i);
                }
            });
        }
    }
}
