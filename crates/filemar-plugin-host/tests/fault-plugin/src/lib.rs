//! Test plugin: commands `ok` (logs "ok" and says so in the status bar), `fail` (fails with an error), `crash`
//! (aborts the host), `hang` (never returns) and `busy` (three seconds in one call that beats); context menu
//! entries for `ok` (files and folders, optical drives) and `fail` (folder background). Its storage folder's name picks a fault while loading: `crash-on-load` or
//! `hang-on-load`.
//!
//! A column "Fault" and a mark `txt` ("T", green name, a dot over the icon) that it gives every `.txt` file of a
//! shown folder, with the status bar text "Fault plugin: <n> text files"; a disc icon for optical drives.
//!
//! The rest of the API ([`ui`] registers it, [`work`] runs it): a toolbar, buttons, menu bar entries, a status bar
//! item, providers for `.fault` files (icon, thumbnail, preview) and `.txt` files (Properties), settings, dialogs,
//! notifications, progress, queries and actions. `i18n/de.po` translates its texts.
//!
//! API 0.4 ([`places`]): the column sorts, groups and filters; names with an "e" get a second mark; a navigation
//! pane section with a virtual folder of every text file shown so far.
//!
//! API 0.5: `query` asks for every list's selection and selects by path, `copy` starts a file operation, "Fault
//! status bar progress" shows its progress in the status bar, names with an "e" tint their rows, the column
//! "Initial" holds per-item cell texts, and the virtual folder is editable with a default sort, grouping, view and a
//! preselection ([`places`]).
//!
//! filemar's self-test (`FILEMAR_BENCH_ONLY=plugins`) drives the API through the command `api` ([`api`]) and lists
//! a whole folder in the virtual folder "All files" (100k items with cell texts).

mod api;
mod api_ops;
mod places;
mod ui;
mod work;

use filemar_plugin_api::{Event, Host, Invocation, Plugin, ProvideRequest, Provided};
use std::time::Duration;

pub struct Faults {
    host: Host,
    /// How often `ok` ran.
    runs: u32,
    threads: work::Threads,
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
        ui::register(&host).map_err(|e| e.to_string())?;
        Ok(Faults { host, runs: 0, threads: work::Threads::default() })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        match invocation.command() {
            "ok" => {
                self.runs += 1;
                self.host.info("ok");
                self.host.show_status("The fault plugin ran “ok”.", false);
                let text = format!("Fault: ran {}", self.runs);
                self.host.set_status_item("state", &text, "").map_err(|e| e.to_string())
            }
            "fail" => Err("failed on purpose".into()),
            "crash" => std::process::abort(),
            "hang" => hang(),
            // A long call that stays alive: it answers the heartbeat.
            "busy" => {
                for _ in 0..30 {
                    std::thread::sleep(Duration::from_millis(100));
                    self.host.beat();
                }
                Ok(())
            }
            "api" => api::run(self.host),
            other => work::run(self.host, &mut self.threads, other, invocation),
        }
    }

    fn event(&mut self, event: &Event<'_>) {
        work::event(self.host, &mut self.threads, event);
    }

    fn provide(&mut self, request: &ProvideRequest<'_>) -> Option<Provided> {
        work::provide(self.host, request)
    }
}

filemar_plugin_api::export_plugin!(Faults);
