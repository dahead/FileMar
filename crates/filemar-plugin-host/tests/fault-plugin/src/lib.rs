//! Test plugin: commands `ok` (logs "ok" and says so in the status bar), `fail` (fails with an error), `crash`
//! (aborts the host), `hang` (never returns) and `busy` (three seconds in one call that beats); context menu
//! entries for `ok` (files and folders, optical drives) and `fail` (folder background). Its storage folder's name picks a fault while loading: `crash-on-load` or
//! `hang-on-load`.
//!
//! A field "Fault" and a mark `txt` ("T", green name, a dot over the icon) that it gives every `.txt` file of a
//! shown folder, with the status bar text "Fault plugin: <n> text files"; names with an "e" get a second mark that
//! tints their rows, and the field "Initial" holds each text file's first letter; a disc icon for optical drives.
//!
//! The rest of the API ([`ui`] registers it, [`work`] runs it): a toolbar, buttons, menu bar entries, a status bar
//! item, providers for `.fault` files (icon, thumbnail, preview, a tab of their own) and `.txt` files (Properties),
//! settings, dialogs, notifications, work of its own as a job (`progress`, in the status bar `progress-bar`),
//! queries, selecting by path and a file operation (`copy`). `i18n/de.po` translates its texts.
//!
//! [`places`]: a navigation pane section with the root of "Text files" – every text file shown so far, nodes that
//! stand for the files, which can be deleted there, with a default sort, grouping, view and a preselection.
//!
//! filemar's self-test (`FILEMAR_BENCH_ONLY=plugins`) drives the API through the command `api` ([`api`]) and lists
//! a whole folder in the root "All files" (100k items with their initials).

mod api;
mod api_ops;
mod places;
mod ui;
mod work;

use filemar_plugin_api::{
    Answer, Children, ChildrenRequest, DescribeRequest, Description, Event, Host, IconRequest, Image, Invocation,
    Plugin, Preview, PreviewRequest, PropertiesRequest, SaveRequest, TabContent, ThumbnailRequest, ViewerRequest,
};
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

    fn children(&mut self, request: &ChildrenRequest) -> Answer<Children> {
        places::children(self.host, request)
    }

    fn describe(&mut self, request: &DescribeRequest) -> Answer<Description> {
        places::describe(self.host, request)
    }

    fn icon(&mut self, request: &IconRequest<'_>) -> Answer<Image> {
        Answer::Now(work::image(request.pixels))
    }

    fn thumbnail(&mut self, request: &ThumbnailRequest<'_>) -> Answer<Image> {
        Answer::Now(work::image(request.pixels))
    }

    fn preview(&mut self, request: &PreviewRequest<'_>) -> Answer<Preview> {
        Answer::Now(work::preview(request.path))
    }

    fn properties(&mut self, request: &PropertiesRequest<'_>) -> Answer<Vec<(String, String)>> {
        Answer::Now(work::properties(request.path, request.paths.len()))
    }

    // A `.fault` file in a tab of its own, editable; saving writes the text back.
    fn viewer(&mut self, request: &ViewerRequest<'_>) -> Answer<TabContent> {
        work::viewer(request.path).map_or_else(Answer::Error, Answer::Now)
    }

    fn save(&mut self, request: &SaveRequest<'_>) -> Answer<()> {
        work::save(request.path, request.text).map_or_else(Answer::Error, Answer::Now)
    }
}

filemar_plugin_api::export_plugin!(Faults);
