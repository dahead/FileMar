//! The test fixture of plugin API 0.9, driven by filemar's self-test (group `plugins`, `bench/checks/plugins_vfs.rs`).
//! It grows with each sub-phase of phase 26; never shipped.
//!
//! 26.1 ([`form`]): the command `form` shows a form with every kind of field; its answer is written to
//! `form-answer.txt` in the plugin's storage folder (the button, then one `id=value` line per field) for the
//! self-test to read. The field "Server" is required and checked live: a name with "bad" in it is refused. The
//! form stays open after OK: a server with "refused" in its name fails after "Connecting …", any other closes it.
//! The command `secret` stores, reads and removes a secret ([`secrets`]).
//!
//! 26.2 ([`fs`]): an in-memory file system `memfs://` with levels, late batches, a message, a duplicate id, 100,000
//! entries, ids no path could hold, typed addresses and entries changed in place.
//!
//! 26.3 ([`fs`]): descriptions of levels and entries (also later, also none), profiles per level and one registered
//! again, entries that lie deeper than their level, progress of a job, a description changed in place, a
//! preselection by address and reading what a path names.
//!
//! 26.4 ([`stream`]): the contents of entries – metadata of one entry, reads and writes in chunks, a level that
//! cannot seek, a read answered later and cancelled, and `Host::read` for real files and virtual entries.

mod form;
mod fs;
mod secrets;
mod stream;

use filemar_plugin_api::{Command, Event, Host, Invocation, Plugin, ProvideRequest, Provided};

pub struct Vfs {
    host: Host,
    work: form::Work,
}

impl Plugin for Vfs {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        host.register_command(&Command { id: "form", title: "VFS form", ..Command::default() }).map_err(e)?;
        host.register_command(&Command { id: "secret", title: "VFS secret", ..Command::default() }).map_err(e)?;
        fs::register(&host).map_err(e)?;
        stream::register(&host).map_err(e)?;
        Ok(Vfs { host, work: form::Work::default() })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        match invocation.command() {
            "form" => form::show(&self.host),
            "secret" => {
                secrets::run(&self.host, &mut self.work);
                Ok(())
            }
            _ if fs::invoke(&self.host, invocation) => Ok(()),
            other => Err(format!("unknown command {other}")),
        }
    }

    fn event(&mut self, event: &Event<'_>) {
        match event {
            Event::Dialog { id, button, values, .. } => {
                form::answered(&self.host, *id, *button, values, &mut self.work);
            }
            Event::DialogChanged { id, field, value } => form::changed(&self.host, *id, field, value),
            other => fs::event(&self.host, other),
        }
    }

    fn provide(&mut self, request: &ProvideRequest<'_>) -> Option<Provided> {
        stream::provide(&self.host, request).or_else(|| fs::provide(&self.host, request))
    }
}

filemar_plugin_api::export_plugin!(Vfs);
