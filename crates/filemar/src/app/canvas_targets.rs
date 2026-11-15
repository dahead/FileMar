//! The targets of a canvas's items (API 0.9, `abi::FmCanvasHit::target`) in this window: a double click opens one
//! as the list opens it, the context menu of the selected ones is that of nodes in their level (their plugin's
//! entries for their types) or the menu of real files and folders – open, clipboard, delete, the plugins' entries,
//! the system's menu (Windows) and Properties. What a target is (a node's type, a folder or a file) is read on a
//! worker before the menu opens.

use super::Root;
use super::plugin_glue::Target;
use crate::commands::{Cmd, Command};
use crate::plugins::registry::MenuTarget;
use crate::shared::Shared;
use crate::sidebar::SideAction;
use crate::widgets::menu::MenuEntry;
use filemar_core::file_ops::OpKind;
use filemar_core::virtual_folder;
use gpui::{Context, Pixels, Point, Window};
use std::path::{Path, PathBuf};

/// What a menu entry does.
type Act = Box<dyn Fn(&mut Root, &mut Window, &mut Context<Root>)>;

/// What the targets of a menu are.
enum Targets {
    /// Nodes of one plugin: (path, node type).
    Nodes { plugin: String, nodes: Vec<(String, String)> },
    /// Real files and folders: (path, is a folder).
    Real(Vec<(PathBuf, bool)>),
}

/// Reads what `targets` are: the nodes of the first one's plugin, or the real ones; `None` when none is left.
fn read(targets: Vec<PathBuf>) -> Option<Targets> {
    let first = targets.first()?;
    match virtual_folder::vfs_level(first) {
        Some(level) => {
            let plugin = level.plugin.to_owned();
            let of_plugin = |p: &PathBuf| virtual_folder::vfs_level(p).is_some_and(|l| l.plugin == plugin);
            let nodes: Vec<(String, String)> = targets
                .iter()
                .filter(|p| of_plugin(p))
                .filter_map(|p| {
                    let (stat, _) = crate::plugins::vfs::stream::node(p, &|| false).ok()?;
                    Some((p.to_string_lossy().into_owned(), stat.node_type().to_owned()))
                })
                .collect();
            (!nodes.is_empty()).then_some(Targets::Nodes { plugin, nodes })
        }
        None => {
            let real: Vec<(PathBuf, bool)> = targets
                .into_iter()
                .filter(|p| virtual_folder::vfs_level(p).is_none() && p.exists())
                .map(|p| {
                    let dir = p.is_dir();
                    (p, dir)
                })
                .collect();
            (!real.is_empty()).then_some(Targets::Real(real))
        }
    }
}

impl Root {
    /// Opens the context menu of a canvas's selected targets at `at`, once a worker read what they are.
    pub(super) fn canvas_target_menu(
        &mut self,
        targets: Vec<PathBuf>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (tx, rx) = futures::channel::oneshot::channel();
        crate::dialogs::spawn_worker("canvas menu", move || {
            let _ = tx.send(read(targets));
        });
        cx.spawn_in(window, async move |root, cx| {
            let Ok(Some(targets)) = rx.await else { return };
            let _ = root.update_in(cx, |root, window, cx| {
                let entries = match &targets {
                    Targets::Nodes { plugin, nodes } => root.surface_menu(plugin, nodes, cx),
                    Targets::Real(items) => root.real_targets_menu(items, cx),
                };
                root.open_menu(entries, at, window, cx);
            });
        })
        .detach();
    }

    /// The menu of real files and folders that are no list's selection.
    fn real_targets_menu(&self, items: &[(PathBuf, bool)], cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let root = cx.weak_entity();
        let paths: Vec<PathBuf> = items.iter().map(|(p, _)| p.clone()).collect();
        let first = paths[0].clone();
        let shown = first.parent().map_or_else(|| first.clone(), Path::to_path_buf);
        let mut out = Vec::new();
        let item = |label: &str, f: Act| {
            let root = root.clone();
            MenuEntry::item(label.to_owned(), move |window, cx| {
                let _ = root.update(cx, |r, cx| f(r, window, cx));
            })
        };
        let open = paths.clone();
        out.push(
            item(
                Command::get(Cmd::Open).text(),
                Box::new(move |r, window, cx| {
                    for path in &open {
                        r.plugin_open(path.clone(), window, cx);
                    }
                }),
            )
            .bold(),
        );
        match items {
            [(folder, true)] => {
                for (cmd, action) in [
                    (Cmd::OpenInNewTab, SideAction::GoNewTab(folder.clone())),
                    (Cmd::OpenInNewWindow, SideAction::NewWindow(folder.clone())),
                ] {
                    out.push(item(
                        Command::get(cmd).text(),
                        Box::new(move |r, w, cx| r.side_action(action.clone(), w, cx)),
                    ));
                }
            }
            [(file, false)] => {
                let file = file.clone();
                out.push(item(
                    Command::get(Cmd::OpenWith).text(),
                    Box::new(move |r, w, cx| r.plugin_open_with(file.clone(), w, cx)),
                ));
            }
            _ => {}
        }
        let location = SideAction::ShowInFolder(first.clone());
        out.push(item(
            Command::get(Cmd::OpenFileLocation).text(),
            Box::new(move |r, w, cx| r.side_action(location.clone(), w, cx)),
        ));
        out.push(MenuEntry::Separator);
        for cut in [true, false] {
            let (p, s) = (paths.clone(), shown.clone());
            let cmd = if cut { Cmd::Cut } else { Cmd::Copy };
            out.push(item(
                Command::get(cmd).text(),
                Box::new(move |r, w, cx| r.put_on_clipboard(p.clone(), cut, s.clone(), w, cx)),
            ));
        }
        let text: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        out.push(item(
            Command::get(Cmd::CopyPath).text(),
            Box::new(move |_, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.join("\n")))),
        ));
        let trash = paths.clone();
        out.push(item(
            Command::get(Cmd::Delete).text(),
            Box::new(move |r, _, cx| {
                let id = r.id.clone();
                crate::ops::start(OpKind::Trash, trash.clone(), None, &id, cx);
            }),
        ));
        let on = Target { folder: shown, selection: paths.clone() };
        let plugin_entries = super::plugin_glue::menu_entries(&root, MenuTarget::Items(items), Some(on), cx);
        if !plugin_entries.is_empty() {
            out.push(MenuEntry::Separator);
            out.extend(plugin_entries);
        }
        out.push(MenuEntry::Separator);
        if Shared::get(cx).platform.capabilities().native_menu {
            let native = paths.clone();
            out.push(item(
                Command::get(Cmd::ShowMoreOptions).text(),
                Box::new(move |r, w, cx| r.native_menu_for(&native, w, cx)),
            ));
        }
        out.push(item(
            Command::get(Cmd::Properties).text(),
            Box::new(move |r, w, cx| r.open_properties(paths.clone(), false, w, cx)),
        ));
        out
    }
}
