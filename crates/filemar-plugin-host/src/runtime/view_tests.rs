//! Fields, marks, icons, drive icons, events and folder data from an SDK plugin through the runtime, and a plugin
//! built for another API version, which is refused.

use super::tests::{exchange, load};
use super::*;
use crate::protocol::{Action, Contribution, Event, Field, FolderPart, Icon, Mark};
use filemar_plugin_api::abi::{
    self, DRIVE_OPTICAL, EVENT_FOLDER, FOLDER_SHOWN, FmHostApi, FmPluginApi, FmStatus, MARK_COLOR_NAME,
};
use filemar_plugin_api::{
    Align, Color, DriveKinds, Events, Field as SdkField, Host, Icon as SdkIcon, Mark as SdkMark, Plugin,
};
use std::path::Path;

/// Registers a field, two marks and a disc icon for optical drives; answers folder events with marks, a status text
/// and a status message.
struct Marks {
    host: Host,
}

const PIXELS: [u8; 8] = [255, 0, 0, 255, 0, 0, 255, 128];

impl Plugin for Marks {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        host.register_field(&SdkField {
            id: "state",
            title: "State",
            width: 40,
            align: Align::Center,
            ..Default::default()
        })
        .map_err(e)?;
        let disc = SdkIcon { id: "disc", width: 2, height: 1, rgba: &PIXELS, dark: false };
        host.register_icon(&disc).map_err(e)?;
        host.set_drive_icon("disc", DriveKinds::OPTICAL).map_err(e)?;
        let new = SdkMark {
            id: "new",
            column: "state",
            text: "N",
            label: "New",
            color: Color::rgb(0x3CA05A),
            color_name: true,
            overlay: "disc",
            ..Default::default()
        };
        host.register_mark(&new).map_err(e)?;
        let unknown_column = SdkMark { id: "x", column: "missing", ..SdkMark::default() };
        if host.register_mark(&unknown_column) != Err(filemar_plugin_api::Error(FmStatus::NOT_FOUND)) {
            return Err("a mark of an unknown field was accepted".into());
        }
        let bad = SdkIcon { id: "bad", width: 2, height: 2, rgba: &PIXELS, ..SdkIcon::default() };
        if host.register_icon(&bad).is_ok() {
            return Err("an icon with too few pixels was accepted".into());
        }
        host.subscribe(Events::FOLDER).map_err(e)?;
        Ok(Marks { host })
    }

    fn event(&mut self, event: &filemar_plugin_api::Event<'_>) {
        let filemar_plugin_api::Event::Folder { folder, names, .. } = event else { return };
        if !names.is_empty() {
            // A change: only the named items are looked at again.
            self.host.show_status(&format!("changed {}", names.join(",")), false);
            return;
        }
        let item = format!("{folder}/a.txt");
        let set = self.host.set_item_marks(folder, &[(&item, "new")]);
        if set.and_then(|()| self.host.set_folder_status(folder, "Marks: 1")).is_err() {
            self.host.error("the folder's data was refused");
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
        let mut module = Module::linked(marks_init);
        module.api_version = abi::pack_version(abi::API_MAJOR, abi::API_MINOR_MIN - 1);
        Some(module)
    } else {
        None
    }
}

#[test]
fn fields_marks_icons_and_folder_data_reach_filemar() {
    let storage = tempfile::tempdir().unwrap();
    let event = Event::Folder { folder: "/w".into(), reason: FOLDER_SHOWN, names: Vec::new() };
    let names = vec!["b.txt".into(), "c d.txt".into()];
    let changed = Event::Folder { folder: "/w".into(), reason: abi::FOLDER_CHANGED, names };
    let sent = exchange(&[
        load(1, "marks", storage.path()),
        ToHost::Event { call: 5, plugin: 1, event },
        ToHost::Event { call: 6, plugin: 1, event: changed },
    ]);
    assert!(sent.contains(&FromHost::Status { plugin: 1, error: false, text: "changed b.txt,c d.txt".into() }));
    let contributions: Vec<&Contribution> = sent
        .iter()
        .filter_map(|m| if let FromHost::Contribute { contribution, .. } = m { Some(contribution) } else { None })
        .collect();
    let field = Field { id: "state".into(), title: "State".into(), width: 40, align: 1, ..Field::default() };
    let mark = Mark {
        id: "new".into(),
        column: "state".into(),
        text: "N".into(),
        label: "New".into(),
        color: 0xFF3C_A05A,
        color_dark: 0,
        flags: MARK_COLOR_NAME,
        icon: String::new(),
        overlay: "disc".into(),
    };
    let icon = Icon { id: "disc".into(), width: 2, height: 1, rgba: PIXELS.to_vec(), dark: false };
    assert_eq!(contributions, [&Contribution::Field(field), &Contribution::Icon(icon), &Contribution::Mark(mark)]);
    let drives = Action::DriveIcon { icon: "disc".into(), drive_kinds: DRIVE_OPTICAL };
    assert!(sent.contains(&FromHost::Act { plugin: 1, action: drives }), "{sent:?}");
    assert!(sent.contains(&FromHost::Subscribe { plugin: 1, events: EVENT_FOLDER }));
    let marks = FolderPart::Marks(vec![("a.txt".into(), "new".into())]);
    let at = |m: &FromHost| sent.iter().position(|x| x == m).unwrap();
    let data_at = at(&FromHost::FolderPart { plugin: 1, folder: "/w".into(), part: marks });
    at(&FromHost::FolderPart { plugin: 1, folder: "/w".into(), part: FolderPart::Status("Marks: 1".into()) });
    let status_at = at(&FromHost::Status { plugin: 1, error: false, text: "marked".into() });
    let done_at = at(&FromHost::Done { call: 5, ok: true });
    assert!(data_at < status_at && status_at < done_at, "the plugin's answer arrives before the event is done");
}

#[test]
fn a_plugin_built_for_another_api_version_is_refused() {
    let storage = tempfile::tempdir().unwrap();
    let sent = exchange(&[load(3, "old", storage.path())]);
    let refused =
        sent.iter().any(|m| matches!(m, FromHost::Loaded { plugin: 3, result: Err(e) } if e.contains("built for")));
    assert!(refused, "{sent:?}");
    assert!(!sent.iter().any(|m| matches!(m, FromHost::Contribute { .. })), "nothing of it reaches filemar");
}
