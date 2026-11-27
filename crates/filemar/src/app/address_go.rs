//! The typed address taking effect, and pasting into it. Enter checks on a worker where each address leads before
//! the tab goes anywhere: a folder is shown, a file's folder with the file selected (the file opens, like in
//! Explorer), and an address that leads nowhere keeps the field open with the reason under it, the tab untouched.
//! A paste is cleaned up into paths (core `address`): a path of its own replaces the field's text instead of being
//! put into it, the further lines of a paste open in new tabs with Enter, and replaced variables are named under
//! the field (Ctrl+Z gives back the text as pasted). "Paste and go" does both in one step and also takes files
//! copied in a file manager.

use super::Root;
use crate::nav::typed::{self, Target};
use crate::nav::{Note, expand};
use crate::shared::Shared;
use filemar_core::address::{self, Replaced};
use filemar_core::copy_path::PathStyle;
use filemar_core::i18n::t;
use filemar_core::tf;
use gpui::{Context, Window};
use std::path::PathBuf;

/// What "Paste and go" found on the clipboard.
enum Clip {
    /// One copied folder: shown.
    Folder(PathBuf),
    /// Copied items: their folder, with those in it selected.
    Select(PathBuf, Vec<String>),
    /// No files: the text is used as an address.
    Text,
}

impl Root {
    /// Ctrl+V in the address field.
    pub(super) fn address_paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.paste_into_address(&text, cx);
        }
    }

    /// Puts the paths in `text` into the address field; true when variables were replaced (the user should see
    /// the result before it is used).
    fn paste_into_address(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let style = PathStyle::native();
        let mut paths = address::clean_pasted(text, style).into_iter();
        let Some(first) = paths.next() else { return false };
        let Some(edit) = self.chrome.nav.edit.as_mut() else { return false };
        let mut replaced = Vec::new();
        let expanded = expand_into(&first, &mut replaced);
        edit.more = paths.map(|p| expand_into(&p, &mut replaced)).collect();
        let input = edit.input.clone();
        let whole = !edit.more.is_empty() || address::starts_new_path(&expanded, style);
        let range = {
            let field = input.read(cx);
            if whole { 0..field.text().len() } else { field.selection() }
        };
        input.update(cx, |i, cx| i.insert_pasted(range.clone(), &first, cx));
        if replaced.is_empty() {
            return false;
        }
        // A step of its own, so Ctrl+Z goes back to the text as pasted.
        let at = range.start;
        input.update(cx, |i, cx| i.insert_pasted(at..at + first.len(), &expanded, cx));
        let mut lines: Vec<String> =
            replaced.iter().map(|r| tf!("nav.variable_replaced", r.written, r.value)).collect();
        lines.push(t("nav.undo_restores_pasted").to_owned());
        edit.note = Some(Note { text: input.read(cx).text().to_owned(), lines, error: false });
        true
    }

    /// Enter in the address field: the chosen suggestion, else the typed address and the further pasted ones.
    pub(super) fn address_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.tabs.active_tab().path().to_path_buf();
        let Some(edit) = self.chrome.nav.edit.as_mut() else { return };
        if edit.checking {
            return;
        }
        if let Some(path) = edit.completion.chosen().cloned() {
            self.chrome.nav.edit = None;
            self.nav_action(crate::nav::NavAction::Go(path), window, cx);
            return;
        }
        let text = edit.input.read(cx).text().trim().to_owned();
        let typed: Vec<PathBuf> =
            std::iter::once(&text).chain(&edit.more).filter(|t| !t.is_empty()).map(|t| expand(t, &folder)).collect();
        if typed.is_empty() {
            self.chrome.nav.edit = None;
            self.focus_list(window, cx);
            return;
        }
        edit.checking = true;
        self.go_typed(typed, window, cx);
    }

    /// Goes to typed (or pasted) paths once a worker found out where they lead (they may be on a slow drive): the
    /// first in this tab, the others in new tabs behind it.
    fn go_typed(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new().name("address".into()).spawn(move || {
            let _ = tx.send(paths.into_iter().map(|p| (p.clone(), typed::probe(p))).collect::<Vec<_>>());
        });
        let tab = self.tabs.active_tab().id;
        cx.spawn_in(window, async move |root, cx| {
            let Ok(targets) = rx.await else { return };
            let _ = root.update_in(cx, |root, window, cx| root.typed_arrived(tab, targets, window, cx));
        })
        .detach();
    }

    fn typed_arrived(
        &mut self,
        tab: u64,
        targets: Vec<(PathBuf, Target)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(edit) = self.chrome.nav.edit.as_mut() {
            edit.checking = false;
        }
        // The paths were typed for this tab: when another tab is shown by now, nothing happens.
        if self.tabs.active_tab().id != tab {
            return;
        }
        let (mut missing, mut messages) = (Vec::new(), Vec::new());
        for (i, (typed, target)) in targets.into_iter().enumerate() {
            match target {
                Target::Missing(message) => {
                    missing.push(typed.to_string_lossy().into_owned());
                    messages.push(message);
                }
                Target::Folder(path) if i == 0 => self.go(path, cx),
                Target::File { folder, name, path } if i == 0 => self.go_to_file(folder, name, path, cx),
                Target::Folder(path) | Target::File { folder: path, .. } => self.open_in_new_tab(path, cx),
            }
        }
        if missing.is_empty() {
            self.chrome.nav.edit = None;
            self.focus_list(window, cx);
            cx.notify();
            return;
        }
        let lines = typed::missing_note(&messages);
        let Some(edit) = self.chrome.nav.edit.as_mut() else {
            // The field was left while the paths were checked: the status bar says it.
            self.show_message(lines.join("  "), true, cx);
            return;
        };
        let first = missing.remove(0);
        edit.more = missing;
        if edit.input.read(cx).text().trim() != first {
            edit.input.update(cx, |i, cx| i.set_text(first.clone(), cx));
        }
        edit.note = Some(Note { text: edit.input.read(cx).text().to_owned(), lines, error: true });
        cx.notify();
    }

    /// Shows `folder` with the file `name` selected and opens the file, like Explorer does for a typed file path.
    fn go_to_file(&mut self, folder: PathBuf, name: String, path: PathBuf, cx: &mut Context<Self>) {
        self.go(folder, cx);
        if let Some(list) = self.active_list() {
            list.update(cx, |l, cx| {
                l.reselect_names(vec![name]);
                if !l.is_read_only() {
                    cx.emit(crate::list::ListEvent::Opened(vec![path.clone()]));
                }
                l.open_files(vec![path]);
            });
        }
    }

    /// "Paste and go": copied files are shown in their folder (one copied folder is opened), text is taken as an
    /// address as if pasted into the address bar and confirmed with Enter.
    pub(super) fn paste_and_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((paths, _)) = super::remote_clip::current(cx) {
            self.clip_arrived(select_in_folder(&paths), window, cx);
            return;
        }
        let platform = Shared::get(cx).platform;
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = std::thread::Builder::new().name("clipboard".into()).spawn(move || {
            let clip = match platform.clipboard_files() {
                Ok(Some(files)) if files.paths.len() == 1 && files.paths[0].is_dir() => {
                    Clip::Folder(files.paths[0].clone())
                }
                Ok(Some(files)) if !files.paths.is_empty() => select_in_folder(&files.paths),
                _ => Clip::Text,
            };
            let _ = tx.send(clip);
        });
        cx.spawn_in(window, async move |root, cx| {
            let Ok(clip) = rx.await else { return };
            let _ = root.update_in(cx, |root, window, cx| root.clip_arrived(clip, window, cx));
        })
        .detach();
    }

    fn clip_arrived(&mut self, clip: Clip, window: &mut Window, cx: &mut Context<Self>) {
        match clip {
            Clip::Folder(folder) => self.go(folder, cx),
            Clip::Select(folder, names) => {
                self.go(folder, cx);
                if let Some(list) = self.active_list() {
                    list.update(cx, |l, _| l.reselect_names(names));
                }
            }
            Clip::Text => return self.paste_text_and_go(window, cx),
        }
        self.focus_list(window, cx);
        cx.notify();
    }

    fn paste_text_and_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
        let paths = address::clean_pasted(&text, PathStyle::native());
        if paths.is_empty() {
            self.show_message(t("nav.clipboard_holds_no_path").to_owned(), true, cx);
            return;
        }
        self.begin_address_edit(window, cx);
        if self.chrome.nav.edit.is_some() {
            if !self.paste_into_address(&text, cx) {
                self.address_submit(window, cx);
            }
            return;
        }
        // No address bar (full screen with the tab only): straight to the paths, problems in the status bar.
        let folder = self.tabs.active_tab().path().to_path_buf();
        let mut replaced = Vec::new();
        let typed = paths.iter().map(|p| expand(&expand_into(p, &mut replaced), &folder)).collect();
        self.go_typed(typed, window, cx);
    }
}

/// `path` with its variables replaced; adds what was replaced to `replaced` (each variable once).
fn expand_into(path: &str, replaced: &mut Vec<Replaced>) -> String {
    let (text, found) = address::expand_variables(path, &|name| std::env::var(name).ok());
    for r in found {
        if !replaced.contains(&r) {
            replaced.push(r);
        }
    }
    text
}

/// The folder of the first of `paths` with the names of those of `paths` in it.
fn select_in_folder(paths: &[PathBuf]) -> Clip {
    let Some(folder) = paths.first().and_then(|p| p.parent()) else { return Clip::Text };
    let names = paths
        .iter()
        .filter(|p| p.parent() == Some(folder))
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    Clip::Select(folder.to_path_buf(), names)
}
