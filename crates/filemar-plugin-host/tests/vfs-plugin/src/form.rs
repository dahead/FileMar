//! 26.1: a form with every kind of field, and its answer written for the self-test.

use filemar_plugin_api::{Dialog, DialogId, DialogState, Field, FieldKind, Host};
use std::thread::JoinHandle;
use std::time::Duration;

/// The file in the storage folder the answer goes to.
pub const ANSWER_FILE: &str = "form-answer.txt";

const PROTOCOLS: &[(&str, &str)] = &[("sftp", "SFTP"), ("ftp", "FTP"), ("webdav", "WebDAV")];

/// Shows the form (the self-test counts its fields: 13, of which 10 have a value).
pub fn show(host: &Host) -> Result<(), String> {
    let field = |id, kind, label| Field { id, kind, label, ..Field::default() };
    let fields = [
        Field {
            required: true,
            live: true,
            placeholder: "sftp.example.com",
            hint: "Name or address of the server",
            ..field("host", FieldKind::Text, "Server")
        },
        Field { value: "22", ..field("port", FieldKind::Number { min: 1.0, max: 65535.0 }, "Port") },
        Field { value: "sftp", ..field("protocol", FieldKind::Choice(PROTOCOLS), "Protocol") },
        field("user", FieldKind::Text, "User name"),
        Field { value: "secret", ..field("password", FieldKind::Password, "Password") },
        Field { value: "true", ..field("remember", FieldKind::Check, "Remember the password") },
        field("", FieldKind::Note, "The connection is only for this session."),
        field("", FieldKind::Heading, "Folders"),
        field("key", FieldKind::File, "Key file"),
        Field { value: "/srv", enabled: false, ..field("remote", FieldKind::Folder, "Remote folder") },
        field("", FieldKind::Advanced, ""),
        Field { placeholder: "ServerAliveInterval 30", ..field("options", FieldKind::Multiline, "Options") },
        Field { value: "30", ..field("timeout", FieldKind::Number { min: 0.0, max: 0.0 }, "Timeout") },
    ];
    let text = "Where to connect to.";
    let dialog = Dialog::Form { title: "Connect", text, fields: &fields, buttons: &[], keep_open: true };
    host.show_dialog(&dialog).map(drop).map_err(|e| e.to_string())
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
