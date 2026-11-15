use super::journal::LOG_LINES;
use super::*;
use filemar_plugin_host::client::{Contribution, HostEvent, LogLevel};
use std::collections::BTreeMap;

/// The plugin API version of this filemar, as a manifest names it.
fn api() -> String {
    format!("{}.{}", filemar_plugin_api::abi::API_MAJOR, filemar_plugin_api::abi::API_MINOR)
}

fn off(entries: &[(&str, PluginOff)]) -> Settings {
    let plugins_off = entries.iter().map(|(id, why)| ((*id).to_owned(), *why)).collect::<BTreeMap<_, _>>();
    Settings { plugins_off, ..Settings::default() }
}
use bundled::Source;
use filemar_plugin_host::manifest::Manifest;

fn manifest(id: &str, api: &str) -> Manifest {
    Manifest::parse(&format!(
        "id = \"{id}\"\nname = \"Name {id}\"\nversion = \"1.0\"\napi = \"{api}\"\nlibrary = \"{id}\"\n\
         platforms = [\"linux\", \"windows\"]\n"
    ))
    .expect("valid manifest")
}

fn plugins(ids: &[&str]) -> Plugins {
    let mut p = Plugins::new(Path::new("/config"));
    let scanned =
        ids.iter().map(|id| Installed { dir: PathBuf::from(format!("/p/{id}")), manifest: Ok(manifest(id, &api())) });
    p.set_scan(bundled::Scan::added(scanned.collect()), &Settings::default());
    p
}

fn command(id: &str) -> Contribution {
    Contribution::Command { id: id.into(), title: id.into(), description: String::new(), shortcut: String::new() }
}

#[test]
fn off_and_incompatible_plugins_do_not_load() {
    let mut p = Plugins::new(Path::new("/config"));
    let scanned = vec![
        Installed { dir: "/p/a".into(), manifest: Ok(manifest("a", &api())) },
        Installed { dir: "/p/b".into(), manifest: Ok(manifest("b", &api())) },
        Installed { dir: "/p/c".into(), manifest: Ok(manifest("c", "9.0")) },
    ];
    p.set_scan(bundled::Scan::added(scanned), &off(&[("b", PluginOff::User)]));
    let states: Vec<&State> = p.installed.iter().map(|p| &p.state).collect();
    assert!(matches!(states[..], [State::Loading, State::Off(PluginOff::User), State::Incompatible(_)]));
}

#[test]
fn plugins_that_come_with_filemar_run_only_when_turned_on() {
    let installed = |id: &str| Installed { dir: PathBuf::from(format!("/p/{id}")), manifest: Ok(manifest(id, &api())) };
    let scan = |bundled_on| bundled::Scan {
        plugins: vec![
            (installed("a"), Source::Added),
            (installed("b"), Source::Bundled),
            (installed("c"), Source::Update),
            (installed("d"), Source::Bundled),
        ],
        bundled_on,
    };
    let states = |p: &Plugins| p.installed.iter().map(|p| p.state.clone()).collect::<Vec<_>>();
    let (on, user_off) = (State::Loading, State::Off(PluginOff::User));
    let mut p = Plugins::new(Path::new("/config"));
    let settings = Settings { plugins_on: ["d".to_owned()].into(), ..off(&[("a", PluginOff::User)]) };
    p.set_scan(scan(false), &settings);
    assert_eq!(states(&p), [user_off.clone(), user_off.clone(), on.clone(), on.clone()]);
    // An update of an off plugin that comes with filemar stays off.
    let mut settings = settings;
    assert!(p.keep_off("b", &mut settings) && !p.keep_off("d", &mut settings));
    assert_eq!(settings.plugins_off.get("b"), Some(&PluginOff::User));
    // The setup turned them on: only the user's own choice keeps one off.
    let settings = off(&[("d", PluginOff::User)]);
    p.set_scan(scan(true), &settings);
    assert_eq!(states(&p), [on.clone(), on.clone(), on, user_off]);
    assert!(p.ships("c") && !p.ships("a"));
    assert_eq!(p.install_target("b"), Path::new("/config/plugins/b"));
    assert_eq!(p.install_target("c"), Path::new("/p/c"));
}

#[test]
fn a_disabled_plugin_loses_its_commands_and_is_reported() {
    let mut p = plugins(&["a", "b"]);
    p.apply(HostEvent::Contributed { plugin: "a".into(), contribution: command("x") });
    p.apply(HostEvent::Contributed { plugin: "b".into(), contribution: command("y") });
    let notice = p.apply(HostEvent::Disabled { plugin: "a".into(), cause: LossCause::Crash });
    assert_eq!(notice, Some(Notice::Disabled { id: "a".into(), name: "Name a".into(), cause: LossCause::Crash }));
    assert_eq!(p.contributions.commands().iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["plugin.b.y"]);
    assert_eq!(p.installed[0].state, State::Off(PluginOff::Crashed));
}

#[test]
fn a_plugin_that_does_not_respond_is_listed_until_it_answers_or_stops() {
    let mut p = plugins(&["a", "b"]);
    let silent = |plugin: Option<&str>| HostEvent::NotResponding { plugin: plugin.map(str::to_owned) };
    assert_eq!(p.apply(silent(Some("a"))), Some(Notice::Repaint));
    p.apply(silent(Some("a")));
    p.apply(silent(None));
    assert_eq!(p.silent, [Some("a".to_owned()), None]);
    p.apply(HostEvent::Responding { plugin: None });
    assert_eq!(p.silent, [Some("a".to_owned())]);
    // The user waits on: the bar goes until the host asks again.
    p.answer_silent(Some("a"), true);
    assert!(p.silent.is_empty());
    p.apply(silent(Some("a")));
    p.apply(silent(Some("b")));
    p.apply(HostEvent::Disabled { plugin: "a".into(), cause: LossCause::Hang });
    assert_eq!(p.silent, [Some("b".to_owned())]);
    p.apply(HostEvent::HostLost { cause: LossCause::Hang, plugins: vec!["b".into()] });
    assert!(p.silent.is_empty());
}

#[test]
fn losing_a_host_process_clears_the_contributions_of_its_plugins_only() {
    let mut p = plugins(&["a", "b"]);
    for id in ["a", "b"] {
        p.apply(HostEvent::Loaded { plugin: id.into() });
        p.apply(HostEvent::Contributed { plugin: id.into(), contribution: command(id) });
    }
    let lost = HostEvent::HostLost { cause: LossCause::Hang, plugins: vec!["a".into()] };
    assert_eq!(p.apply(lost), Some(Notice::Repaint));
    assert_eq!(p.contributions.commands().len(), 1);
    assert_eq!((&p.installed[0].state, &p.installed[1].state), (&State::Loading, &State::Running));
}

#[test]
fn a_stopped_host_process_turns_off_its_plugins_only() {
    let mut p = plugins(&["a", "b"]);
    for id in ["a", "b"] {
        p.apply(HostEvent::Loaded { plugin: id.into() });
    }
    p.apply(HostEvent::Stopped { reason: "gone".into(), plugins: vec!["b".into()] });
    assert_eq!((&p.installed[0].state, &p.installed[1].state), (&State::Running, &State::Stopped("gone".into())));
}

#[test]
fn a_disabled_plugin_leaves_no_columns_marks_or_folder_data() {
    use filemar_plugin_host::client::{Column, FolderData, Mark};
    let mut p = plugins(&["git"]);
    let column =
        Column { id: "state".into(), title: "Git".into(), description: String::new(), width: 0, align: 1, flags: 0 };
    let mark = Mark {
        id: "m".into(),
        column: "state".into(),
        text: "M".into(),
        label: "Modified".into(),
        color: 0xFFD2_9922,
        color_dark: 0,
        flags: 0,
        ..Mark::default()
    };
    for contribution in [Contribution::Column(column), Contribution::Mark(mark)] {
        assert_eq!(p.apply(HostEvent::Contributed { plugin: "git".into(), contribution }), Some(Notice::Repaint));
    }
    p.apply(HostEvent::Subscribed { plugin: "git".into(), events: filemar_plugin_api::abi::EVENT_FOLDER });
    let marks = vec![("a.rs".into(), "m".into())];
    let data = FolderData { folder: "/w".into(), marks, status: "Git: main".into(), cells: Vec::new() };
    p.apply(HostEvent::FolderData { plugin: "git".into(), data });
    let marks = p.folders.get(Path::new("/w")).expect("folder data");
    assert_eq!(marks.marks("git", "state", "a.rs").next().map(|m| m.label.as_ref()), Some("Modified"));
    assert_eq!(p.view.subscribers(filemar_plugin_api::abi::EVENT_FOLDER).collect::<Vec<_>>(), ["git"]);
    p.apply(HostEvent::Disabled { plugin: "git".into(), cause: LossCause::Crash });
    assert!(p.view.columns().is_empty() && p.view.mark("git", "m").is_none());
    assert!(p.folders.get(Path::new("/w")).is_none());
    assert_eq!(p.view.subscribers(filemar_plugin_api::abi::EVENT_FOLDER).count(), 0);
}

#[test]
fn a_status_message_goes_to_the_status_bar() {
    let mut p = plugins(&["a"]);
    let notice = p.apply(HostEvent::Status { plugin: "a".into(), error: false, text: "Started mpv".into() });
    assert_eq!(notice, Some(Notice::Status { text: "Started mpv".into(), error: false }));
}

#[test]
fn a_failed_call_names_the_error_logged_during_it() {
    let mut p = plugins(&["a"]);
    p.apply(HostEvent::Log { plugin: "a".into(), level: LogLevel::Error, text: "old".into() });
    p.call_started(7, "w1", "a", "Tag");
    p.call_started(8, "w1", "a", "Tag");
    let failed = |p: &mut Plugins, call| match p.apply(HostEvent::CallDone { call, ok: false }) {
        Some(Notice::CallFailed { text, .. }) => text,
        other => panic!("{other:?}"),
    };
    assert_eq!(failed(&mut p, 7), "“Tag” failed.");
    p.apply(HostEvent::Log { plugin: "a".into(), level: LogLevel::Error, text: "no tags here".into() });
    assert_eq!(failed(&mut p, 8), "“Tag” failed: no tags here");
}

#[test]
fn the_log_keeps_the_newest_lines() {
    let mut p = plugins(&["a"]);
    for i in 0..LOG_LINES + 5 {
        p.apply(HostEvent::Log { plugin: "a".into(), level: LogLevel::Info, text: i.to_string() });
    }
    let log = p.log("a");
    let lines: Vec<&str> = log.iter().map(|l| l.text.as_str()).collect();
    assert_eq!((lines.len(), lines[0]), (LOG_LINES, "5"));
}

#[test]
fn idle_without_a_queued_change_does_nothing() {
    let mut p = plugins(&["a"]);
    assert_eq!(p.apply(HostEvent::Idle), None);
    assert!(!p.changes.holds_host());
}

#[test]
fn a_new_scan_forgets_installed_updates() {
    use filemar_core::update::Version;
    use filemar_core::update::plugin::{PluginPackage, PluginRelease};
    use updates::UpdateState;
    let release = |v: &str| {
        let version = Version::parse(v).unwrap();
        UpdateState::Available(PluginRelease { version, notes: String::new(), package: PluginPackage::default() })
    };
    let mut p = plugins(&["a", "b"]);
    p.updates.insert("a".into(), release("1.0"));
    p.updates.insert("b".into(), release("2.0"));
    p.updates.insert("gone".into(), UpdateState::UpToDate);
    p.set_scan(
        bundled::Scan::added(vec![
            Installed { dir: "/p/a".into(), manifest: Ok(manifest("a", &api())) },
            Installed { dir: "/p/b".into(), manifest: Ok(manifest("b", &api())) },
        ]),
        &Settings::default(),
    );
    let mut left: Vec<&String> = p.updates.keys().collect();
    left.sort();
    assert_eq!(left, ["b"]);
}

#[test]
fn ui_contributions_settings_and_progress_go_with_their_plugin() {
    use filemar_plugin_host::client::{Action, Button, Setting};
    let mut p = plugins(&["a"]);
    p.apply(HostEvent::Contributed { plugin: "a".into(), contribution: command("run") });
    let button = Button { id: "b".into(), command: "run".into(), ..Button::default() };
    let notice = p.apply(HostEvent::Contributed { plugin: "a".into(), contribution: Contribution::Button(button) });
    assert_eq!(notice, Some(Notice::Repaint));
    let setting = Setting { id: "s".into(), default: "x".into(), ..Setting::default() };
    p.apply(HostEvent::Contributed { plugin: "a".into(), contribution: Contribution::Setting(setting) });
    assert_eq!(p.ui.command_bar().count(), 1);
    assert!(p.settings.has("a"));
    p.notes.start("a", 1, "Work".into(), false, false);
    let action = Action::Refresh(String::new());
    let notice = p.apply(HostEvent::Action { plugin: "a".into(), action: action.clone() });
    assert_eq!(notice, Some(Notice::Action { plugin: "a".into(), action }));
    p.apply(HostEvent::Disabled { plugin: "a".into(), cause: LossCause::Hang });
    assert!(p.ui.command_bar().next().is_none() && !p.settings.has("a") && p.notes.progress.is_empty());
}

#[test]
fn large_folder_data_no_list_shows_is_dropped() {
    use filemar_plugin_host::client::{Cell, FolderData};
    let mut p = plugins(&["a"]);
    let data = |folder: &str, n: usize| {
        let cell = |i: usize| Cell { name: format!("f{i}"), column: "c".into(), text: "X".into() };
        FolderData {
            folder: folder.into(),
            marks: Vec::new(),
            status: String::new(),
            cells: (0..n).map(cell).collect(),
        }
    };
    p.apply(HostEvent::FolderData { plugin: "a".into(), data: data("/shown", 30_000) });
    let shown = p.folders.get(Path::new("/shown")).expect("set");
    p.apply(HostEvent::FolderData { plugin: "a".into(), data: data("/big", 30_000) });
    p.apply(HostEvent::FolderData { plugin: "a".into(), data: data("/small", 10) });
    assert!(p.folders.get(Path::new("/big")).is_some(), "just set: a list may not have taken it yet");
    p.folders.age(std::time::Duration::from_secs(3));
    p.apply(HostEvent::FolderData { plugin: "a".into(), data: data("/small", 10) });
    assert!(p.folders.get(Path::new("/big")).is_none(), "no list holds it and it is large");
    assert!(p.folders.get(Path::new("/small")).is_some());
    assert!(p.folders.get(Path::new("/shown")).is_some(), "a list holds it");
    let same = |a: &std::sync::Arc<_>, b: &std::sync::Arc<_>| std::sync::Arc::ptr_eq(a, b);
    assert!(same(&shown, &p.folders.get(Path::new("/shown")).unwrap()));
}

#[test]
fn logs_calls_queries_and_actions_leave_the_shared_state_alone() {
    // `take_quiet` takes `&self`: the pump hands these events over without changing the shared state.
    let p: &Plugins = &plugins(&["a"]);
    let mut logged = false;
    let log = HostEvent::Log { plugin: "a".into(), level: LogLevel::Error, text: "oops".into() };
    assert!(matches!(p.take_quiet(log, &mut logged), Taken::Quiet(None)));
    assert!(logged && p.log("a").back().is_some_and(|l| l.text == "oops"));
    p.call_started(3, "w1", "a", "Tag");
    let done = p.take_quiet(HostEvent::CallDone { call: 3, ok: false }, &mut logged);
    assert!(matches!(done, Taken::Quiet(Some(Notice::CallFailed { .. }))));
    let action = filemar_plugin_host::client::Action::ProgressEnd(1);
    let act = HostEvent::Action { plugin: "a".into(), action: action.clone() };
    let taken = p.take_quiet(act, &mut logged);
    assert!(matches!(taken, Taken::Quiet(Some(Notice::Action { action: a, .. })) if a == action));
    let data = HostEvent::FolderCleared { plugin: "a".into(), folder: "/x".into() };
    assert!(matches!(p.take_quiet(data, &mut logged), Taken::Loud(_)));
}
