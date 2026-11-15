//! API 0.9's calls that took the place of the structs with several purposes, through the runtime: one call per
//! action on a tab or a list, and one per way of selecting.

use super::api_tests::{Live, logs};
use super::api05_tests::run;
use super::*;
use crate::protocol::{FolderPart, ListRef, NodeList, NodeListInfo, NodeParts, Query, Reply, Select, TabAction};
use filemar_plugin_api::abi::{self, FmHostApi, FmPluginApi};
use filemar_plugin_api::{
    Field, FieldKind, Host, ListColumn, ListRef as SdkListRef, Pane, Plugin, Role, SelectIn, SelectMode, Value, View,
};
use std::path::Path;

struct Recut {
    host: Host,
}

impl Recut {
    fn tabs(&self) -> String {
        let (h, tab) = (&self.host, SdkListRef { tab: 7, pane: Pane::Tab, ..SdkListRef::ACTIVE });
        let done = [
            h.tab_activate(&tab),
            h.tab_close(&tab),
            h.tab_pin(&tab, true),
            h.tab_pin(&tab, false),
            h.tab_group(&tab, Some(3)),
            h.tab_group(&tab, None),
            h.group_rename(Some("w"), 3, "Work"),
            h.list_set_view(&tab, View::Tiles),
            h.list_set_sort(&tab, ListColumn::Size, true),
            h.list_set_grouping(&tab, None),
            h.list_set_filter(&tab, "*.rs"),
        ];
        // A group has an id: this is refused without asking filemar.
        let refused = h.group_rename(None, 0, "x").is_err();
        let group = h.tab_group_new(&tab, "New");
        format!("{} {refused} {group:?}", done.iter().filter(|d| d.is_ok()).count())
    }

    fn select(&self) -> String {
        let h = &self.host;
        let within = SelectIn { folder: Some("/x"), mode: SelectMode::Add, ..SelectIn::default() };
        let items = h.select_items(&within, &["/x/a", "/x/b"], Some("/x/b"));
        let pattern = h.select_pattern(&within, "*.jpg");
        let whole = (h.select_all(&SdkListRef::ACTIVE), h.select_none(&SdkListRef::ACTIVE));
        let invert = h.select_invert(&SdkListRef::ACTIVE);
        let empty = h.select_pattern(&within, " ").is_err();
        format!("{items:?} {pattern:?} {whole:?} {invert:?} {empty}")
    }
}

impl Recut {
    fn folder(&self) -> String {
        let h = &self.host;
        let marks = h.set_item_marks("/x", &[("/x/a", "m"), ("/x/a", "n"), ("/y/b", "m"), ("/x/sub/c", "m")]);
        let values = [("/x/a", Value::Number(1500)), ("/x/b", "text".into()), ("/x/c", Value::None)];
        let size = h.set_item_values("/x", "size", &values);
        let unknown = h.set_item_values("/x", "nope", &values);
        let status = h.set_folder_status("/x", "3 changed");
        let nowhere = h.set_folder_status("", "x");
        format!("{marks:?} {size:?} {} {status:?} {}", unknown.is_err(), nowhere.is_err())
    }
}

impl Recut {
    /// Registers one thing per call and says which calls were taken.
    fn places(h: &Host) -> String {
        use filemar_plugin_api::{Address, Command, DriveKinds, FileTypes, Icon, MenuPlace, NodeType, Profile, Root};
        let table = NodeType { id: "table", label: "Table", container: true, ..NodeType::default() };
        let root = Root {
            id: "db",
            title: "DB",
            scheme: "recut",
            separator: ".",
            node_type: "table",
            profile: "p",
            ..Root::default()
        };
        let setup = [
            h.register_command(&Command { id: "run", title: "Run", ..Command::default() }),
            h.register_icon(&Icon { id: "disc", width: 1, height: 1, rgba: &[0; 4], ..Icon::default() }),
            h.register_node_type(&table),
            h.register_profile(&Profile { id: "p", ..Profile::default() }),
            h.register_root(&root),
        ];
        let types = FileTypes { id: "", extensions: &[".MD"] };
        let entry = |id| filemar_plugin_api::MenuEntry { id, command: "run", ..Default::default() };
        let taken = [
            h.register_menu_entry(&entry("m-files"), MenuPlace::Files(&["md"])),
            h.register_menu_entry(&entry("m-folders"), MenuPlace::Folders),
            h.register_menu_entry(&entry("m-background"), MenuPlace::Background),
            h.register_menu_entry(&entry("m-drives"), MenuPlace::Drives(DriveKinds::OPTICAL)),
            h.register_menu_entry(&entry("m-sidebar"), MenuPlace::Sidebar),
            h.register_menu_entry(&entry("m-nodes"), MenuPlace::Nodes(&["table"])),
            h.register_icon_provider(&FileTypes { id: "p-icon", ..types }),
            h.register_thumbnail_provider(&FileTypes { id: "p-thumbnail", ..types }),
            h.register_viewer_provider(&FileTypes { id: "p-viewer", ..types }),
            h.register_preview_provider(&FileTypes { id: "p-preview", ..types }, true),
            h.register_properties_provider(&FileTypes { id: "p-properties", ..types }, "Details", false),
            h.set_drive_icon("disc", DriveKinds::OPTICAL),
            h.register_node_section("tables", "Tables", &Address::root("db")),
            // One more image of the icon: another size, for dark themes.
            h.register_icon(&Icon { id: "disc", width: 2, height: 1, rgba: &[0; 8], dark: true }),
            // Over the icon of a type's nodes: one of filemar's icons, or one of the plugin's.
            h.register_node_type(&NodeType { id: "link", overlay: abi::ICON_LINK, ..NodeType::default() }),
            h.register_node_type(&NodeType { id: "marked", overlay: "disc", ..NodeType::default() }),
            // Its nodes are files or folders to filemar.
            h.register_node_type(&NodeType { id: "doc", role: Role::File, can_read: true, ..NodeType::default() }),
            h.register_node_type(&NodeType { id: "dir", role: Role::Folder, container: true, ..NodeType::default() }),
        ];
        let refused = [
            h.register_menu_entry(
                &filemar_plugin_api::MenuEntry { id: "m-none", command: "nope", parent: "" },
                MenuPlace::Folders,
            ),
            h.register_menu_entry(&entry("m-type"), MenuPlace::Nodes(&["nope"])),
            h.set_drive_icon("nope", DriveKinds::OPTICAL),
            h.register_node_section("elsewhere", "E", &Address::root("nope")),
            h.register_node_type(&NodeType { id: "unmarked", overlay: "nope", ..NodeType::default() }),
            // A file is no container, a folder is one.
            h.register_node_type(&NodeType { id: "f", role: Role::File, container: true, ..NodeType::default() }),
            h.register_node_type(&NodeType { id: "d", role: Role::Folder, ..NodeType::default() }),
        ];
        let count = |results: &[Result<(), filemar_plugin_api::Error>]| results.iter().filter(|r| r.is_ok()).count();
        format!("places {} {} {}", count(&setup), count(&taken), count(&refused))
    }
}

impl Plugin for Recut {
    fn load(host: Host) -> Result<Self, String> {
        let size = Field { id: "size", title: "Size", kind: FieldKind::Size, ..Field::default() };
        host.register_field(&size).map_err(|e| e.to_string())?;
        host.info(&Recut::places(&host));
        Ok(Recut { host })
    }

    fn invoke(&mut self, invocation: &filemar_plugin_api::Invocation<'_>) -> Result<(), String> {
        let text = match invocation.command() {
            "tabs" => self.tabs(),
            "select" => self.select(),
            "folder" => self.folder(),
            "nodes" => format!("{:?}", self.host.node_list(&SdkListRef::ACTIVE)),
            "files" => format!("{:?}", self.host.list(&SdkListRef::ACTIVE).map(|l| l.items.len())),
            other => return Err(format!("unknown {other}")),
        };
        self.host.info(&text);
        Ok(())
    }
}

unsafe extern "C" fn recut_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Recut>(host) }
}

/// The linked test plugins of this file, by library name.
pub(super) fn linked(path: &Path) -> Option<Module> {
    (path == Path::new("recut")).then(|| Module::linked(recut_init))
}

fn start(live: &Live, storage: &Path) -> Vec<FromHost> {
    let ToHost::Load(spec) = super::tests::load(1, "recut", storage) else { unreachable!() };
    live.send(&ToHost::Load(protocol::LoadSpec { api_minor: abi::API_MINOR, ..spec }));
    let loaded = live.until(|m| matches!(m, FromHost::Loaded { .. }));
    assert!(loaded.contains(&FromHost::Loaded { plugin: 1, result: Ok(()) }), "{loaded:?}");
    loaded
}

#[test]
fn each_action_on_a_tab_or_a_list_is_a_call_of_its_own() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, storage.path());
    let (queries, seen) = run(&live, 2, "tabs", |_| Reply::ok(42));
    let tab = ListRef { tab: 7, pane: abi::PANE_TAB, ..ListRef::default() };
    let asked: Vec<(u32, u64, &str, u32)> = queries
        .iter()
        .map(|q| match q {
            Query::TabAction(TabAction { kind, group, text, value, .. }) => (*kind, *group, text.as_str(), *value),
            other => panic!("{other:?}"),
        })
        .collect();
    let expected = [
        (crate::protocol::kinds::TAB_ACTIVATE, 0, "", 0),
        (crate::protocol::kinds::TAB_CLOSE, 0, "", 0),
        (crate::protocol::kinds::TAB_PIN, 0, "", 0),
        (crate::protocol::kinds::TAB_UNPIN, 0, "", 0),
        (crate::protocol::kinds::TAB_TO_GROUP, 3, "", 0),
        (crate::protocol::kinds::TAB_UNGROUP, 0, "", 0),
        (crate::protocol::kinds::TAB_RENAME_GROUP, 3, "Work", 0),
        (crate::protocol::kinds::TAB_SET_VIEW, 0, "", abi::VIEW_TILES),
        (crate::protocol::kinds::TAB_SET_SORT, 0, "size", abi::SORT_DESCENDING),
        (crate::protocol::kinds::TAB_SET_GROUP_BY, 0, "", 0),
        (crate::protocol::kinds::TAB_SET_FILTER, 0, "*.rs", 0),
        (crate::protocol::kinds::TAB_NEW_GROUP, 0, "New", 0),
    ];
    assert_eq!(asked, expected);
    let lists: Vec<&ListRef> = queries
        .iter()
        .filter_map(|q| match q {
            Query::TabAction(action) => Some(&action.list),
            _ => None,
        })
        .collect();
    assert_eq!(lists[6], &ListRef { window: "w".into(), ..ListRef::default() }, "a group is its window's");
    assert!(lists.iter().enumerate().all(|(i, list)| i == 6 || **list == tab), "{lists:?}");
    assert_eq!(logs(&seen), ["11 true Ok(42)"]);
}

#[test]
fn each_way_of_selecting_is_a_call_of_its_own() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, storage.path());
    let (queries, seen) = run(&live, 2, "select", |_| Reply::ok(2));
    let within = Select { folder: "/x".into(), mode: abi::SELECT_ADD, ..Select::default() };
    let expected = [
        Query::Select(Select {
            what: crate::protocol::kinds::SELECT_PATHS,
            paths: vec!["/x/a".into(), "/x/b".into()],
            focus: "/x/b".into(),
            ..within.clone()
        }),
        Query::Select(Select { what: crate::protocol::kinds::SELECT_PATTERN, pattern: "*.jpg".into(), ..within }),
        Query::Select(Select { what: crate::protocol::kinds::SELECT_ALL, ..Select::default() }),
        Query::Select(Select { what: crate::protocol::kinds::SELECT_NONE, ..Select::default() }),
        Query::Select(Select { what: crate::protocol::kinds::SELECT_INVERT, ..Select::default() }),
    ];
    assert_eq!(queries, expected);
    assert_eq!(logs(&seen), ["Ok(2) Ok(2) (Ok(2), Ok(())) Ok(2) true"]);
}

#[test]
fn the_data_of_a_folder_comes_in_parts_with_its_items_named_by_path() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, storage.path());
    let (_, seen) = run(&live, 2, "folder", |_| Reply::ok(0));
    let parts: Vec<&FolderPart> = seen
        .iter()
        .filter_map(|m| match m {
            FromHost::FolderPart { folder, part, .. } if folder == "/x" => Some(part),
            _ => None,
        })
        .collect();
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    let expected = [
        // filemar keeps the items of a real folder by name; items elsewhere are left out.
        FolderPart::Marks(vec![pair("a", "m"), pair("a", "n")]),
        // A number travels in digits; an item without a value has none.
        FolderPart::Values { field: "size".into(), values: vec![pair("a", "1500"), pair("b", "text")] },
        FolderPart::Status("3 changed".into()),
    ];
    assert_eq!(parts, expected.iter().collect::<Vec<_>>());
    assert_eq!(logs(&seen), ["Ok(()) Ok(()) true Ok(()) true"]);
}

#[test]
fn a_list_of_nodes_is_read_as_nodes() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, storage.path());
    let mut nodes = NodeList::default();
    nodes.push(
        NodeParts { id: "t1", label: "Table 1", node_type: "table", ..NodeParts::default() },
        [crate::protocol::Value::Number(7), crate::protocol::Value::Text("x")],
    );
    nodes.push_deep(
        NodeParts { id: "c", node_type: "column", flags: abi::NODE_HIDDEN as u8, ..NodeParts::default() },
        [crate::protocol::Value::None],
        ["t1"].into_iter(),
    );
    let info = NodeListInfo {
        window: "w".into(),
        tab: 7,
        pane: abi::PANE_SECOND,
        container: "::Vfs:db/main".into(),
        plugin: "db".into(),
        fields: vec!["rows".into(), "kind".into()],
        nodes,
        selected: vec![1],
        focused: Some(0),
    };
    let answer = move |query: &Query| match query {
        Query::Nodes(_) => Reply::Nodes(Box::new(info.clone())),
        _ => Reply::UNSUPPORTED,
    };
    let (queries, seen) = run(&live, 2, "nodes", &answer);
    assert_eq!(queries, [Query::Nodes(ListRef::default())]);
    let table = "Node { id: \"t1\", label: \"Table 1\", node_type: \"table\", hidden: false, has_children: false, \
                 values: [Number(7), Text(\"x\")], chain: [] }";
    // The label of a node that has none is its id.
    let column = "Node { id: \"c\", label: \"c\", node_type: \"column\", hidden: true, has_children: false, \
                  values: [None], chain: [\"t1\"] }";
    let expected = format!(
        "Ok(NodeListInfo {{ window: \"w\", tab: 7, pane: Second, container: \"::Vfs:db/main\", plugin: \"db\", \
         fields: [\"rows\", \"kind\"], nodes: [{table}, {column}], selected: [1], focused: Some(0) }})"
    );
    assert_eq!(logs(&seen), [expected.as_str()]);
    // A list of nodes is no list of files: filemar says so, and the plugin hears it.
    let (_, seen) = run(&live, 3, "files", &answer);
    assert_eq!(logs(&seen), ["Err(Error(FmStatus(4)))"]);
}

#[test]
fn menu_entries_providers_drive_icons_and_node_sections_register_one_thing_each() {
    use crate::protocol::{Contribution, MENU_NODES};
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    let loaded = start(&live, storage.path());
    assert_eq!(logs(&loaded), ["places 5 18 0"]);
    let contributions: Vec<&Contribution> = loaded
        .iter()
        .filter_map(|m| match m {
            FromHost::Contribute { contribution, .. } => Some(contribution),
            _ => None,
        })
        .collect();
    let menus: Vec<(&str, u32, usize, u32, usize)> = contributions
        .iter()
        .filter_map(|c| match c {
            Contribution::MenuItem { id, targets, extensions, drive_kinds, node_types, .. } => {
                Some((id.as_str(), *targets, extensions.len(), *drive_kinds, node_types.len()))
            }
            _ => None,
        })
        .collect();
    let images: Vec<(u32, bool)> = contributions
        .iter()
        .filter_map(|c| match c {
            Contribution::Icon(i) => Some((i.width, i.dark)),
            _ => None,
        })
        .collect();
    assert_eq!(images, [(1, false), (2, true)], "the second image joins the icon's first");
    let overlays: Vec<&str> = contributions
        .iter()
        .filter_map(|c| match c {
            Contribution::NodeType(t) if !t.overlay.is_empty() => Some(t.overlay.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(overlays, [abi::ICON_LINK, "disc"]);
    let expected = [
        ("m-files", crate::protocol::kinds::MENU_FILES, 1, 0, 0),
        ("m-folders", crate::protocol::kinds::MENU_FOLDERS, 0, 0, 0),
        ("m-background", crate::protocol::kinds::MENU_BACKGROUND, 0, 0, 0),
        ("m-drives", crate::protocol::kinds::MENU_DRIVES, 0, abi::DRIVE_OPTICAL, 0),
        ("m-sidebar", crate::protocol::kinds::MENU_SIDEBAR, 0, 0, 0),
        ("m-nodes", MENU_NODES, 0, 0, 1),
    ];
    assert_eq!(menus, expected);
    let providers: Vec<(&str, u32, &str, &str, u32)> = contributions
        .iter()
        .filter_map(|c| match c {
            Contribution::Provider(p) => {
                Some((p.id.as_str(), p.kind, p.title.as_str(), p.extensions[0].as_str(), p.flags))
            }
            _ => None,
        })
        .collect();
    let expected = [
        ("p-icon", crate::protocol::kinds::PROVIDER_ICON, "", "md", 0),
        ("p-thumbnail", crate::protocol::kinds::PROVIDER_THUMBNAIL, "", "md", 0),
        ("p-viewer", crate::protocol::kinds::PROVIDER_VIEWER, "", "md", 0),
        ("p-preview", crate::protocol::kinds::PROVIDER_PREVIEW, "", "md", crate::protocol::kinds::PROVIDE_FOLDERS),
        ("p-properties", crate::protocol::kinds::PROVIDER_PROPERTIES, "Details", "md", 0),
    ];
    assert_eq!(providers, expected);
    let drive_icon = crate::protocol::Action::DriveIcon { icon: "disc".into(), drive_kinds: abi::DRIVE_OPTICAL };
    assert!(super::api_tests::actions(&loaded).contains(&&drive_icon), "{loaded:?}");
    let section = contributions.iter().find_map(|c| match c {
        Contribution::SidebarSection { id, title, node } => Some((id.as_str(), title.as_str(), node.as_str())),
        _ => None,
    });
    let node = filemar_core::chain::path::<&str>("recut", "db", &[]);
    assert_eq!(section, Some(("tables", "Tables", node.as_str())));
}
