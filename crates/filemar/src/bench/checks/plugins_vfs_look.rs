//! The plugins self-test's part for 26.7 with the fixture's root `memlook://`: an icon with several images, of
//! which the one that fits the size and the theme is drawn; a node type that names an overlay; children that
//! differ by where they are shown – a list, the navigation pane – and a node that expands in the pane, held while
//! it does; a preview and a Properties section of plugins asked about a node with contents, which they read
//! through the host; filemar's own preview and text viewer on what a node holds, the text written back; a node
//! whose type allows no reading; the Properties page of a node; and a node's own tab.

use super::super::check::{Env, StepFn, frames};
use super::plugins::State;
use super::plugins_vfs_list::{go, names, until, vfs};
use super::plugins_vfs_stream::{Line, Report};
use crate::dialogs::properties::Properties;
use crate::plugins::providers::{self, About};
use crate::plugins::vfs::contents::{self, Subject};
use filemar_core::chain;
use filemar_plugin_host::client::Answer;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use std::time::Duration;

fn at(segments: &[&str]) -> PathBuf {
    PathBuf::from(chain::path("vfs", "look", segments))
}

/// The registrations: the icon's images and the overlay of the node type.
fn look(e: &mut Env) {
    let view = &e.shared().plugins.view;
    let icon = view.icon("vfs", "look-icon");
    let widths = icon.map(|set| [8, 16, 24, 256].map(|px| set.pick(px, false).width));
    let dark = icon.is_some_and(|set| set.pick(16, true) != set.pick(16, false) && set.pick(16, true).width == 16);
    let ok = widths == Some([16, 16, 32, 32]) && dark;
    e.check("An icon has images of several sizes and one for dark themes", ok, format!("{widths:?}, dark {dark}"));
    let overlay = crate::plugins::vfs::types::get("vfs", "note").map(|t| t.overlay.clone());
    let ok = overlay.as_deref() == Some(filemar_plugin_api::abi::ICON_LINK);
    e.check("A node type names what is drawn over the icons of its nodes", ok, format!("{overlay:?}"));
}

/// The entries of the fixture's section of the pane.
fn section(e: &Env) -> Vec<(String, bool)> {
    let sections = e.shared().plugins.places.sections();
    let found = sections.iter().find(|s| s.plugin == "vfs" && s.id == "look-tree");
    found.map(|s| s.entries.iter().map(|e| (e.label.to_string(), e.has_children)).collect()).unwrap_or_default()
}

fn tree(v: &mut Vec<StepFn<State>>) {
    v.push(until(Duration::from_secs(10), |_, e| !section(e).is_empty()));
    go(v, at(&[]));
    v.push(vfs(|_, e| {
        let (pane, list) = (section(e), names(e));
        let ok = pane == [("pinned".to_owned(), true)] && list.len() == 4;
        e.check(
            "A plugin answers the children for the navigation pane and for a list",
            ok,
            format!("{pane:?} {list:?}"),
        );
        e.root(|r, _, cx| r.bench_expand_node(&at(&["pinned"]), true, cx));
    }));
    let children = |e: &Env| -> Option<Vec<String>> {
        let known = e.shared().plugins.places.children(&at(&["pinned"]));
        known.map(|c| c.iter().map(|e| e.label.to_string()).collect())
    };
    v.push(until(Duration::from_secs(10), move |_, e| children(e).is_some()));
    v.push(frames(2));
    v.push(vfs(move |_, e| {
        let rows = e.read(|r, _| r.bench_plugin_rows());
        let held = crate::plugins::vfs::held("vfs").contains(&at(&["pinned"]).to_string_lossy().into_owned());
        let below = rows.iter().any(|(name, level)| name == "p1.txt" && *level == 1);
        let ok = children(e) == Some(vec!["p1.txt".to_owned()]) && below && held;
        e.check("A node expands in the navigation pane into its children, held while it does", ok, format!("{rows:?}"));
        e.root(|r, _, cx| r.bench_expand_node(&at(&["pinned"]), false, cx));
    }));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let rows = e.read(|r, _| r.bench_plugin_rows());
        let ok = !rows.iter().any(|(name, _)| name == "p1.txt");
        e.check("A collapsed node hides its children", ok, format!("{rows:?}"));
    }));
}

/// What a worker finds about the nodes' contents.
fn work() -> Vec<Line> {
    let mut lines = Vec::new();
    let mut check = |name: &'static str, ok: bool, detail: String| lines.push(Line::Check(name, ok, detail));
    let never = || false;
    let (doc, plain, locked) = (at(&["a.lookdoc"]), at(&["b.txt"]), at(&["locked"]));

    let subject = Subject::of(&doc, &never);
    let ok = subject.as_ref().is_ok_and(|s| s.ext == "lookdoc" && s.can_read() && s.stat.label() == "a.lookdoc");
    check("A node goes by the extension of its label", ok, format!("{:?}", subject.as_ref().map(|s| s.ext.clone())));

    let preview = providers::preview(&About::node(&doc, "lookdoc"), &never);
    let ok = match &preview {
        Some(Answer::Document { lines, caption, .. }) => {
            let picture = lines.first().and_then(|l| l.image.as_ref()).map(|i| (i.width, i.height, i.rgba.0.len()));
            let text = lines.get(1).and_then(|l| l.spans.first()).map(|(text, _)| text.as_str());
            picture == Some((4, 2, 32)) && text == Some("alpha beta") && caption == "look"
        }
        _ => false,
    };
    check("A plugin's preview of a node reads it through the host and shows a picture", ok, format!("{preview:?}"));
    let shown = crate::preview::bench_load(&doc);
    check("The preview of a node is its plugin's document", shown == "picture A picture [look] 2 lines", shown);

    let sections = providers::properties(&About::node(&doc, "lookdoc"), std::slice::from_ref(&doc), &never);
    let ok = sections == [("Look facts".to_owned(), vec![("Bytes".to_owned(), "10".to_owned())])];
    check("A plugin's Properties section of a node", ok, format!("{sections:?}"));

    let shown = crate::preview::bench_load(&plain);
    check("filemar's own preview shows what a node holds", shown.starts_with("text plain text of b"), shown);
    let shown = crate::preview::bench_load(&locked);
    check("A node whose type allows no reading has no preview", shown.starts_with("message "), shown);

    let before = contents::whole_text(&plain, &never);
    let written = contents::write_text(&plain, "note", "edited by filemar");
    let after = contents::whole_text(&plain, &never);
    let ok =
        before.as_deref() == Ok("plain text of b") && written.is_ok() && after.as_deref() == Ok("edited by filemar");
    check("filemar's own text viewer reads a node and writes it back", ok, format!("{before:?} {written:?} {after:?}"));
    let restored = contents::write_text(&plain, "note", "plain text of b");
    check("The node takes its first text again", restored.is_ok(), format!("{restored:?}"));
    lines
}

fn contents_of_nodes(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|s, _| {
        let report: Report = s.vfs_look.clone();
        crate::dialogs::spawn_worker("node look self-test", move || {
            let lines = work();
            *report.lock().unwrap_or_else(PoisonError::into_inner) = Some(lines);
        });
    }));
    v.push(until(Duration::from_secs(60), |s, _| s.vfs_look.lock().unwrap_or_else(PoisonError::into_inner).is_some()));
    v.push(vfs(|s, e| {
        let lines = s.vfs_look.lock().unwrap_or_else(PoisonError::into_inner).take();
        e.check("The checks of requests about nodes ran", lines.is_some(), "");
        for line in lines.unwrap_or_default() {
            match line {
                Line::Check(name, ok, detail) => e.check(name, ok, detail),
                Line::Note(text) => e.note(text),
            }
        }
    }));
}

/// The Properties dialog's page of the open dialog.
fn page(e: &Env) -> Option<crate::dialogs::properties::BenchNode> {
    e.read(|r, cx| r.bench_dialog_as::<Properties>().and_then(|d| d.read(cx).bench_node()))
}

fn properties(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| {
        e.root(|r, window, cx| r.open_properties(vec![at(&["a.lookdoc"])], false, window, cx));
    }));
    v.push(until(Duration::from_secs(10), |_, e| page(e).is_some_and(|(_, sections)| !sections.is_empty())));
    v.push(vfs(|_, e| {
        let shown = page(e);
        let rows: Vec<(String, String)> = shown.as_ref().and_then(|(rows, _)| rows.clone().ok()).unwrap_or_default();
        let has = |title: &str, text: &str| rows.iter().any(|(t, v)| t == title && v == text);
        let ok = has("Name", "a.lookdoc")
            && has("Type", "Note")
            && has("Address", "memlook://a.lookdoc")
            && has("Words", "2")
            && shown.as_ref().is_some_and(|(_, sections)| sections == &["Look facts".to_owned()]);
        e.check("Properties show what a node has, and the plugins' sections for it", ok, format!("{shown:?}"));
        e.root(|r, window, cx| r.bench_close_dialog(window, cx));
    }));
    v.push(frames(2));
}

fn own_tab(v: &mut Vec<StepFn<State>>) {
    let text = |e: &Env| e.read(|r, cx| r.bench_file_text(cx));
    v.push(vfs(|_, e| {
        let target = filemar_plugin_api::abi::NAV_NEW_TAB;
        e.root(|r, window, cx| r.plugin_navigate(at(&["b.txt"]), target, String::new(), window, cx));
    }));
    v.push(until(Duration::from_secs(10), move |_, e| text(e).is_some()));
    v.push(vfs(move |_, e| {
        let shown = text(e);
        let ok = shown == Some(("plain text of b".to_owned(), true)) && e.active_path() == at(&["b.txt"]);
        e.check("A node with contents has a tab of its own with filemar's text viewer", ok, format!("{shown:?}"));
        e.run(crate::commands::Cmd::CloseTab);
    }));
    v.push(frames(2));
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| look(e)));
    tree(v);
    contents_of_nodes(v);
    properties(v);
    own_tab(v);
    v.push(vfs(|s, e| {
        let root = s.root.clone();
        e.root(|r, _, cx| r.go(root, cx));
    }));
    v.push(until(Duration::from_secs(10), |s, e| Path::new(&e.active_path()) == s.root && e.list_loaded()));
}
