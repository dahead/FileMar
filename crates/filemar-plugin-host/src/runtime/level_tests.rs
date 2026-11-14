//! API 0.9's menus and the offers of a profile through the runtime: menus nest and refuse loops, entries name
//! registered menus, a button may only open a drop-down, a drop-down entry needs its menu, and a profile's
//! commands, takeovers and items reach filemar – items of the wrong kind and takeovers of unknown commands are
//! refused.

use super::tests::{exchange, load};
use super::*;
use crate::protocol::{Contribution, Offers, Takeover as Taken};
use filemar_plugin_api::abi::{FmHostApi, FmPluginApi, FmStatus, MENU_DEPTH_MAX};
use filemar_plugin_api::{
    Button, Command, Error, Host, Menu, MenuBarMenu, MenuEntry, MenuPlace, Plugin, Profile, StatusItem, Takeover,
};
use std::path::Path;

struct Levels;

/// Checks one registration: logs `what` when its outcome is not `want`.
fn expect(host: &Host, what: &str, got: Result<(), Error>, want: Result<(), Error>) {
    if got != want {
        host.error(&format!("{what}: {got:?}"));
    }
}

impl Plugin for Levels {
    fn load(host: Host) -> Result<Self, String> {
        let ok = Ok(());
        let refused = |status| Err(Error(status));
        let h = &host;
        expect(h, "command", h.register_command(&Command { id: "run", title: "Run", ..Command::default() }), ok);
        let menu = |id, parent| Menu { id, title: "M", parent };
        expect(h, "menu", h.register_menu(&menu("m1", "")), ok);
        expect(h, "nested", h.register_menu(&menu("m2", "m1")), ok);
        expect(h, "unknown parent", h.register_menu(&menu("m3", "nope")), refused(FmStatus::NOT_FOUND));
        // m1 named again under m2 would be a loop.
        expect(h, "loop", h.register_menu(&menu("m1", "m2")), refused(FmStatus::INVALID_ARGUMENT));
        let mut parent = "m2".to_owned();
        let mut deep = Ok(());
        for depth in 3..=MENU_DEPTH_MAX + 1 {
            let id = format!("d{depth}");
            deep = h.register_menu(&Menu { id: &id, title: "D", parent: &parent });
            parent = id;
        }
        expect(h, "too deep", deep, refused(FmStatus::INVALID_ARGUMENT));
        let entry = |id, parent| MenuEntry { id, command: "run", parent };
        let bar = MenuPlace::MenuBar(MenuBarMenu::Tools);
        expect(h, "entry in a menu", h.register_menu_entry(&entry("e1", "m2"), MenuPlace::Background), ok);
        expect(h, "entry of the bar", h.register_menu_entry(&entry("e2", "m1"), bar), ok);
        let lost = h.register_menu_entry(&entry("e3", "nope"), MenuPlace::Folders);
        expect(h, "entry in no menu", lost, refused(FmStatus::NOT_FOUND));
        expect(h, "drop-down entry", h.register_menu_entry(&entry("e4", "m1"), MenuPlace::Dropdown), ok);
        let loose = h.register_menu_entry(&entry("e5", ""), MenuPlace::Dropdown);
        expect(h, "drop-down entry without a menu", loose, refused(FmStatus::INVALID_ARGUMENT));
        let only = Button { id: "b1", menu: "m1", label: "B", ..Button::default() };
        expect(h, "drop-down button", h.register_button(&only), ok);
        let nothing = Button { id: "b2", label: "B", ..Button::default() };
        expect(h, "button for nothing", h.register_button(&nothing), refused(FmStatus::INVALID_ARGUMENT));
        expect(h, "status", h.register_status_item(&StatusItem { id: "s1", text: "S", ..StatusItem::default() }), ok);
        let takeovers = [Takeover { command: "Delete", run: "run", title: "Drop" }];
        let profile = Profile {
            id: "p",
            commands: &["Copy"],
            takeovers: &takeovers,
            buttons: &["b1"],
            menu_bar_items: &["e2"],
            background_items: &["e1"],
            status_items: &["s1"],
            counts: true,
            ..Profile::default()
        };
        expect(h, "profile", h.register_profile(&profile), ok);
        let wrong_kind = Profile { id: "q", buttons: &["s1"], ..Profile::default() };
        expect(h, "button that is none", h.register_profile(&wrong_kind), refused(FmStatus::NOT_FOUND));
        let unknown = [Takeover { command: "Delete", run: "nope", title: "" }];
        let unknown = Profile { id: "r", takeovers: &unknown, ..Profile::default() };
        expect(h, "takeover of no command", h.register_profile(&unknown), refused(FmStatus::NOT_FOUND));
        Ok(Levels)
    }
}

unsafe extern "C" fn levels_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Levels>(host) }
}

/// The linked test plugin of this file, by library name.
pub(super) fn linked(path: &Path) -> Option<Module> {
    (path == Path::new("levels")).then(|| Module::linked(levels_init))
}

#[test]
fn menus_nest_and_profiles_carry_what_a_level_offers() {
    let storage = tempfile::tempdir().unwrap();
    let mut spec = load(1, "levels", storage.path());
    if let ToHost::Load(spec) = &mut spec {
        spec.api_minor = filemar_plugin_api::abi::API_MINOR;
    }
    let sent = exchange(&[spec]);
    assert!(sent.contains(&FromHost::Loaded { plugin: 1, result: Ok(()) }), "{sent:?}");
    let errors: Vec<&FromHost> =
        sent.iter().filter(|m| matches!(m, FromHost::Log { level: protocol::LogLevel::Error, .. })).collect();
    assert!(errors.is_empty(), "{errors:?}");
    let contributed = |f: &dyn Fn(&Contribution) -> bool| {
        sent.iter().any(|m| matches!(m, FromHost::Contribute { contribution, .. } if f(contribution)))
    };
    assert!(contributed(&|c| matches!(c, Contribution::Menu(m) if m.id == "m2" && m.parent == "m1")));
    assert!(contributed(&|c| matches!(c, Contribution::MenuItem { id, parent, .. } if id == "e1" && parent == "m2")));
    assert!(contributed(
        &|c| matches!(c, Contribution::MenuBarItem { id, parent, .. } if id == "e2" && parent == "m1")
    ));
    assert!(contributed(&|c| matches!(c, Contribution::Button(b) if b.id == "b1" && b.command.is_empty())));
    let offers = Offers {
        commands: vec!["Copy".into()],
        takeovers: vec![Taken { command: "Delete".into(), run: "run".into(), title: "Drop".into() }],
        buttons: vec!["b1".into()],
        menu_bar_items: vec!["e2".into()],
        background_items: vec!["e1".into()],
        status_items: vec!["s1".into()],
        surfaces: Vec::new(),
    };
    let flags = filemar_plugin_api::abi::PROFILE_COUNTS;
    assert!(contributed(&|c| matches!(c, Contribution::Profile(p) if p.offers == offers && p.flags == flags)));
}
