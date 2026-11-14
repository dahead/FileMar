//! 26.1: a form with every kind of field, and its answer written for the self-test.

use filemar_plugin_api::{Control, ControlKind, DialogId, DialogState, Form, Host};
use std::thread::JoinHandle;
use std::time::Duration;

/// The file in the storage folder the answer goes to.
pub const ANSWER_FILE: &str = "form-answer.txt";

const PROTOCOLS: &[(&str, &str)] = &[("sftp", "SFTP"), ("ftp", "FTP"), ("webdav", "WebDAV")];

/// Shows the form (the self-test counts its fields: 13, of which 10 have a value).
pub fn show(host: &Host) -> Result<(), String> {
    let field = |id, kind, label| Control { id, kind, label, ..Control::default() };
    let fields = [
        Control {
            required: true,
            live: true,
            placeholder: "sftp.example.com",
            hint: "Name or address of the server",
            ..field("host", ControlKind::Text, "Server")
        },
        Control { value: "22", ..field("port", ControlKind::Number { range: Some((1.0, 65535.0)) }, "Port") },
        Control { value: "sftp", ..field("protocol", ControlKind::Choice(PROTOCOLS), "Protocol") },
        field("user", ControlKind::Text, "User name"),
        Control { value: "secret", ..field("password", ControlKind::Password, "Password") },
        Control { value: "true", ..field("remember", ControlKind::Check, "Remember the password") },
        field("", ControlKind::Note, "The connection is only for this session."),
        field("", ControlKind::Heading, "Folders"),
        field("key", ControlKind::File, "Key file"),
        Control { value: "/srv", enabled: false, ..field("remote", ControlKind::Folder, "Remote folder") },
        field("", ControlKind::Advanced, ""),
        Control { placeholder: "ServerAliveInterval 30", ..field("options", ControlKind::Multiline, "Options") },
        Control { value: "30", ..field("timeout", ControlKind::Number { range: None }, "Timeout") },
    ];
    let text = "Where to connect to.";
    let form = Form { title: "Connect", text, controls: &fields, keep_open: true, ..Form::default() };
    host.show_form(&form).map(drop).map_err(|e| e.to_string())
}

/// The live check of the field `host`: a name with "bad" in it is refused.
pub fn changed(host: &Host, id: DialogId, field: &str, value: &str) {
    if field == "host" {
        let error = if value.contains("bad") { "This server is not allowed." } else { "" };
        let _ = host.dialog_field_error(id, field, error);
    }
}

/// The form stays open after OK: a server with "refused" in its name is "connected to" on a thread of its own and
/// fails after a moment (the form shows why and can be sent again); any other answer is written and closes the form.
pub fn answered(host: &Host, id: DialogId, button: Option<usize>, values: &[(&str, &str)], work: &mut Work) {
    let server = values.iter().find(|(f, _)| *f == "host").map_or("", |(_, v)| v);
    if button.is_some() && server.contains("refused") {
        let _ = host.dialog_state(id, DialogState::Busy("Connecting …"));
        let host = *host;
        work.start(std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            let _ = host.dialog_state(id, DialogState::Error("Connection refused."));
        }));
        return;
    }
    write_answer(host, button, values);
    if button.is_some() {
        let _ = host.dialog_state(id, DialogState::Close);
    }
}

/// The plugin's threads, joined before it unloads.
#[derive(Default)]
pub struct Work(Vec<JoinHandle<()>>);

impl Work {
    pub fn start(&mut self, thread: JoinHandle<()>) {
        self.0.retain(|t| !t.is_finished());
        self.0.push(thread);
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        for thread in self.0.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Writes the answer: the button (`none`: cancelled), then `id=value` per field.
fn write_answer(host: &Host, button: Option<usize>, values: &[(&str, &str)]) {
    let mut text = button.map_or_else(|| "none".to_owned(), |b| b.to_string());
    for (id, value) in values {
        text.push_str(&format!("\n{id}={value}"));
    }
    if let Err(e) = std::fs::write(host.storage_dir().join(ANSWER_FILE), text) {
        host.error(&format!("writing the answer: {e}"));
    }
}
