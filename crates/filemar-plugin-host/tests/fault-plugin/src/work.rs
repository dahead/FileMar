//! The fault plugin's commands beyond `ok` / `fail` / `crash` / `hang`, its events and its providers.

use crate::ui::disc;
use filemar_plugin_api::{
    AppEvent, Dialog, DocLine, Document, Event, FileOperation, FolderData, Host, Invocation, Level, LineStyle, ListRef,
    NavTarget, OperationOptions, OperationResult, ProgressFlags, ProvideReason, ProvideRequest, Provided, ProviderKind,
    Select, SpanStyle,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

/// The plugin's own threads: stopped and joined when the plugin is dropped (the host's `shutdown`), as the API asks.
#[derive(Default)]
pub struct Threads {
    stop: Arc<AtomicBool>,
    running: Vec<JoinHandle<()>>,
}

impl Threads {
    /// Runs `work` on a new thread; it should return soon after its argument turns true.
    fn spawn(&mut self, work: impl FnOnce(&AtomicBool) + Send + 'static) {
        self.running.retain(|t| !t.is_finished());
        let stop = self.stop.clone();
        self.running.push(std::thread::spawn(move || work(&stop)));
    }
}

impl Drop for Threads {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for thread in self.running.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Where the dialog chain of `dialogs` is: 0 none, 1 question, 2 input, 3 choice, 4 message.
static STEP: AtomicU8 = AtomicU8::new(0);

pub fn run(host: Host, threads: &mut Threads, command: &str, invocation: &Invocation<'_>) -> Result<(), String> {
    let e = |e: filemar_plugin_api::Error| e.to_string();
    match command {
        "dialogs" => {
            let question =
                Dialog::Question { title: "Fault dialogs", text: "Show the next dialog?", buttons: &["Next", "Stop"] };
            host.show_dialog(&question).map_err(e)?;
            STEP.store(1, Ordering::Relaxed);
        }
        "progress" => progress(host, threads, "Fault progress", ProgressFlags::CANCELLABLE),
        // API 0.5: the same in the status bar.
        "progress-bar" => {
            let flags = ProgressFlags::CANCELLABLE | ProgressFlags::STATUS_BAR;
            progress(host, threads, "Fault status bar progress", flags)
        }
        "notify" => {
            let name = host.setting("name").unwrap_or_default();
            let text = if host.setting_bool("greet") { format!("Hello, {name}!") } else { "No greeting.".into() };
            let level = if host.setting("mode").as_deref() == Ok("loud") { Level::Warning } else { Level::Info };
            host.notify(level, "Fault plugin", &text);
        }
        "query" => {
            let list = host.list(&ListRef::ACTIVE).map_err(e)?;
            let windows = host.windows().map_err(e)?;
            let tabs: usize = windows.iter().map(|w| w.tabs.len()).sum();
            let clipboard = host.clipboard().map(|c| c.files.len()).unwrap_or(0);
            let theme = host.theme().map_err(e)?;
            // API 0.5: a data reply and a status reply.
            let selections = host.selections().map_err(e)?.len();
            let matched = host.select(&Select::paths(&["/w/a"])).map_err(e)?;
            let text = format!(
                "{} items, {} selected in {} · {} windows, {} tabs · clipboard {} files · {} theme · {selections} \
                 lists, {matched} matched",
                list.items.len(),
                list.selected.len(),
                list.folder,
                windows.len(),
                tabs,
                clipboard,
                if theme.dark != 0 { "dark" } else { "light" }
            );
            host.show_status(&text, false);
        }
        "navigate" => {
            let dir = host.storage_dir();
            host.navigate(&dir.to_string_lossy(), NavTarget::NewTab, None).map_err(e)?;
        }
        "clipboard" => {
            let names: Vec<&str> = invocation.selection().filter_map(|p| p.rsplit(['/', '\\']).next()).collect();
            host.set_clipboard(Some(&names.join("\n")), &[], false).map_err(e)?;
            host.show_status(&format!("Copied {} names", names.len()), false);
        }
        "copy" => {
            let sources: Vec<&str> = invocation.selection().collect();
            let dir = host.storage_dir();
            let copy = FileOperation::Copy { sources: &sources, target: &dir.to_string_lossy() };
            host.file_operation(&copy, &OperationOptions::default()).map_err(e)?;
        }
        other => return Err(format!("unknown command {other}")),
    }
    Ok(())
}

/// A progress over the setting "count" seconds, on a thread of its own.
fn progress(host: Host, threads: &mut Threads, title: &'static str, flags: ProgressFlags) {
    let seconds: u32 = host.setting("count").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    threads.spawn(move |stop| {
        let id = host.progress_start(title, flags);
        let steps = seconds * 10;
        for step in 0..=steps {
            if host.progress_cancelled(id) || stop.load(Ordering::Relaxed) {
                break;
            }
            host.progress_update(id, Some(step as f32 / steps as f32), &format!("Step {step} of {steps}"));
            std::thread::sleep(Duration::from_millis(100));
        }
        host.progress_end(id);
    });
}

/// Marks the `.txt` files of `folder` (on a thread of its own, as a real plugin would read a folder).
fn mark_text_files(host: Host, threads: &mut Threads, folder: String) {
    threads.spawn(move |_| {
        let Ok(entries) = std::fs::read_dir(&folder) else { return };
        let names: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.ends_with(".txt"))
            .collect();
        let marks: Vec<(&str, &str)> =
            names.iter().flat_map(|n| crate::places::marks_of(n).iter().map(move |m| (n.as_str(), *m))).collect();
        let initials: Vec<String> = names.iter().map(|n| crate::places::initial(n)).collect();
        let cells: Vec<(&str, &str, &str)> =
            names.iter().zip(&initials).map(|(n, i)| (n.as_str(), "initial", i.as_str())).collect();
        let status = format!("Fault plugin: {} text files", names.len());
        let _ = host.set_folder_data(&FolderData { folder: &folder, marks: &marks, status: &status, cells: &cells });
    });
}

pub fn event(host: Host, threads: &mut Threads, event: &Event<'_>) {
    match event {
        Event::Folder { folder, .. } => {
            crate::places::seen(host, folder);
            mark_text_files(host, threads, (*folder).to_owned());
        }
        Event::Selection { count, .. } => {
            let _ = host.set_status_item("state", &format!("Fault: {count} selected"), "");
        }
        Event::Tab { folder, .. } => host.info(&format!("tab {folder}")),
        Event::Theme => host.info(&format!("theme dark={}", host.theme().map(|t| t.dark).unwrap_or(0))),
        Event::Language { language } => host.info(&format!("language {language}")),
        Event::App(AppEvent::Started) => host.info("app started"),
        Event::App(AppEvent::Exiting) => {
            host.info("app exiting");
            // The test of the exit looks for it.
            let _ = std::fs::write(host.storage_dir().join("exited"), "exiting");
        }
        Event::Dialog { button, text, choice, .. } => answer(host, *button, text, *choice),
        Event::Operation { id, result } => {
            crate::api::operation_ended(host, id.0, result);
            let text = match result {
                OperationResult::Done => "Fault copy: done".to_owned(),
                OperationResult::Failed(errors) => format!("Fault copy failed: {errors}"),
                OperationResult::Cancelled => "Fault copy: cancelled".to_owned(),
            };
            host.show_status(&text, !matches!(result, OperationResult::Done));
        }
        Event::ProgressCancelled { .. } => host.show_status("Fault progress cancelled", false),
        Event::Setting { id, value } => host.info(&format!("setting {id}={value}")),
        _ => {}
    }
}

/// The dialog chain of `dialogs`: question → input → choice → message.
fn answer(host: Host, button: Option<usize>, text: &str, choice: Option<usize>) {
    let step = STEP.swap(0, Ordering::Relaxed);
    let next = match (step, button, choice) {
        (1, Some(0), _) => host.show_dialog(&Dialog::Input {
            title: "Fault dialogs",
            text: "Type something:",
            value: "",
            placeholder: "e.g. hello",
        }),
        (2, Some(0), _) if !text.is_empty() => host.show_dialog(&Dialog::Choice {
            title: "Fault dialogs",
            text: "Pick one:",
            choices: &["Apples", "Pears", text],
            selected: 1,
        }),
        (3, Some(0), Some(choice)) => {
            let text = format!("You picked entry {}.", choice + 1);
            host.show_dialog(&Dialog::Message { title: "Fault dialogs", text: &text, error: false })
        }
        _ => return,
    };
    match next {
        Ok(_) => STEP.store(step + 1, Ordering::Relaxed),
        Err(_) => host.error("cannot show the next dialog"),
    }
}

pub fn provide(host: Host, request: &ProvideRequest<'_>) -> Option<Provided> {
    match request.kind {
        ProviderKind::Icon | ProviderKind::Thumbnail => {
            let size = request.pixels.clamp(16, 256);
            Some(Provided::Image { width: size, height: size, rgba: disc(size) })
        }
        ProviderKind::Preview => {
            let body = std::fs::read_to_string(request.path).unwrap_or_default();
            let mut lines = vec![DocLine::new(LineStyle::Heading(1), "Fault file")];
            lines.push(DocLine {
                style: LineStyle::Body,
                spans: vec![("Shown by the ".into(), SpanStyle::Text), ("fault plugin".into(), SpanStyle::Accent)],
                image: None,
            });
            lines.extend(body.lines().map(|l| DocLine::new(LineStyle::Code, l)));
            let caption = format!("{} lines", body.lines().count());
            Some(Provided::Document { document: Document { lines, wrap: true }, caption })
        }
        ProviderKind::Properties => {
            let text = std::fs::read_to_string(request.path).unwrap_or_default();
            let rows = vec![
                ("Lines".to_owned(), text.lines().count().to_string()),
                ("Words".to_owned(), text.split_whitespace().count().to_string()),
                ("Items shown".to_owned(), request.paths.len().to_string()),
            ];
            Some(Provided::Rows(rows))
        }
        ProviderKind::Folder => Some(crate::places::list(host, request.path, request.reason)),
        // API 0.7: a `.fault` file in a tab of its own, editable; saving writes the text back.
        ProviderKind::Viewer if request.reason == Some(ProvideReason::Save) => {
            Some(match std::fs::write(request.path, request.text) {
                Ok(()) => Provided::Saved,
                Err(e) => Provided::Error(e.to_string()),
            })
        }
        ProviderKind::Viewer => Some(match std::fs::read_to_string(request.path) {
            Ok(text) => Provided::Text { text, editable: true, caption: "Fault file".into() },
            Err(e) => Provided::Error(e.to_string()),
        }),
    }
}
