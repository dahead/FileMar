//! UI contributions, queries and actions through the runtime, with filemar's side played by the test: queries
//! answered while the plugin waits, actions, and the events that answer dialogs, settings and cancelled work.

use super::*;
use crate::protocol::{Action, Contribution, Event, Invocation, ListInfo, LoadSpec, Query, Reply, Theme};
use filemar_plugin_api::abi::{self, FmHostApi, FmPluginApi};
use filemar_plugin_api::{
    Button, Command, Control, ControlKind, Event as SdkEvent, Events, FileOperation, FileTypes, Form, Host, JobShow,
    Level, ListRef, MenuBarMenu, MenuEntry, MenuPlace, NavTarget, OperationOptions, Plugin, StatusItem, Toolbar,
};
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

struct Full {
    host: Host,
}

impl Plugin for Full {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        host.register_command(&Command { id: "run", title: "Run", ..Command::default() }).map_err(e)?;
        host.register_toolbar(&Toolbar { id: "bar", title: "Bar" }).map_err(e)?;
        let button = Button { id: "b", command: "run", toolbar: "bar", label: "Go", ..Button::default() };
        host.register_button(&button).map_err(e)?;
        let orphan = Button { id: "o", command: "run", toolbar: "missing", ..Button::default() };
        if host.register_button(&orphan).is_ok() {
            return Err("a button in an unknown toolbar was accepted".into());
        }
        let menu = MenuEntry { id: "m", command: "run", ..MenuEntry::default() };
        host.register_menu_entry(&menu, MenuPlace::MenuBar(MenuBarMenu::Go)).map_err(e)?;
        let status = StatusItem { id: "s", text: "idle", command: "run", ..StatusItem::default() };
        host.register_status_item(&status).map_err(e)?;
        host.register_preview_provider(&FileTypes { id: "md", extensions: &["MD"] }, false).map_err(e)?;
        let flag = Control { id: "flag", kind: ControlKind::Check, label: "Flag", value: "true", ..Control::default() };
        host.define_setting(&flag).map_err(e)?;
        if host.setting_bool("flag") || host.app_version() != "9.9.9" {
            return Err("the stored setting or the version did not arrive".into());
        }
        host.subscribe(Events::SELECTION | Events::THEME).map_err(e)?;
        Ok(Full { host })
    }

    fn invoke(&mut self, invocation: &filemar_plugin_api::Invocation<'_>) -> Result<(), String> {
        let h = self.host;
        match invocation.command() {
            "query" => {
                let list = h.list(&ListRef::ACTIVE).map_err(|e| e.to_string())?;
                let names: Vec<&str> = list.items.iter().map(|i| i.name.as_str()).collect();
                h.info(&format!("{}:{}:{:?}:{:?}", list.folder, names.join(","), list.selected, list.focused));
                if h.list(&ListRef::second("")).is_ok() {
                    return Err("a failed query answered".into());
                }
                Ok(())
            }
            "act" => {
                h.navigate("/x", NavTarget::NewTab, Some("a")).map_err(|e| e.to_string())?;
                let options = OperationOptions::default();
                let rename = FileOperation::Rename { source: "/x/a", name: "b" };
                h.operation(&rename, &options).map_err(|e| e.to_string())?;
                if h.operation(&FileOperation::Rename { source: "/x/a", name: "c/d" }, &options).is_ok() {
                    return Err("a rename into another folder was accepted".into());
                }
                h.notify(Level::Warning, "T", "N");
                let show = JobShow { cancellable: true, status_bar: false };
                let work = h.job_start("Work", show).map_err(|e| e.to_string())?;
                h.job_progress(work, Some(0.5), 0, 0, "half").map_err(|e| e.to_string())?;
                h.show_form(&Form { title: "Q", text: "?", buttons: &["Yes", "No"], ..Form::default() })
                    .map_err(|e| e.to_string())?;
                h.set_status_item("s", "busy", "").map_err(|e| e.to_string())?;
                h.set_setting("flag", "true").map_err(|e| e.to_string())?;
                h.info(&format!("flag={}", h.setting_bool("flag")));
                Ok(())
            }
            other => Err(format!("unknown {other}")),
        }
    }

    fn event(&mut self, event: &SdkEvent<'_>) {
        let h = self.host;
        match event {
            SdkEvent::Selection { paths, .. } => h.info(&format!("selection {}", paths.join(","))),
            SdkEvent::Theme => h.info(&format!("dark {}", h.theme().map(|t| t.dark).unwrap_or(9))),
            SdkEvent::Setting { id, value } => h.info(&format!("setting {id}={value}")),
            SdkEvent::Dialog { button, .. } => h.info(&format!("dialog {button:?}")),
            SdkEvent::JobCancelled { .. } => h.info("cancelled"),
            _ => {}
        }
    }
}

unsafe extern "C" fn full_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Full>(host) }
}

pub(super) fn linked(path: &Path) -> Option<Module> {
    (path == Path::new("full")).then(|| Module::linked(full_init))
}

/// [`serve`] on a thread of its own, fed and read by the test.
pub(super) struct Live {
    input: Sender<Vec<u8>>,
    out: Receiver<FromHost>,
}

/// Blocks until the test sends more bytes; the end of the channel is the end of the stream.
struct ChannelReader {
    rx: Receiver<Vec<u8>>,
    buf: Vec<u8>,
    at: usize,
}

impl Read for ChannelReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at == self.buf.len() {
            match self.rx.recv() {
                Ok(bytes) => (self.buf, self.at) = (bytes, 0),
                Err(_) => return Ok(0),
            }
        }
        let n = out.len().min(self.buf.len() - self.at);
        out[..n].copy_from_slice(&self.buf[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

impl Live {
    pub(super) fn start() -> Live {
        let (input, rx) = channel();
        let (out, out_rx) = channel();
        std::thread::spawn(move || {
            serve(ChannelReader { rx, buf: Vec::new(), at: 0 }, out, super::tests::test_loader())
        });
        Live { input, out: out_rx }
    }

    pub(super) fn send(&self, message: &ToHost) {
        let mut wire = Vec::new();
        protocol::write_frame(&mut wire, message, &mut Vec::new()).unwrap();
        self.input.send(wire).unwrap();
    }

    /// Messages until `last` matches it (included).
    pub(super) fn until(&self, last: impl Fn(&FromHost) -> bool) -> Vec<FromHost> {
        let mut seen = Vec::new();
        loop {
            match self.out.recv_timeout(Duration::from_secs(5)) {
                Ok(m) => {
                    let done = last(&m);
                    seen.push(m);
                    if done {
                        return seen;
                    }
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => panic!("stuck after {seen:?}"),
            }
        }
    }

    fn call(&self, call: u64, command: &str) -> Vec<FromHost> {
        let invocation = Invocation { command: command.into(), ..Invocation::default() };
        self.send(&ToHost::Invoke { call, plugin: 1, invocation });
        self.until(|m| matches!(m, FromHost::Done { call: c, .. } if *c == call))
    }
}

pub(super) fn logs(messages: &[FromHost]) -> Vec<&str> {
    messages
        .iter()
        .filter_map(|m| if let FromHost::Log { text, .. } = m { Some(text.as_str()) } else { None })
        .collect()
}

pub(super) fn actions(messages: &[FromHost]) -> Vec<&Action> {
    messages.iter().filter_map(|m| if let FromHost::Act { action, .. } = m { Some(action) } else { None }).collect()
}

fn start(live: &Live, storage: &Path) -> Vec<FromHost> {
    live.send(&ToHost::Load(LoadSpec { plugin: 1, ..load_spec(storage) }));
    live.until(|m| matches!(m, FromHost::Loaded { .. }))
}

fn load_spec(storage: &Path) -> LoadSpec {
    let ToHost::Load(spec) = super::tests::load(1, "full", storage) else { unreachable!() };
    spec
}

#[test]
fn ui_contributions_and_settings_arrive() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    let sent = start(&live, storage.path());
    assert!(sent.contains(&FromHost::Loaded { plugin: 1, result: Ok(()) }), "{sent:?}");
    let ids: Vec<&str> = sent
        .iter()
        .filter_map(|m| if let FromHost::Contribute { contribution, .. } = m { Some(contribution.id()) } else { None })
        .collect();
    assert_eq!(ids, ["run", "bar", "b", "m", "s", "md", "flag"]);
    let preview = sent.iter().find_map(|m| match m {
        FromHost::Contribute { contribution: Contribution::Provider(p), .. } => Some(p),
        _ => None,
    });
    assert_eq!(preview.map(|p| p.extensions.clone()), Some(vec!["md".to_owned()]), "extensions are lowercase");
}

#[test]
fn queries_wait_for_filemars_reply() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, storage.path());
    let invocation = Invocation { command: "query".into(), ..Invocation::default() };
    live.send(&ToHost::Invoke { call: 3, plugin: 1, invocation });
    let mut seen = Vec::new();
    for which in [abi::PANE_ACTIVE, abi::PANE_SECOND] {
        let asked = live.until(|m| matches!(m, FromHost::Query { .. }));
        seen.extend(asked.iter().cloned());
        let Some(FromHost::Query { query, request, .. }) = asked.last() else { unreachable!() };
        assert_eq!(request, &Query::List(crate::protocol::ListRef { pane: which, ..Default::default() }));
        let reply = if which == abi::PANE_ACTIVE {
            let items = ["a", "b"].map(|n| crate::protocol::Item { name: n.into(), ..Default::default() }).to_vec();
            Reply::List(ListInfo {
                folder: "/w".into(),
                items,
                selected: vec![1],
                focused: Some(1),
                ..Default::default()
            })
        } else {
            Reply::NOT_FOUND
        };
        live.send(&ToHost::Reply { query: *query, reply });
    }
    let done = live.until(|m| matches!(m, FromHost::Done { call: 3, .. }));
    seen.extend(done.iter().cloned());
    assert_eq!(logs(&seen), ["/w:a,b:[1]:Some(1)"]);
    assert!(done.contains(&FromHost::Done { call: 3, ok: true }));
}

#[test]
fn actions_are_sent_and_answers_come_back_as_events() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, storage.path());
    let sent = live.call(4, "act");
    assert!(sent.contains(&FromHost::Done { call: 4, ok: true }), "{sent:?}");
    let acts = actions(&sent);
    assert!(
        matches!(acts[0], Action::Navigate { path, target: abi::NAV_NEW_TAB, select } if path == "/x" && select == "a")
    );
    let renamed =
        |op: &crate::protocol::FileOperation| op.kind == crate::protocol::kinds::OP_RENAME_MANY && op.targets == ["b"];
    assert!(matches!(acts[1], Action::FileOperation(op) if renamed(op)), "{:?}", acts[1]);
    assert!(matches!(acts[2], Action::Notify { level: abi::LOG_WARN, .. }));
    let Action::ProgressStart { id: progress, flags: crate::protocol::kinds::PROGRESS_CANCELLABLE, .. } = acts[3]
    else {
        panic!("{:?}", acts[3])
    };
    assert!(matches!(acts[4], Action::ProgressUpdate { fraction, .. } if (*fraction - 0.5).abs() < 1e-6));
    let Action::Dialog { id: dialog, dialog: d } = acts[5] else { panic!("{:?}", acts[5]) };
    assert_eq!(d.buttons, ["Yes", "No"]);
    assert!(matches!(acts[6], Action::StatusItem { text, .. } if text == "busy"));
    assert!(matches!(acts[7], Action::SetSetting { id, value } if id == "flag" && value == "true"));
    assert_eq!(logs(&sent), ["flag=true"]);

    let events = [
        Event::Dialog { id: *dialog, button: 0, values: Vec::new() },
        Event::JobCancelled(*progress),
        Event::Setting { id: "flag".into(), value: "false".into() },
        Event::Theme(Theme { dark: true, ..Theme::default() }),
        Event::Selection {
            window: "w".into(),
            tab: 1,
            pane: abi::PANE_TAB,
            folder: "/x".into(),
            count: 1,
            paths: vec!["/x/a".into()],
            focused: String::new(),
        },
        Event::Folder { folder: "/x".into(), reason: abi::FOLDER_SHOWN, names: Vec::new() },
    ];
    for (call, event) in (10..).zip(events) {
        live.send(&ToHost::Event { call, plugin: 1, event });
    }
    let answered = live.until(|m| matches!(m, FromHost::Done { call: 15, .. }));
    let expected = ["dialog Some(0)", "cancelled", "setting flag=false", "dark 1", "selection /x/a"];
    assert_eq!(logs(&answered), expected, "folder events were not subscribed to");
}
