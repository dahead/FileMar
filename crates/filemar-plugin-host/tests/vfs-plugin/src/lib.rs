//! The test fixture of plugin API 0.9, driven by filemar's self-test (group `plugins`, `bench/checks/plugins_vfs.rs`).
//! It grows with each sub-phase of phase 26; never shipped.
//!
//! 26.1 ([`form`]): the command `form` shows a form with every kind of field; its answer is written to
//! `form-answer.txt` in the plugin's storage folder (the button, then one `id=value` line per field) for the
//! self-test to read. The field "Server" is required and checked live: a name with "bad" in it is refused. The
//! form stays open after OK: a server with "refused" in its name fails after "Connecting …", any other closes it.

mod form;

use filemar_plugin_api::{Command, Event, Host, Invocation, Plugin};

pub struct Vfs {
    host: Host,
    work: form::Work,
}

impl Plugin for Vfs {
    fn load(host: Host) -> Result<Self, String> {
        host.register_command(&Command { id: "form", title: "VFS form", ..Command::default() })
            .map_err(|e| e.to_string())?;
        Ok(Vfs { host, work: form::Work::default() })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        match invocation.command() {
            "form" => form::show(&self.host),
            other => Err(format!("unknown command {other}")),
        }
    }

    fn event(&mut self, event: &Event<'_>) {
        match event {
            Event::Dialog { id, button, values, .. } => {
                form::answered(&self.host, *id, *button, values, &mut self.work);
            }
            Event::DialogChanged { id, field, value } => form::changed(&self.host, *id, field, value),
            _ => {}
        }
    }
}

filemar_plugin_api::export_plugin!(Vfs);
