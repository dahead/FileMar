//! The plugins' menus of their own in filemar's menus (API 0.9): an entry that names a menu as its parent is shown
//! in a submenu with that menu's title, a menu that names another one nests in it, and a button's drop-down shows
//! the entries below the button's menu. A submenu stands where its first entry would.

use crate::plugins::ui::UiContributions;
use crate::widgets::menu::MenuEntry;
use filemar_plugin_api::abi::MENU_DEPTH_MAX;

/// A plugin's entry for a menu: its plugin, the plugin's menu it names as its parent (empty: none) and the entry.
pub struct Placed {
    pub plugin: String,
    pub parent: String,
    pub entry: MenuEntry,
}

/// One entry of a menu being built, or one of the plugin's menus with what is shown in it.
enum Node {
    Leaf(MenuEntry),
    Menu { plugin: String, id: String, title: String, children: Vec<Node> },
}

/// The menus from the top down to `parent`, the menu an entry of `plugin` names, as (id, title); `None` when
/// `below` is given and `parent` does not lie in that menu (the result then starts below it). A menu that is not
/// registered ends the walk: what it held is shown at the top.
fn menu_path(ui: &UiContributions, plugin: &str, parent: &str, below: Option<&str>) -> Option<Vec<(String, String)>> {
    let mut path = Vec::new();
    let mut at = parent;
    while !at.is_empty() && path.len() <= MENU_DEPTH_MAX {
        if below == Some(at) {
            path.reverse();
            return Some(path);
        }
        let Some(menu) = ui.menu(plugin, at) else { break };
        path.push((menu.id.clone(), menu.title.clone()));
        at = &menu.parent;
    }
    if below.is_some() {
        return None;
    }
    path.reverse();
    Some(path)
}

fn insert(nodes: &mut Vec<Node>, plugin: &str, path: &[(String, String)], entry: MenuEntry) {
    let Some(((id, title), rest)) = path.split_first() else {
        nodes.push(Node::Leaf(entry));
        return;
    };
    let found = nodes.iter().position(|n| matches!(n, Node::Menu { plugin: p, id: i, .. } if p == plugin && i == id));
    let at = found.unwrap_or_else(|| {
        let (plugin, id, title) = (plugin.to_owned(), id.clone(), title.clone());
        nodes.push(Node::Menu { plugin, id, title, children: Vec::new() });
        nodes.len() - 1
    });
    if let Node::Menu { children, .. } = &mut nodes[at] {
        insert(children, plugin, rest, entry);
    }
}

fn entries(nodes: Vec<Node>) -> Vec<MenuEntry> {
    nodes
        .into_iter()
        .map(|n| match n {
            Node::Leaf(entry) => entry,
            Node::Menu { title, children, .. } => {
                MenuEntry::Submenu { label: title.into(), entries: entries(children) }
            }
        })
        .collect()
}

/// The entries `placed` with each in the submenus its parent names.
pub fn nest(ui: &UiContributions, placed: Vec<Placed>) -> Vec<MenuEntry> {
    let mut nodes = Vec::new();
    for p in placed {
        let path = menu_path(ui, &p.plugin, &p.parent, None).unwrap_or_default();
        insert(&mut nodes, &p.plugin, &path, p.entry);
    }
    entries(nodes)
}

/// The drop-down of a button whose menu is `menu`: the entries of `placed` that lie in it, in its submenus.
pub fn dropdown(ui: &UiContributions, menu: &str, placed: Vec<Placed>) -> Vec<MenuEntry> {
    let mut nodes = Vec::new();
    for p in placed {
        if let Some(path) = menu_path(ui, &p.plugin, &p.parent, Some(menu)) {
            insert(&mut nodes, &p.plugin, &path, p.entry);
        }
    }
    entries(nodes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_host::client::{Contribution, Menu};

    fn ui() -> UiContributions {
        let mut ui = UiContributions::default();
        let menu = |id: &str, parent: &str| {
            Contribution::Menu(Menu { id: id.into(), title: id.to_uppercase(), parent: parent.into() })
        };
        ui.add("p", &menu("export", ""));
        ui.add("p", &menu("text", "export"));
        ui.add("p", &menu("drop", ""));
        ui
    }

    fn placed(parent: &str, label: &str) -> Placed {
        Placed { plugin: "p".into(), parent: parent.into(), entry: MenuEntry::item(label.to_owned(), |_, _| {}) }
    }

    /// The labels of `entries`, submenus as `LABEL[…]`.
    fn shape(entries: &[MenuEntry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| match e {
                MenuEntry::Item { label, .. } => label.to_string(),
                MenuEntry::Submenu { label, entries } => format!("{label}[{}]", shape(entries).join(",")),
                MenuEntry::Separator => "-".into(),
            })
            .collect()
    }

    #[test]
    fn entries_go_into_the_submenus_their_parents_name_where_the_first_one_stands() {
        let ui = ui();
        let list = vec![
            placed("", "a"),
            placed("export", "csv"),
            placed("", "b"),
            placed("text", "txt"),
            placed("export", "json"),
            placed("missing", "c"),
        ];
        assert_eq!(shape(&nest(&ui, list)), ["a", "EXPORT[csv,TEXT[txt],json]", "b", "c"]);
    }

    #[test]
    fn a_dropdown_shows_what_lies_below_its_menu() {
        let ui = ui();
        let list = vec![placed("drop", "one"), placed("export", "csv"), placed("text", "txt"), placed("", "x")];
        assert_eq!(shape(&dropdown(&ui, "drop", list)), ["one"]);
        let list = vec![placed("export", "csv"), placed("text", "txt")];
        assert_eq!(shape(&dropdown(&ui, "export", list)), ["csv", "TEXT[txt]"]);
    }
}
