//! The typed address taking effect, and pasting into it. Enter checks on a worker where each address leads before
//! the tab goes anywhere: a folder is shown, a file's folder with the file selected (the file opens, like in
//! Explorer), and an address that leads nowhere keeps the field open with the reason under it, the tab untouched.
//! A paste is cleaned up into paths (core `address`): a path of its own replaces the field's text instead of being
//! put into it, the further lines of a paste open in new tabs with Enter, and replaced variables are named under
//! the field (Ctrl+Z gives back the text as pasted). "Paste and go" does both in one step and also takes files
//! copied in a file manager (the navigator part's command).

use super::navigator;
use super::navigator::Navigator;
use super::part::{WinCx, WindowRequest};
use super::workspace;
use crate::nav::Note;
use crate::nav::typed::{self, Nowhere, Target};
use crate::tabs::TabId;
use filemar_core::address::{self, AddressProblem, Replaced};
use filemar_core::copy_path::PathStyle;
use filemar_core::keys::{Key, KeyboardShortcut};
use filemar_fs::path::{LocalPath, Place};
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_ui_base::keys::keyboard;
use filemar_ui_base::notice::{Notice, Severity};
use gpui::App;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

/// What "Paste and go" found on the clipboard.
enum Clip {
    /// One copied folder: shown.
    Folder(Place),
    /// Copied items: their folder, with those in it selected.
    Select(Place, Vec<OsString>),
    /// No files: the text is used as an address.
    Text,
}

impl Navigator {
    /// Paste and go: one copied folder is shown, copied items are selected in their folder, else the clipboard's text
    /// is used as an address. The clipboard is read on a worker.
    pub(super) fn paste_and_go(&mut self, wcx: &mut WinCx<'_, '_>) {
        if let Some(files) = super::remote_clip::current(wcx.cx) {
            return self.clip_arrived(select_in_folder(&files.paths), wcx);
        }
        let platform = filemar_platform::current();
        let work = move || match platform.clipboard().clipboard_files() {
            Ok(Some(files)) if files.paths.len() == 1 && files.paths[0].is_dir() => {
                Clip::Folder(Place::Folder(LocalPath::from_system(files.paths[0].clone())))
            }
            Ok(Some(files)) if !files.paths.is_empty() => select_in_folder(&files.paths),
            _ => Clip::Text,
        };
        filemar_ui_base::worker::run_in(wcx.window, wcx.cx, "clipboard", work, |root, clip, window, cx| {
            let Some(clip) = clip else { return };
            root.with_part(navigator::at, window, cx, |n, wcx| n.clip_arrived(clip, wcx));
        });
    }

    fn clip_arrived(&mut self, clip: Clip, wcx: &mut WinCx<'_, '_>) {
        match clip {
            Clip::Folder(folder) => wcx.later(workspace::at, move |w, wcx| w.go(folder, wcx)),
            Clip::Select(folder, names) => {
                wcx.later(workspace::at, move |w, wcx| w.go(folder, wcx));
                wcx.later(workspace::at, move |w, wcx| w.select_names(names, wcx));
            }
            Clip::Text => return self.paste_text_and_go(wcx),
        }
        wcx.request(WindowRequest::FocusList);
        wcx.request(WindowRequest::Notify);
    }

    /// Ctrl+V in the address field.
    pub(super) fn address_paste(&mut self, wcx: &mut WinCx<'_, '_>) {
        if let Some(text) = wcx.cx.read_from_clipboard().and_then(|item| item.text()) {
            self.paste_into_address(&text, wcx.cx);
        }
    }

    /// Puts the paths in `text` into the address field; true when variables were replaced (the user should see
    /// the result before it is used).
    fn paste_into_address(&mut self, text: &str, cx: &mut App) -> bool {
        let mut paths = address::clean_pasted(text, PathStyle::native()).into_iter();
        let Some(first) = paths.next() else { return false };
        let Some(edit) = self.bar.edit_mut() else { return false };
        let mut replaced = Vec::new();
        let expanded = expand_into(&first, &mut replaced);
        edit.more = paths.map(|p| expand_into(&p, &mut replaced)).collect();
        let input = edit.input.clone();
        let whole = !edit.more.is_empty() || typed::starts_new_place(&expanded);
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
        let undo = KeyboardShortcut::new(keyboard().command(), Key::Z);
        let mut lines: Vec<String> =
            replaced.iter().map(|r| tf!("nav.variable_replaced", r.written, r.value)).collect();
        lines.push(tf!("nav.undo_restores_pasted", undo.label(keyboard())));
        edit.note = Some(Note { field: input.read(cx).text().to_owned(), lines, severity: Severity::Info });
        true
    }

    /// Enter in the address field: the chosen suggestion, else the typed address and the further pasted ones.
    pub(super) fn address_submit(&mut self, wcx: &mut WinCx<'_, '_>) {
        let folder = Some(wcx.read.tabs().strip().active_tab().place().clone());
        let Some(edit) = self.bar.edit_mut() else { return };
        if edit.checking {
            return;
        }
        if let Some(place) = edit.completion.chosen_place() {
            self.bar.end_edit();
            Self::nav_action(crate::nav::NavAction::Go(place), wcx);
            return;
        }
        let text = edit.input.read(wcx.cx).text().trim().to_owned();
        let typed: Vec<String> = std::iter::once(&text).chain(&edit.more).filter(|t| !t.is_empty()).cloned().collect();
        if typed.is_empty() {
            self.bar.end_edit();
            wcx.request(WindowRequest::FocusList);
            return;
        }
        edit.checking = true;
        Self::go_typed(typed, folder, wcx);
    }

    /// Goes to typed (or pasted) addresses, read from `folder` (the shown place), once a worker found out where they
    /// lead (they may be on a slow drive): the first in this tab, the others in new tabs behind it. Each comes back
    /// with the text the field shows when it leads nowhere: its place's, or the typed one that names no place.
    fn go_typed(texts: Vec<String>, folder: Option<Place>, wcx: &mut WinCx<'_, '_>) {
        let read = texts.into_iter().map(|text| match typed::place(&text, folder.as_ref()) {
            Ok(place) => (place.to_string(), Ok(place)),
            Err(problem) => (text, Err(problem)),
        });
        let read: Vec<_> = read.collect();
        let work = move || {
            let target = |read: Result<Place, AddressProblem>| {
                read.map_or_else(|problem| Target::Missing(Nowhere::Unnamed(problem)), typed::probe)
            };
            read.into_iter().map(|(text, read)| (text, target(read))).collect::<Vec<_>>()
        };
        let tab = wcx.read.tabs().strip().active_tab().id();
        filemar_ui_base::worker::run_in(wcx.window, wcx.cx, "address", work, move |root, targets, window, cx| {
            let Some(targets) = targets else { return };
            root.with_part(navigator::at, window, cx, |n, wcx| n.typed_arrived(tab, targets, wcx));
        });
    }

    fn typed_arrived(&mut self, tab: TabId, targets: Vec<(String, Target)>, wcx: &mut WinCx<'_, '_>) {
        if let Some(edit) = self.bar.edit_mut() {
            edit.checking = false;
        }
        // The paths were typed for this tab: when another tab is shown by now, nothing happens.
        if wcx.read.tabs().strip().active_tab().id() != tab {
            return;
        }
        let (mut missing, mut nowhere) = (Vec::new(), Vec::new());
        for (i, (typed, target)) in targets.into_iter().enumerate() {
            match target {
                Target::Missing(why) => {
                    nowhere.push((typed.clone(), why));
                    missing.push(typed);
                }
                Target::Folder(place) if i == 0 => wcx.later(workspace::at, move |w, wcx| w.go(place, wcx)),
                // The file's folder with the file selected; the file opens, like Explorer does for a typed file path.
                Target::File { folder, name, path } if i == 0 => {
                    wcx.later(workspace::at, move |w, wcx| w.go(folder, wcx));
                    wcx.later(workspace::at, move |w, wcx| w.select_names(vec![name], wcx));
                    wcx.later(workspace::at, move |w, wcx| w.open_files(vec![path], wcx));
                }
                Target::Folder(place) | Target::File { folder: place, .. } => {
                    wcx.later(workspace::at, move |w, wcx| w.open_in_new_tab(place, wcx))
                }
            }
        }
        if missing.is_empty() {
            self.bar.end_edit();
            wcx.request(WindowRequest::FocusList);
            wcx.request(WindowRequest::Notify);
            return;
        }
        let lines = typed::missing_note(&nowhere);
        let Some(edit) = self.bar.edit_mut() else {
            // The field was left while the paths were checked: the status bar says it.
            wcx.request(WindowRequest::Message(Notice::error(lines.join("  "))));
            return;
        };
        let first = missing.remove(0);
        edit.more = missing;
        if edit.input.read(wcx.cx).text().trim() != first {
            edit.input.update(wcx.cx, |i, cx| i.set_text(first.clone(), cx));
        }
        edit.note = Some(Note { field: edit.input.read(wcx.cx).text().to_owned(), lines, severity: Severity::Error });
        wcx.request(WindowRequest::Notify);
    }

    /// Paste and go with no files on the clipboard: its text is typed into the address field and used at once (where
    /// a variable was replaced, the field shows the result first).
    fn paste_text_and_go(&mut self, wcx: &mut WinCx<'_, '_>) {
        let text = wcx.cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
        let paths = address::clean_pasted(&text, PathStyle::native());
        if paths.is_empty() {
            wcx.request(WindowRequest::Message(Notice::error(t("nav.clipboard_holds_no_path"))));
            return;
        }
        self.begin_edit(wcx);
        if self.bar.editing() {
            if !self.paste_into_address(&text, wcx.cx) {
                self.address_submit(wcx);
            }
            return;
        }
        // No address bar (full screen with the tab only): straight to the places, problems in the status bar.
        let folder = Some(wcx.read.tabs().strip().active_tab().place().clone());
        let mut replaced = Vec::new();
        let typed = paths.iter().map(|p| expand_into(p, &mut replaced)).collect();
        Self::go_typed(typed, folder, wcx);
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
    let Some(place) = crate::archive::place_of(folder) else { return Clip::Text };
    let names = paths
        .iter()
        .filter(|p| p.parent() == Some(folder))
        .filter_map(|p| p.file_name().map(OsStr::to_os_string))
        .collect();
    Clip::Select(place, names)
}
