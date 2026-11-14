//! API 0.9 through the runtime: forms reach filemar with their fields checked, malformed forms are refused, a
//! plugin of an older minor cannot show one, the answer's values reach the plugin, and a live field's changes reach
//! it and its verdict goes back to filemar.

use super::api_tests::{Live, actions, logs};
use super::*;
use crate::protocol::{Action, Event, Invocation, LoadSpec};
use filemar_plugin_api::abi::{self, FmHostApi, FmPluginApi};
use filemar_plugin_api::{Control, ControlKind, DialogId, DialogState, Event as SdkEvent, Form, Host, Plugin};
use std::path::Path;

struct Forms {
    host: Host,
}

const CHOICES: &[(&str, &str)] = &[("sftp", "SFTP"), ("ftp", "FTP")];

/// A form with every kind of field.
fn full_form() -> Vec<Control<'static>> {
    let field = |id, kind, label| Control { id, kind, label, ..Control::default() };
    vec![
        Control {
            required: true,
            live: true,
            placeholder: "example.com",
            hint: "The server",
            ..field("host", ControlKind::Text, "Host")
        },
        field("password", ControlKind::Password, "Password"),
        field("notes", ControlKind::Multiline, "Notes"),
        Control { value: "22", ..field("port", ControlKind::Number { range: Some((1.0, 65535.0)) }, "Port") },
        Control { value: "yes", ..field("save", ControlKind::Check, "Remember") },
        Control { value: "smb", ..field("protocol", ControlKind::Choice(CHOICES), "Protocol") },
        field("key", ControlKind::File, "Key file"),
        Control { enabled: false, ..field("folder", ControlKind::Folder, "Folder") },
        field("", ControlKind::Note, "A note"),
        field("", ControlKind::Heading, "More"),
        field("", ControlKind::Advanced, ""),
        field("timeout", ControlKind::Number { range: None }, "Timeout"),
    ]
}

impl Plugin for Forms {
    fn load(host: Host) -> Result<Self, String> {
        Ok(Forms { host })
    }

    fn invoke(&mut self, invocation: &filemar_plugin_api::Invocation<'_>) -> Result<(), String> {
        let h = self.host;
        let show = |fields: &[Control<'_>]| {
            h.show_form(&Form { title: "T", controls: fields, keep_open: fields.len() > 1, ..Form::default() })
        };
        match invocation.command() {
            "show" => drop(show(&full_form()).map_err(|e| e.to_string())?),
            "malformed" => {
                let text = |id| Control { id, ..Control::default() };
                let advanced = Control { kind: ControlKind::Advanced, ..Control::default() };
                let malformed: [&[Control<'_>]; 5] = [
                    &[Control { kind: ControlKind::Number { range: Some((5.0, 1.0)) }, ..text("n") }],
                    &[text("")],
                    &[text("a"), text("a")],
                    &[advanced, advanced],
                    &[Control { kind: ControlKind::Choice(&[]), ..text("c") }],
                ];
                let refused = malformed.iter().filter(|f| show(f).is_err()).count();
                h.info(&format!("refused {refused}"));
            }
            "plain" => {
                let e = |e: filemar_plugin_api::Error| e.to_string();
                let level = filemar_plugin_api::Level::Error;
                h.show_form(&Form { title: "M", text: "Failed", level, ..Form::default() }).map_err(e)?;
                h.show_form(&Form { title: "Q", text: "Sure?", buttons: &["Yes", "No"], ..Form::default() })
                    .map_err(e)?;
            }
            "settings" => {
                let control =
                    |id, kind, value| Control { id, kind, label: "Title", hint: "Help", value, ..Control::default() };
                let defined = [
                    h.define_setting(&control("on", ControlKind::Check, "yes")),
                    h.define_setting(&control("size", ControlKind::Number { range: Some((1.0, 9.0)) }, "3")),
                    h.define_setting(&control("mode", ControlKind::Choice(CHOICES), "ftp")),
                    h.define_setting(&control("secret", ControlKind::Password, "")),
                    h.define_setting(&Control { required: true, ..control("name", ControlKind::Text, "") }),
                ];
                h.info(&format!("{:?}", defined.map(|d| d.is_ok())));
            }
            "state" => {
                let e = |e: filemar_plugin_api::Error| e.to_string();
                h.dialog_state(DialogId(5), DialogState::Busy("Connecting …")).map_err(e)?;
                h.dialog_state(DialogId(5), DialogState::Error("Refused")).map_err(e)?;
                h.dialog_state(DialogId(5), DialogState::Close).map_err(e)?;
                if h.dialog_state(DialogId(0), DialogState::Close).is_ok() {
                    return Err("a state for dialog 0 was accepted".into());
                }
            }
            "secret-limits" => {
                // Refused before the credential store is asked (a test must not write to the user's store).
                let long = "x".repeat(abi::SECRET_MAX_BYTES + 1);
                let refused = [h.secret_set("no spaces", "x"), h.secret_set("k", &long)];
                let invalid = refused.iter().filter(|r| matches!(r, Err(e) if e.0 == abi::FmStatus::INVALID_ARGUMENT));
                h.info(&format!("refused {}", invalid.count()));
            }
            other => return Err(format!("unknown {other}")),
        }
        Ok(())
    }

    fn event(&mut self, event: &SdkEvent<'_>) {
        match event {
            SdkEvent::Dialog { button, values, .. } => {
                let host = event.value("host").unwrap_or("-");
                self.host.info(&format!("{button:?} {} host={host}", values.len()));
            }
            SdkEvent::DialogChanged { id, field, value } => {
                let error = if value.contains(' ') { "No spaces" } else { "" };
                let _ = self.host.dialog_field_error(*id, field, error);
            }
            _ => {}
        }
    }
}

unsafe extern "C" fn forms_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Forms>(host) }
}

/// The linked test plugins of this file, by library name: "forms", and "forms-0.8" built (it says) for 0.8.
pub(super) fn linked(path: &Path) -> Option<Module> {
    match path.to_str()? {
        "forms" => Some(Module::linked(forms_init)),
        "forms-0.8" => Some(Module::linked_as(forms_init, 8)),
        _ => None,
    }
}

fn start(live: &Live, library: &str, storage: &Path) {
    let ToHost::Load(spec) = super::tests::load(1, library, storage) else { unreachable!() };
    // The library's own version decides (`forms-0.8`).
    live.send(&ToHost::Load(LoadSpec { plugin: 1, api_minor: filemar_plugin_api::abi::API_MINOR, ..spec }));
    let loaded = live.until(|m| matches!(m, FromHost::Loaded { .. }));
    assert!(loaded.contains(&FromHost::Loaded { plugin: 1, result: Ok(()) }), "{loaded:?}");
}

fn call(live: &Live, call: u64, command: &str) -> Vec<FromHost> {
    let invocation = Invocation { command: command.into(), ..Invocation::default() };
    live.send(&ToHost::Invoke { call, plugin: 1, invocation });
    live.until(|m| matches!(m, FromHost::Done { call: c, .. } if *c == call))
}

#[test]
fn a_form_reaches_filemar_with_its_fields_checked() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, "forms", storage.path());
    let sent = call(&live, 2, "show");
    let acts = actions(&sent);
    let [Action::Dialog { id, dialog }] = acts.as_slice() else { panic!("{sent:?}") };
    assert_eq!((dialog.kind, dialog.keep_open), (crate::protocol::DIALOG_FORM, true));
    let kinds: Vec<u32> = dialog.fields.iter().map(|f| f.kind).collect();
    assert_eq!(kinds, (abi::CONTROL_TEXT..=abi::CONTROL_ADVANCED).chain([abi::CONTROL_NUMBER]).collect::<Vec<_>>());
    let f = &dialog.fields;
    assert!(f[0].required && f[0].live && f[0].placeholder == "example.com" && f[0].hint == "The server");
    assert!(!f[1].live);
    assert_eq!((f[3].min, f[3].max, &*f[3].value), (1.0, 65535.0, "22"));
    assert_eq!(&*f[4].value, "false", "a check box is true or false");
    assert_eq!(&*f[5].value, "sftp", "a choice's value is one of its choices");
    assert_eq!(f[5].choices, [("sftp".into(), "SFTP".into()), ("ftp".into(), "FTP".into())]);
    assert!(!f[7].enabled && f[6].enabled);
    assert_eq!(f[8].label, "A note");

    let values = vec![("host".to_owned(), "h.example".into()), ("port".to_owned(), "22".into())];
    let answer = Event::Dialog { id: *id, button: 0, text: String::new(), choice: -1, values };
    live.send(&ToHost::Event { call: 3, plugin: 1, event: answer });
    let answered = live.until(|m| matches!(m, FromHost::Done { call: 3, .. }));
    assert_eq!(logs(&answered), ["Some(0) 2 host=h.example"]);
}

#[test]
fn a_dialog_without_controls_is_a_message_or_a_question() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, "forms", storage.path());
    let sent = call(&live, 2, "plain");
    let shown: Vec<(u32, &str, bool, usize)> = actions(&sent)
        .iter()
        .filter_map(|a| match a {
            Action::Dialog { dialog: d, .. } => Some((d.kind, d.text.as_str(), d.error, d.buttons.len())),
            _ => None,
        })
        .collect();
    assert_eq!(shown, [(abi::DIALOG_MESSAGE, "Failed", true, 0), (abi::DIALOG_QUESTION, "Sure?", false, 2)]);
}

#[test]
fn a_setting_is_a_control_of_the_kinds_the_settings_page_shows() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, "forms", storage.path());
    let sent = call(&live, 2, "settings");
    assert_eq!(logs(&sent), ["[true, true, true, false, false]"]);
    let settings: Vec<&crate::protocol::Setting> = sent
        .iter()
        .filter_map(|m| match m {
            FromHost::Contribute { contribution: crate::protocol::Contribution::Setting(s), .. } => Some(s),
            _ => None,
        })
        .collect();
    let shown: Vec<(&str, u32, &str)> = settings.iter().map(|s| (s.id.as_str(), s.kind, s.default.as_str())).collect();
    let expected =
        [("on", abi::SETTING_BOOL, "false"), ("size", abi::SETTING_NUMBER, "3"), ("mode", abi::SETTING_CHOICE, "ftp")];
    assert_eq!(shown, expected);
    assert_eq!((settings[1].min, settings[1].max), (1.0, 9.0));
    assert_eq!((settings[0].title.as_str(), settings[0].description.as_str()), ("Title", "Help"));
    assert_eq!(settings[2].choices.len(), CHOICES.len());
}

#[test]
fn malformed_forms_are_refused() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, "forms", storage.path());
    let sent = call(&live, 2, "malformed");
    assert!(actions(&sent).is_empty(), "{sent:?}");
    assert_eq!(logs(&sent), ["refused 5"]);
}

#[test]
fn a_plugin_of_an_older_minor_shows_no_form() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, "forms-0.8", storage.path());
    let sent = call(&live, 2, "show");
    assert!(actions(&sent).is_empty(), "{sent:?}");
    assert!(sent.contains(&FromHost::Done { call: 2, ok: false }), "{sent:?}");
}

#[test]
fn a_live_fields_changes_reach_the_plugin_and_its_errors_come_back() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, "forms", storage.path());
    let changed = |value: &str| Event::DialogChanged { id: 7, field: "host".into(), value: value.into() };
    live.send(&ToHost::Event { call: 2, plugin: 1, event: changed("a b") });
    live.send(&ToHost::Event { call: 3, plugin: 1, event: changed("ab") });
    let sent = live.until(|m| matches!(m, FromHost::Done { call: 3, .. }));
    let errors: Vec<_> = actions(&sent)
        .into_iter()
        .map(|a| match a {
            Action::DialogFieldError { id: 7, field, text } if field == "host" => text.as_str(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(errors, ["No spaces", ""]);
}

#[test]
fn a_form_kept_open_hears_what_the_plugin_does_with_its_answer() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, "forms", storage.path());
    let sent = call(&live, 2, "state");
    assert!(sent.contains(&FromHost::Done { call: 2, ok: true }), "{sent:?}");
    let states: Vec<_> = actions(&sent)
        .into_iter()
        .map(|a| match a {
            Action::DialogState { id: 5, state, text } => (*state, text.as_str()),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(states, [(abi::DIALOG_BUSY, "Connecting …"), (abi::DIALOG_ERROR, "Refused"), (abi::DIALOG_CLOSE, "")]);
}

#[test]
fn secrets_with_a_bad_key_or_too_long_are_refused() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, "forms", storage.path());
    let sent = call(&live, 2, "secret-limits");
    assert_eq!(logs(&sent), ["refused 2"]);
}
