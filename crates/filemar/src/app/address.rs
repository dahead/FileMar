//! Typing an address (Ctrl+L, a click on the address bar, a new tab): a text field with the whole path selected,
//! folder name completion below it (read on a thread of its own), Enter goes, Esc and losing the focus go back to the
//! breadcrumbs. Also the breadcrumbs' subfolder picker, whose folders are read the same way.

use super::Root;
use crate::nav::complete::Completion;
use crate::nav::picker::{self, Subfolders};
use crate::nav::{Edit, NavAction, expand};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::menu::MenuEntry;
use crate::widgets::{InputEvent, TextInput};
use filemar_core::i18n::t;
use gpui::{
    AnyElement, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point,
    Styled as _, Window, deferred, div, prelude::FluentBuilder as _, px,
};
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

impl Root {
    /// Turns the address bar into a text field with the whole path selected.
    pub fn begin_address_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_address_edit_on(self.second_has_focus(), window, cx);
    }

    /// The address bar of the tab's list or (`second`) of the second list turns into a text field.
    pub(super) fn begin_address_edit_on(&mut self, second: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.chrome.tab_only {
            return;
        }
        let folder = self.side_folder(second, cx);
        // "This PC" as its name (typed back, it is the virtual folder again), other paths as they are.
        let path = if filemar_core::virtual_folder::is_this_pc(&folder) {
            t("This PC").to_owned()
        } else if let Some(address) = crate::plugins::vfs::address::display(&folder) {
            address
        } else {
            folder.to_string_lossy().into_owned()
        };
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(t("Type a path, e.g. ~/Documents"));
            input.forward_keys = true;
            input.set_text(path, cx);
            input.select_all(cx);
            input
        });
        let subscription = cx.subscribe_in(&input, window, move |root, _, e: &InputEvent, window, cx| {
            root.address_event(second, e, window, cx)
        });
        let focus = gpui::Focusable::focus_handle(input.read(cx), cx);
        window.focus(&focus, cx);
        self.nav_of(second).edit = Some(Edit { input, subscription, completion: Completion::default() });
        cx.notify();
    }

    fn address_event(&mut self, second: bool, e: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.nav_of(second).edit.as_mut() else { return };
        match e {
            InputEvent::Changed => self.update_completion(second, cx),
            InputEvent::Key("down") | InputEvent::Key("up") => {
                edit.completion.step(matches!(e, InputEvent::Key("down")))
            }
            InputEvent::Key("tab") => {
                // Takes the chosen folder and goes on with its subfolders; without a suggestion Tab moves on to
                // the next pane.
                if let Some(chosen) = edit.completion.chosen().cloned() {
                    let mut text = chosen.to_string_lossy().into_owned();
                    text.push(MAIN_SEPARATOR);
                    edit.input.update(cx, |input, cx| input.set_text(text, cx));
                    self.update_completion(second, cx);
                } else {
                    self.cycle_focus(true, window, cx);
                }
            }
            InputEvent::Submit => {
                let text = edit.input.read(cx).text().to_owned();
                let target = edit.completion.chosen().cloned();
                self.nav_of(second).edit = None;
                let folder = self.side_folder(second, cx);
                match target {
                    Some(path) => self.side_nav(second, NavAction::Go(path), window, cx),
                    None if !text.trim().is_empty() => match crate::plugins::vfs::address::route(&text, &folder) {
                        Some(typed) => self.go_resolved(second, typed, window, cx),
                        None => self.go_typed(second, expand(&text, &folder), window, cx),
                    },
                    None => self.focus_list(window, cx),
                }
            }
            InputEvent::Cancel => {
                self.nav_of(second).edit = None;
                self.focus_list(window, cx);
            }
            // GPUI may report a blur while the field still has the focus (focus set during a key press).
            InputEvent::Blur if !edit.input.read(cx).is_focused(window) => self.nav_of(second).edit = None,
            InputEvent::Blur => {}
            InputEvent::Key(_) => {}
        }
        cx.notify();
    }

    /// Goes to a typed path; a file opens in a tab of its own when a plugin shows its type, otherwise with its
    /// default application (like Explorer). Whether it is a file is found out on a worker (the path may be on a slow
    /// drive).
    fn go_typed(&mut self, second: bool, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let (tx, rx) = futures::channel::oneshot::channel();
        let (probe, platform) = (path.clone(), Shared::get(cx).platform);
        let _ = std::thread::Builder::new().name("address".into()).spawn(move || {
            let _ = tx.send(typed_target(&probe, second, platform));
        });
        cx.spawn_in(window, async move |root, cx| {
            let Ok(target) = rx.await else { return };
            let _ = root.update_in(cx, |root, window, cx| match target {
                Typed::FileTab => root.open_file_tab(path, window, cx),
                Typed::Folder(folder) => root.side_nav(second, NavAction::Go(folder), window, cx),
                Typed::Opened(error) => {
                    if let Some(error) = error {
                        root.show_message(error, true, cx);
                    }
                    root.focus_list(window, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Goes to an address a plugin resolves (on a worker: the plugin may take its time); its error shows in the
    /// status bar.
    fn go_resolved(
        &mut self,
        second: bool,
        typed: crate::plugins::vfs::address::ToPlugin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new().name("address".into()).spawn(move || {
            // What the address names: a container is shown in the list, any other node is activated – a file to
            // filemar that a plugin shows in a tab goes there, as a typed real file does.
            let resolved = crate::plugins::vfs::address::resolve(&typed).map(|path| {
                let leaf = crate::plugins::vfs::stream::node(&path, &|| false).ok();
                let leaf = leaf
                    .filter(|(stat, _)| !stat.is_container())
                    .map(|(stat, caps)| (caps, in_tab(&path, &stat, caps)));
                (path, leaf)
            });
            let _ = tx.send(resolved);
        });
        // A plugin may take its time (a password form): the user may have gone elsewhere meanwhile.
        let from = self.side_folder(second, cx);
        cx.spawn_in(window, async move |root, cx| {
            let Ok(result) = rx.await else { return };
            let _ = root.update_in(cx, |root, window, cx| match result {
                Ok((path, leaf)) if root.side_folder(second, cx) == from => match leaf {
                    Some((_, true)) => root.open_file_tab(path, window, cx),
                    Some((caps, false)) => {
                        root.activate_node(path, caps, filemar_plugin_api::abi::ACTIVATE_DEFAULT, cx);
                        root.focus_list(window, cx);
                    }
                    None => root.side_nav(second, NavAction::Go(path), window, cx),
                },
                Ok(_) => {}
                Err(error) => {
                    root.show_message(error, true, cx);
                    root.focus_list(window, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Recomputes the suggestions; reads the typed folder's subfolders on a thread of their own when needed. Off in
    /// virtual folders (their names are not on the disk).
    fn update_completion(&mut self, second: bool, cx: &mut Context<Self>) {
        let folder = self.side_folder(second, cx);
        if filemar_core::virtual_folder::plugin_folder(&folder).is_some() {
            return;
        }
        let Some(edit) = self.nav_of(second).edit.as_mut() else { return };
        let text = edit.input.read(cx).text().to_owned();
        let Some(dir) = edit.completion.update(&text, &folder) else { return };
        let shared = Shared::get(cx);
        let task = picker::read_in_thread(dir.clone(), shared.settings.show_hidden, shared.platform.dir_reader());
        cx.spawn(async move |root, cx| {
            let result = task.await;
            let _ = root.update(cx, |root, cx| {
                let Some(edit) = root.nav_of(second).edit.as_mut() else { return };
                let names = match result {
                    Subfolders::Ready(names) => names,
                    Subfolders::Failed(_) => Default::default(),
                };
                edit.completion.arrived(dir, names);
                root.update_completion(second, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The text field and its suggestions.
    pub(super) fn address_edit(
        &self,
        second: bool,
        p: &'static Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(edit) = self.nav_ref(second).edit.as_ref() else { return div().into_any_element() };
        let completion = &edit.completion;
        let mut field = div().relative().flex_1().min_w_0().px(px(8.0)).child(edit.input.clone());
        if !completion.items.is_empty() {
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
            for (i, path) in completion.items.iter().enumerate() {
                let target = path.clone();
                let selected = completion.selected == Some(i);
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
                                root.nav_of(second).edit = None;
                                root.side_nav(second, NavAction::Go(target.clone()), window, cx);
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
        let hidden = Shared::get(cx).settings.show_hidden;
        let second = self.second_has_focus();
        self.nav_of(second).picker.open = Some((index, folder.clone()));
        // What was read last shows at once; the folder is read again all the same, and the menu follows when
        // its subfolders are others by now.
        let cached = self.nav_of(second).picker.cached(&folder, hidden);
        match &cached {
            Some(result) => self.show_picker(index, &folder, result.clone(), at, window, cx),
            None => {
                let loading = MenuEntry::item(t("Reading subfolders …"), |_, _| {}).enabled(false);
                self.open_menu(vec![loading], at, window, cx);
            }
        }
        let task = picker::read_in_thread(folder.clone(), hidden, Shared::get(cx).platform.dir_reader());
        cx.spawn_in(window, async move |root, cx| {
            let result = task.await;
            let _ = root.update_in(cx, |root, window, cx| {
                root.nav_of(second).picker.store(folder.clone(), hidden, result.clone());
                // Only while the menu of this chevron is still open.
                let open = root.nav_of(second).picker.open.as_ref().is_some_and(|(i, f)| *i == index && *f == folder);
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
        let second = self.second_has_focus();
        let next = self.nav_ref(second).crumbs.list.get(index + 1).map(|c| c.label.clone());
        let entries: Vec<MenuEntry> = match result {
            Subfolders::Failed(e) => vec![MenuEntry::item(e, |_, _| {}).enabled(false)],
            Subfolders::Ready(names) if names.is_empty() => {
                vec![MenuEntry::item(t("No subfolders"), |_, _| {}).enabled(false)]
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
        self.nav_of(second).picker.open = Some((index, folder.to_path_buf()));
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

/// Whether the node `path` (stated `stat`, its type allowing `caps`) is shown in a tab of its own when its address
/// is typed: a file to filemar that its plugin does not activate, of a kind a plugin's viewer shows.
fn in_tab(path: &Path, stat: &crate::plugins::vfs::stream::Stat, caps: u32) -> bool {
    use filemar_plugin_api::abi::{CAN_ACTIVATE, ROLE_FILE};
    let Some(level) = filemar_core::virtual_folder::vfs_level(path) else { return false };
    let file = crate::plugins::vfs::types::get(level.plugin, stat.node_type()).is_some_and(|t| t.role == ROLE_FILE);
    let ext = crate::plugins::vfs::contents::ext_of_label(stat.label());
    file && caps & CAN_ACTIVATE == 0 && crate::plugins::providers::has_viewer(&ext)
}

/// What a typed path turned out to be ([`typed_target`]).
enum Typed {
    /// A file a plugin shows in a tab of its own.
    FileTab,
    /// A folder (or a shortcut to one, or a path that does not exist: the list says so).
    Folder(PathBuf),
    /// Another file, opened with its default application; the error message if that failed.
    Opened(Option<String>),
}

/// Finds out what the typed `path` is and opens a file without a plugin's tab right here. Blocking (the path may be on
/// a slow drive): runs on a worker. `second`: typed into the second list, which has no tabs.
fn typed_target(path: &std::path::Path, second: bool, platform: &dyn filemar_platform::Platform) -> Typed {
    if crate::nav::file_target(path).is_none() {
        return Typed::Folder(path.to_path_buf());
    }
    if !second && crate::plugins::providers::has_viewer(&crate::plugins::providers::ext_of(path)) {
        return Typed::FileTab;
    }
    // A shortcut to a folder opens the folder here, as from the list.
    if let Some(target) = platform.shortcut_target(path).filter(|t| t.is_dir()) {
        return Typed::Folder(target);
    }
    Typed::Opened(platform.open(path, filemar_platform::ParentWindow::default()).err().map(|e| {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        filemar_core::tf!("Cannot open “{}”: {}", name, e)
    }))
}
