//! Test plugin: commands `ok` (logs "ok"), `crash` (aborts the host) and `hang` (never returns). Its storage folder's
//! name picks a fault while loading: `crash-on-load` or `hang-on-load`.

use filemar_plugin_api::{Command, Host, Invocation, Plugin};
use std::time::Duration;

struct Faults {
    host: Host,
}

fn hang() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

impl Plugin for Faults {
    fn load(host: Host) -> Result<Self, String> {
        match host.storage_dir().file_name().and_then(|n| n.to_str()) {
            Some("crash-on-load") => std::process::abort(),
            Some("hang-on-load") => hang(),
            _ => {}
        }
        for id in ["ok", "crash", "hang"] {
            host.register_command(&Command { id, title: id, ..Command::default() }).map_err(|e| e.to_string())?;
        }
        Ok(Faults { host })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        match invocation.command() {
            "ok" => {
                self.host.info("ok");
                Ok(())
            }
            "crash" => std::process::abort(),
            "hang" => hang(),
            other => Err(format!("unknown command {other}")),
        }
    }
}

filemar_plugin_api::export_plugin!(Faults);
