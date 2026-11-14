//! API 0.9's surfaces through the runtime: node and widget surfaces reach filemar with their content checked, what
//! a surface cannot hold is refused, a profile names only surfaces for the plugin's roots, the plugin's values,
//! states and errors go to filemar, and the surface events reach the plugin.

use super::api_tests::{Live, actions, logs};
use super::*;
use crate::protocol::{Action, Contribution, Event, Invocation, LoadSpec, SurfaceContent};
use filemar_plugin_api::abi::{self, FmHostApi, FmPluginApi, FmStatus};
use filemar_plugin_api::{
    Address, Control, ControlKind, Error, Event as SdkEvent, Host, NodeLayout, NodeSurface, NodeType, Plugin, Profile,
    Root, Surface, SurfaceContent as Content, SurfacePlace, SurfaceTargets,
};
use std::path::Path;

struct Surfaces {
    host: Host,
}

const CHOICES: &[(&str, &str)] = &[("a", "A"), ("b", "B")];

/// The controls of the widget surface `query`.
fn query_controls() -> Vec<Control<'static>> {
    let control = |id, kind, label| Control { id, kind, label, ..Control::default() };
    vec![
        control("sql", ControlKind::Editor, "Query"),
        control("mode", ControlKind::Choice(CHOICES), "Mode"),
        Control { required: true, ..control("limit", ControlKind::Number { range: Some((1.0, 100.0)) }, "Limit") },
        control("run", ControlKind::Button, "Run"),
    ]
}

/// Checks one registration: logs `what` when its outcome is not `want`.
fn expect(host: &Host, what: &str, got: Result<(), Error>, want: Result<(), Error>) {
    if got != want {
        host.error(&format!("{what}: {got:?}"));
    }
}

impl Plugin for Surfaces {
    fn load(host: Host) -> Result<Self, String> {
        let (h, ok) = (&host, Ok(()));
        let refused = |status| Err(Error(status));
        let folder = NodeType { id: "folder", label: "Folder", container: true, ..NodeType::default() };
        expect(h, "type", h.register_node_type(&folder), ok);
        expect(h, "profile", h.register_profile(&Profile { id: "plain", ..Profile::default() }), ok);
        let root = Root {
            id: "r",
            title: "R",
            scheme: "surf",
            separator: "/",
            node_type: "folder",
            profile: "plain",
            ..Root::default()
        };
        expect(h, "root", h.register_root(&root), ok);
        let both = SurfaceTargets { folders: true, roots: true };
        let nodes = |profile| NodeSurface { node: Address::root("r"), profile, layout: NodeLayout::Tree };
        let surface = |id, place, content| Surface { id, title: "S", icon: "", place, content, targets: both };
        let tree = surface("tree", SurfacePlace::NavigationPane, Content::Nodes(nodes("plain")));
        expect(h, "node surface", h.register_surface(&tree), ok);
        let controls = query_controls();
        let query = surface("query", SurfacePlace::View, Content::Widgets(&controls));
        expect(h, "widget surface", h.register_surface(&query), ok);
        expect(h, "replaced", h.register_surface(&query), ok);
        let lost = surface("lost", SurfacePlace::PreviewPane, Content::Nodes(nodes("nope")));
        expect(h, "unknown profile", h.register_surface(&lost), refused(FmStatus::NOT_FOUND));
        let nowhere = Surface {
            targets: SurfaceTargets::default(),
            ..surface("nowhere", SurfacePlace::View, Content::Widgets(&[]))
        };
        expect(h, "no targets", h.register_surface(&nowhere), refused(FmStatus::INVALID_ARGUMENT));
        let unnamed = [Control { kind: ControlKind::Button, label: "Go", ..Control::default() }];
        let unnamed = surface("unnamed", SurfacePlace::View, Content::Widgets(&unnamed));
        expect(h, "button without an id", h.register_surface(&unnamed), refused(FmStatus::INVALID_ARGUMENT));
        let folders_only = Surface {
            targets: SurfaceTargets { folders: true, roots: false },
            ..surface("folders", SurfacePlace::PreviewPane, Content::Widgets(&[]))
        };
        expect(h, "folders only", h.register_surface(&folders_only), ok);
        let named = Profile { id: "levels", surfaces: &["tree", "query"], ..Profile::default() };
        expect(h, "profile with surfaces", h.register_profile(&named), ok);
        let wrong = Profile { id: "wrong", surfaces: &["folders"], ..Profile::default() };
        expect(h, "surface not for roots", h.register_profile(&wrong), refused(FmStatus::NOT_FOUND));
        Ok(Surfaces { host })
    }

    fn invoke(&mut self, invocation: &filemar_plugin_api::Invocation<'_>) -> Result<(), String> {
        let h = self.host;
        let results = [
            h.surface_set_value("query", "sql", "select 1"),
            h.surface_set_value("query", "mode", "b"),
            h.surface_set_enabled("query", "run", false),
            h.surface_set_error("query", "limit", "Too many"),
            // Refused: a value the drop-down does not offer, a button's value, no such control or surface.
            h.surface_set_value("query", "mode", "c"),
            h.surface_set_value("query", "run", "x"),
            h.surface_set_error("query", "nope", "x"),
            h.surface_set_value("tree", "sql", "x"),
        ];
        match invocation.command() {
            "set" => h.info(&format!("{:?}", results.map(|r| r.err().map(|e| e.0)))),
            other => return Err(format!("unknown {other}")),
        }
        Ok(())
    }

    fn event(&mut self, event: &SdkEvent<'_>) {
        let h = self.host;
        match event {
            SdkEvent::SurfaceShown { surface, window, folder } => h.info(&format!("shown {surface} {window} {folder}")),
            SdkEvent::SurfaceHidden { surface } => h.info(&format!("hidden {surface}")),
            SdkEvent::SurfaceChanged { surface, control, value, .. } => {
                let error = if value.contains(' ') { "No spaces" } else { "" };
                let _ = h.surface_set_error(surface, control, error);
            }
            SdkEvent::SurfaceButton { surface, button, window, .. } => {
                h.info(&format!("{surface} {button} {window} sql={}", event.value("sql").unwrap_or("-")));
            }
            SdkEvent::SurfaceSelection { surface, paths, focused, .. } => {
                h.info(&format!("{surface} {} {focused:?}", paths.len()));
            }
            _ => {}
        }
    }
}

unsafe extern "C" fn surfaces_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Surfaces>(host) }
}

/// The linked test plugins of this file, by library name: "surfaces", and "surfaces-0.8" built (it says) for 0.8.
pub(super) fn linked(path: &Path) -> Option<Module> {
    match path.to_str()? {
        "surfaces" => Some(Module::linked(surfaces_init)),
        "surfaces-0.8" => Some(Module::linked_as(surfaces_init, 8)),
        _ => None,
    }
}

fn start(live: &Live, library: &str, storage: &Path) -> Vec<FromHost> {
    let ToHost::Load(spec) = super::tests::load(1, library, storage) else { unreachable!() };
    live.send(&ToHost::Load(LoadSpec { plugin: 1, api_minor: abi::API_MINOR, ..spec }));
    let loaded = live.until(|m| matches!(m, FromHost::Loaded { .. }));
    assert!(loaded.contains(&FromHost::Loaded { plugin: 1, result: Ok(()) }), "{loaded:?}");
    loaded
}

fn surfaces(sent: &[FromHost]) -> Vec<&crate::protocol::Surface> {
    sent.iter()
        .filter_map(|m| match m {
            FromHost::Contribute { contribution: Contribution::Surface(s), .. } => Some(s),
            _ => None,
        })
        .collect()
}

#[test]
fn surfaces_reach_filemar_with_their_content_checked() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    let sent = start(&live, "surfaces", storage.path());
    let errors: Vec<&FromHost> =
        sent.iter().filter(|m| matches!(m, FromHost::Log { level: protocol::LogLevel::Error, .. })).collect();
    assert!(errors.is_empty(), "{errors:?}");
    let shown = surfaces(&sent);
    let ids: Vec<&str> = shown.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["tree", "query", "query", "folders"]);
    let SurfaceContent::Nodes { node, profile, tree } = &shown[0].content else { panic!("{:?}", shown[0]) };
    assert_eq!(
        (node.as_str(), profile.as_str(), *tree),
        (filemar_core::chain::path::<&str>("surfaces", "r", &[]).as_str(), "plain", true)
    );
    assert_eq!((shown[0].place, shown[0].targets), (abi::SURFACE_NAVIGATION_PANE, abi::SURFACE_TARGETS_ALL));
    let SurfaceContent::Widgets(controls) = &shown[1].content else { panic!("{:?}", shown[1]) };
    let kinds: Vec<u32> = controls.iter().map(|c| c.kind).collect();
    assert_eq!(kinds, [abi::CONTROL_EDITOR, abi::CONTROL_CHOICE, abi::CONTROL_NUMBER, abi::CONTROL_BUTTON]);
    assert!(controls[0].live && controls[2].live && !controls[3].live, "every control with a value is live");
    let profile = sent.iter().find_map(|m| match m {
        FromHost::Contribute { contribution: Contribution::Profile(p), .. } if p.id == "levels" => Some(p),
        _ => None,
    });
    assert_eq!(profile.map(|p| p.offers.surfaces.clone()), Some(vec!["tree".to_owned(), "query".to_owned()]));
}

#[test]
fn a_plugin_of_0_8_has_no_surfaces() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    let sent = start(&live, "surfaces-0.8", storage.path());
    assert!(surfaces(&sent).is_empty(), "{sent:?}");
}

#[test]
fn values_states_and_errors_go_to_filemar_and_surface_events_reach_the_plugin() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, "surfaces", storage.path());
    live.send(&ToHost::Invoke {
        call: 2,
        plugin: 1,
        invocation: Invocation { command: "set".into(), ..Invocation::default() },
    });
    let sent = live.until(|m| matches!(m, FromHost::Done { call: 2, .. }));
    let (invalid, missing) = (Some(FmStatus::INVALID_ARGUMENT), Some(FmStatus::NOT_FOUND));
    assert_eq!(logs(&sent), [format!("{:?}", [None, None, None, None, invalid, invalid, missing, missing])]);
    let acts = actions(&sent);
    assert!(
        matches!(&acts[0], Action::SurfaceValue { surface, control, value } if surface == "query" && control == "sql" && &**value == "select 1")
    );
    assert!(matches!(&acts[2], Action::SurfaceEnabled { control, enabled: false, .. } if control == "run"));
    assert!(matches!(&acts[3], Action::SurfaceError { control, text, .. } if control == "limit" && text == "Too many"));
    assert_eq!(acts.len(), 4);

    let events = [
        Event::SurfaceShown { surface: "query".into(), window: "w1".into(), folder: "/tmp".into() },
        Event::SurfaceButton {
            surface: "query".into(),
            window: "w1".into(),
            button: "run".into(),
            values: vec![("sql".to_owned(), "select 2".into())],
        },
        Event::SurfaceSelection {
            surface: "tree".into(),
            window: "w1".into(),
            paths: vec!["x".into()],
            focused: "x".into(),
        },
        Event::SurfaceHidden { surface: "query".into() },
        Event::SurfaceChanged {
            surface: "query".into(),
            window: "w1".into(),
            control: "sql".into(),
            value: "a b".into(),
        },
    ];
    let mut seen = Vec::new();
    for (i, event) in events.into_iter().enumerate() {
        let call = 10 + i as u64;
        live.send(&ToHost::Event { call, plugin: 1, event });
        seen.extend(live.until(|m| matches!(m, FromHost::Done { call: c, .. } if *c == call)));
    }
    assert_eq!(logs(&seen), ["shown query w1 /tmp", "query run w1 sql=select 2", "tree 1 Some(\"x\")", "hidden query"]);
    let errors = actions(&seen);
    assert!(
        matches!(errors.as_slice(), [Action::SurfaceError { control, text, .. }] if control == "sql" && text == "No spaces")
    );
}
