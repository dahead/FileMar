//! API 0.2 through the runtime: columns, marks, icons, events and folder data from an SDK plugin, and a plugin built
//! for API 0.1 (smaller structs, no event handler) that must keep working.

use super::tests::{exchange, load};
use super::*;
use crate::protocol::{Column, Contribution, Event, FolderData, Icon, Mark};
use filemar_plugin_api::abi::{
    self, DRIVE_OPTICAL, EVENT_FOLDER, FOLDER_SHOWN, FmCommand, FmHostApi, FmMenuItem, FmPluginApi, FmStatus, FmStr,
    FmStrList, MARK_COLOR_NAME, MENU_DRIVES,
};
use filemar_plugin_api::{
    Align, Color, Column as SdkColumn, DriveKinds, Events, FolderData as SdkFolderData, Host, Icon as SdkIcon,
    Mark as SdkMark, Plugin,
};
use std::ffi::c_void;
use std::path::Path;

/// Registers a column, two marks and a disc icon; answers folder events with data and a status message.
struct Marks {
    host: Host,
}

const PIXELS: [u8; 8] = [255, 0, 0, 255, 0, 0, 255, 128];

impl Plugin for Marks {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        host.register_column(&SdkColumn {
            id: "state",
            title: "State",
            width: 40,
            align: Align::Center,
            ..Default::default()
        })
        .map_err(e)?;
        let new = SdkMark {
            id: "new",
            column: "state",
            text: "N",
            label: "New",
            color: Color::rgb(0x3CA05A),
            color_name: true,
        };
        host.register_mark(&new).map_err(e)?;
        let unknown_column = SdkMark { id: "x", column: "missing", ..SdkMark::default() };
        if host.register_mark(&unknown_column) != Err(filemar_plugin_api::Error(FmStatus::NOT_FOUND)) {
            return Err("a mark of an unknown column was accepted".into());
        }
        let bad = SdkIcon { id: "bad", width: 2, height: 2, rgba: &PIXELS, ..SdkIcon::default() };
        if host.register_icon(&bad).is_ok() {
            return Err("an icon with too few pixels was accepted".into());
        }
        let disc = SdkIcon { id: "disc", width: 2, height: 1, rgba: &PIXELS, drive_kinds: DriveKinds::OPTICAL };
        host.register_icon(&disc).map_err(e)?;
        host.subscribe(Events::FOLDER).map_err(e)?;
        Ok(Marks { host })
    }

    fn event(&mut self, event: &filemar_plugin_api::Event<'_>) {
        let filemar_plugin_api::Event::Folder { folder, .. } = *event else { return };
        let data = SdkFolderData { folder, marks: &[("a.txt", "new")], status: "Marks: 1" };
        if self.host.set_folder_data(&data).is_err() {
            self.host.error("set_folder_data failed");
        }
        self.host.show_status("marked", false);
    }
}

unsafe extern "C" fn marks_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Marks>(host) }
}

/// The linked test plugins of this file, by library name.
pub(super) fn linked(path: &Path) -> Option<Module> {
    if path == Path::new("marks") {
        Some(Module::linked(marks_init))
    } else if path == Path::new("old") {
        let mut module = Module::linked(old_init);
        module.api_version = abi::pack_version(0, 1);
        Some(module)
    } else {
        None
    }
}

#[test]
fn columns_marks_icons_and_folder_data_reach_filemar() {
    let storage = tempfile::tempdir().unwrap();
    let event = Event::Folder { folder: "/w".into(), reason: FOLDER_SHOWN };
    let sent = exchange(&[load(1, "marks", storage.path()), ToHost::Event { call: 5, plugin: 1, event }]);
    let contributions: Vec<&Contribution> = sent
        .iter()
        .filter_map(|m| if let FromHost::Contribute { contribution, .. } = m { Some(contribution) } else { None })
        .collect();
    let column = Column { id: "state".into(), title: "State".into(), description: "".into(), width: 40, align: 1 };
    let mark = Mark {
        id: "new".into(),
        column: "state".into(),
        text: "N".into(),
        label: "New".into(),
        color: 0xFF3C_A05A,
        color_dark: 0,
        flags: MARK_COLOR_NAME,
    };
    let icon = Icon { id: "disc".into(), width: 2, height: 1, rgba: PIXELS.to_vec(), drive_kinds: DRIVE_OPTICAL };
    assert_eq!(contributions, [&Contribution::Column(column), &Contribution::Mark(mark), &Contribution::Icon(icon)]);
    assert!(sent.contains(&FromHost::Subscribe { plugin: 1, events: EVENT_FOLDER }));
    let data =
        FolderData { folder: "/w".into(), marks: vec![("a.txt".into(), "new".into())], status: "Marks: 1".into() };
    let at = |m: &FromHost| sent.iter().position(|x| x == m).unwrap();
    let data_at = at(&FromHost::FolderData { plugin: 1, data });
    let status_at = at(&FromHost::Status { plugin: 1, error: false, text: "marked".into() });
    let done_at = at(&FromHost::Done { call: 5, ok: true });
    assert!(data_at < status_at && status_at < done_at, "the plugin's answer arrives before the event is done");
}

// ---- A plugin built for API 0.1, written against the raw ABI as a C plugin would be. ----

/// The 0.1 part of the plugin table: what a plugin built for 0.1 hands the host.
#[repr(C)]
struct OldPluginApi {
    size: usize,
    plugin: *mut c_void,
    invoke: unsafe extern "C" fn(*mut c_void, *const abi::FmInvocation) -> FmStatus,
    shutdown: unsafe extern "C" fn(*mut c_void),
}

/// The 0.1 menu item (no `drive_kinds`).
#[repr(C)]
struct OldMenuItem {
    size: usize,
    id: FmStr,
    command: FmStr,
    targets: u32,
    extensions: FmStrList,
}

unsafe extern "C" fn old_invoke(_: *mut c_void, _: *const abi::FmInvocation) -> FmStatus {
    FmStatus::OK
}

unsafe extern "C" fn old_shutdown(_: *mut c_void) {}

static OLD_API: OldPluginApi = OldPluginApi {
    size: size_of::<OldPluginApi>(),
    plugin: std::ptr::null_mut(),
    invoke: old_invoke,
    shutdown: old_shutdown,
};

// SAFETY: the table is never written; the null pointer is never dereferenced.
unsafe impl Sync for OldPluginApi {}

unsafe extern "C" fn old_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: the host's table, valid during `init`.
    let host = unsafe { &*host };
    let command = FmCommand {
        size: size_of::<FmCommand>(),
        id: FmStr::new("eject"),
        title: FmStr::new("Eject"),
        description: FmStr::EMPTY,
        shortcut: FmStr::EMPTY,
    };
    let item = OldMenuItem {
        size: size_of::<OldMenuItem>(),
        id: FmStr::new("eject-menu"),
        command: FmStr::new("eject"),
        targets: MENU_DRIVES,
        extensions: FmStrList::EMPTY,
    };
    // SAFETY: valid table and structs for the calls; the 0.1 item is a prefix of `FmMenuItem`.
    unsafe {
        if (host.register_command)(host.host, &command) != FmStatus::OK
            || (host.register_menu_item)(host.host, (&raw const item).cast::<FmMenuItem>()) != FmStatus::OK
        {
            return std::ptr::null();
        }
    }
    (&raw const OLD_API).cast()
}

#[test]
fn a_plugin_built_for_0_1_still_loads_and_gets_no_events() {
    assert_eq!(size_of::<OldMenuItem>(), abi::MENU_ITEM_SIZE_0_1);
    assert_eq!(size_of::<OldPluginApi>(), abi::PLUGIN_API_SIZE_0_1);
    let storage = tempfile::tempdir().unwrap();
    let event = Event::Folder { folder: "/w".into(), reason: FOLDER_SHOWN };
    let sent = exchange(&[load(3, "old", storage.path()), ToHost::Event { call: 7, plugin: 3, event }]);
    let item = Contribution::MenuItem {
        id: "eject-menu".into(),
        command: "eject".into(),
        targets: MENU_DRIVES,
        extensions: Vec::new(),
        drive_kinds: 0,
    };
    assert!(sent.contains(&FromHost::Contribute { plugin: 3, contribution: item }));
    assert!(sent.contains(&FromHost::Loaded { plugin: 3, result: Ok(()) }));
    assert!(sent.contains(&FromHost::Done { call: 7, ok: false }), "no event handler: the event is not handled");
}
