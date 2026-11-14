//! API 0.4 through the runtime: a sortable column, a navigation pane section with entries, a virtual folder listed
//! through `provide`, and the plugin's id.

use super::tests::{exchange, load};
use super::*;
use crate::protocol::{Column, Contribution, ProvideRequest, Provided, SidebarEntry, VirtualFolder};
use filemar_plugin_api::abi::{
    COLUMN_FILTER, COLUMN_SORT, FmHostApi, FmPluginApi, FmStatus, PROVIDER_FOLDER, VIRTUAL_FOLDER_COLUMN,
};
use filemar_plugin_api::{
    Color, Column as SdkColumn, Host, Plugin, ProvideRequest as SdkRequest, Provided as SdkProvided, ProviderKind,
    SidebarEntry as SdkEntry, SidebarSection, VirtualFolder as SdkFolder,
};
use std::path::Path;

struct Places {
    host: Host,
}

impl Plugin for Places {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        let column = SdkColumn { id: "tags", title: "Tags", sort: true, filter: true, ..Default::default() };
        host.register_column(&column).map_err(e)?;
        host.register_sidebar_section(&SidebarSection { id: "tag-list", title: "Tags" }).map_err(e)?;
        let folder = SdkFolder { id: "tag", title: "Tag", folder_column: true, ..Default::default() };
        host.register_virtual_folder(&folder).map_err(e)?;
        let path = host.virtual_path("tag", "Red");
        let entry =
            SdkEntry { label: "Red", path: &path, color: Color::themed(0xFF0000, 0x800000), ..Default::default() };
        host.set_sidebar_entries("tag-list", &[entry]).map_err(e)?;
        if host.set_sidebar_entries("nope", &[]) != Err(filemar_plugin_api::Error(FmStatus::NOT_FOUND)) {
            return Err("entries of an unknown section were accepted".into());
        }
        let bad_icon = SdkEntry { label: "x", path: "/", icon: "missing", ..Default::default() };
        if host.set_sidebar_entries("tag-list", &[bad_icon]).is_ok() {
            return Err("an entry with an unknown icon was accepted".into());
        }
        Ok(Places { host })
    }

    fn provide(&mut self, request: &SdkRequest<'_>) -> Option<SdkProvided> {
        if request.kind != ProviderKind::Folder || request.provider != "tag" {
            return None;
        }
        let paths = vec![format!("/files/{}.txt", request.argument), self.host.plugin_id()];
        Some(SdkProvided::Items { paths, status: "2 tagged".into(), selected: Vec::new() })
    }
}

unsafe extern "C" fn places_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Places>(host) }
}

/// The linked test plugins of this file, by library name.
pub(super) fn linked(path: &Path) -> Option<Module> {
    (path == Path::new("places")).then(|| Module::linked(places_init))
}

#[test]
fn sections_entries_and_virtual_folders_reach_filemar() {
    let storage = tempfile::tempdir().unwrap();
    let request = ProvideRequest {
        provider: "tag".into(),
        kind: PROVIDER_FOLDER,
        path: "::Plugin:places/tag/Red".into(),
        argument: "Red".into(),
        ..ProvideRequest::default()
    };
    let sent = exchange(&[load(1, "places", storage.path()), ToHost::Provide { call: 3, plugin: 1, request }]);
    let column = Column {
        id: "tags".into(),
        title: "Tags".into(),
        description: String::new(),
        width: 0,
        align: 0,
        flags: COLUMN_SORT | COLUMN_FILTER,
    };
    let section = Contribution::SidebarSection { id: "tag-list".into(), title: "Tags".into(), node: String::new() };
    let folder = VirtualFolder {
        id: "tag".into(),
        title: "Tag".into(),
        flags: VIRTUAL_FOLDER_COLUMN,
        ..VirtualFolder::default()
    };
    for c in [Contribution::Column(column), section, Contribution::VirtualFolder(folder)] {
        assert!(sent.contains(&FromHost::Contribute { plugin: 1, contribution: c.clone() }), "{c:?} in {sent:?}");
    }
    let entry = SidebarEntry {
        label: "Red".into(),
        path: "::Plugin:places/tag/Red".into(),
        tooltip: String::new(),
        icon: String::new(),
        color: 0xFFFF_0000,
        color_dark: 0xFF80_0000,
        node_type: String::new(),
    };
    let entries = FromHost::SidebarEntries { plugin: 1, section: "tag-list".into(), entries: vec![entry] };
    assert_eq!(sent.iter().filter(|m| matches!(m, FromHost::SidebarEntries { .. })).count(), 1);
    assert!(sent.contains(&entries));
    let paths = vec!["/files/Red.txt".into(), "places".into()];
    let items = Provided::Items { paths, status: "2 tagged".into(), selected: Vec::new() };
    assert!(sent.contains(&FromHost::Provided { call: 3, data: Some(items) }), "{sent:?}");
}
