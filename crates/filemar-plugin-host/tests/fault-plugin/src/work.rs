//! The fault plugin's commands beyond `ok` / `fail` / `crash` / `hang`, its events and its answers to requests about
//! files.

use crate::ui::disc;
use filemar_plugin_api::{
    AppEvent, Control, ControlKind, DocLine, Document, Event, FileOperation, Form, Host, Image, Invocation, JobResult,
    JobShow, Level, LineStyle, ListRef, NavTarget, OperationOptions, Preview, SelectIn, SpanStyle, TabContent, Text,
    Value,
};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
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
/// The job of the running progress (0: none), and whether the user cancelled it.
static PROGRESS: AtomicU64 = AtomicU64::new(0);
static CANCELLED: AtomicBool = AtomicBool::new(false);
/// The one control of each dialog of the chain.
const VALUE: &str = "value";

pub fn run(host: Host, threads: &mut Threads, command: &str, invocation: &Invocation<'_>) -> Result<(), String> {
    let e = |e: filemar_plugin_api::Error| e.to_string();
    match command {
        "dialogs" => {
            let question = Form {
                title: "Fault dialogs",
                text: "Show the next dialog?",
                buttons: &["Next", "Stop"],
                ..Form::default()
            };
            host.show_form(&question).map_err(e)?;
            STEP.store(1, Ordering::Relaxed);
        }
        "progress" => progress(host, threads, "Fault progress", JobShow { cancellable: true, status_bar: false }),
        // The same in the status bar.
        "progress-bar" => {
            progress(host, threads, "Fault status bar progress", JobShow { cancellable: true, status_bar: true })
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
            // A data reply and a status reply.
            let selections = host.selections().map_err(e)?.len();
            let matched = host.select_items(&SelectIn::default(), &["/w/a"], None).map_err(e)?;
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
            host.operation(&copy, &OperationOptions::default()).map_err(e)?;
        }
        other => return Err(format!("unknown command {other}")),
    }
    Ok(())
}

/// Work of the plugin's own over the setting "count" seconds, on a thread of its own.
fn progress(host: Host, threads: &mut Threads, title: &'static str, show: JobShow) {
    let seconds: u32 = host.setting("count").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    threads.spawn(move |stop| {
        let Ok(job) = host.job_start(title, show) else { return };
        CANCELLED.store(false, Ordering::Relaxed);
        PROGRESS.store(job, Ordering::Relaxed);
        let steps = seconds * 10;
        for step in 0..=steps {
            if CANCELLED.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
                break;
            }
            let fraction = f64::from(step) / f64::from(steps);
            let _ = host.job_progress(job, Some(fraction), 0, 0, &format!("Step {step} of {steps}"));
            std::thread::sleep(Duration::from_millis(100));
        }
        PROGRESS.store(0, Ordering::Relaxed);
        let _ = host.job_end(job);
    });
}

/// Marks the `.txt` files of `folder` and gives them their initials (on a thread of its own, as a real plugin
/// would read a folder).
fn mark_text_files(host: Host, threads: &mut Threads, folder: String) {
    threads.spawn(move |_| {
        let Ok(entries) = std::fs::read_dir(&folder) else { return };
        let paths: Vec<String> = entries
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".txt"))
            .map(|e| e.path().to_string_lossy().into_owned())
            .collect();
        let name = |p: &str| Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let marks: Vec<(&str, &str)> = paths
            .iter()
            .flat_map(|p| crate::places::marks_of(&name(p)).iter().map(move |m| (p.as_str(), *m)))
            .collect();
        let initials: Vec<(&str, Value)> =
            paths.iter().map(|p| (p.as_str(), Value::from(crate::places::initial(&name(p))))).collect();
        let _ = host.set_item_marks(&folder, &marks);
        let _ = host.set_item_values(&folder, "initial", &initials);
        let _ = host.set_folder_status(&folder, &format!("Fault plugin: {} text files", paths.len()));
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
        Event::Dialog { button, .. } => answer(host, *button, event.value(VALUE).unwrap_or_default()),
        Event::JobEnded { job, result, errors } => {
            crate::api::operation_ended(host, *job, *result, errors);
            let text = match result {
                JobResult::Done => "Fault copy: done".to_owned(),
                JobResult::Failed => format!("Fault copy failed: {}", errors.join("\n")),
                JobResult::Cancelled => "Fault copy: cancelled".to_owned(),
            };
            host.show_status(&text, *result != JobResult::Done);
        }
        Event::JobCancelled { job } if *job == PROGRESS.load(Ordering::Relaxed) => {
            CANCELLED.store(true, Ordering::Relaxed);
            host.show_status("Fault progress cancelled", false);
        }
        Event::Setting { id, value } => host.info(&format!("setting {id}={value}")),
        _ => {}
    }
}

/// The dialog chain of `dialogs`: question → input → choice → message (`value`: the control's value).
fn answer(host: Host, button: Option<usize>, value: &str) {
    let step = STEP.swap(0, Ordering::Relaxed);
    let title = "Fault dialogs";
    let next = match (step, button) {
        (1, Some(0)) => {
            let field = Control { id: VALUE, placeholder: "e.g. hello", required: true, ..Control::default() };
            host.show_form(&Form { title, text: "Type something:", controls: &[field], ..Form::default() })
        }
        (2, Some(0)) if !value.is_empty() => {
            let choices = [("0", "Apples"), ("1", "Pears"), ("2", value)];
            let choice = Control { id: VALUE, kind: ControlKind::Choice(&choices), value: "1", ..Control::default() };
            host.show_form(&Form { title, text: "Pick one:", controls: &[choice], ..Form::default() })
        }
        (3, Some(0)) => {
            let Ok(choice) = value.parse::<usize>() else { return };
            let text = format!("You picked entry {}.", choice + 1);
            host.show_form(&Form { title, text: &text, level: Level::Info, ..Form::default() })
        }
        _ => return,
    };
    match next {
        Ok(_) => STEP.store(step + 1, Ordering::Relaxed),
        Err(_) => host.error("cannot show the next dialog"),
    }
}

/// The icon of `.fault` files and their thumbnails: a disc.
pub fn image(pixels: u32) -> Image {
    let size = pixels.clamp(16, 256);
    Image { width: size, height: size, rgba: disc(size) }
}

/// The preview of a `.fault` file: a heading, a line with an accent and the file's lines as code.
pub fn preview(path: &str) -> Preview {
    let body = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines = vec![DocLine::new(LineStyle::Heading(1), "Fault file")];
    lines.push(DocLine {
        style: LineStyle::Body,
        spans: vec![("Shown by the ".into(), SpanStyle::Text), ("fault plugin".into(), SpanStyle::Accent)],
        image: None,
    });
    lines.extend(body.lines().map(|l| DocLine::new(LineStyle::Code, l)));
    let caption = format!("{} lines", body.lines().count());
    Preview::Document { document: Document { lines, wrap: true }, caption }
}

/// The Properties rows of a `.txt` file.
pub fn properties(path: &str, paths: usize) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    vec![
        ("Lines".to_owned(), text.lines().count().to_string()),
        ("Words".to_owned(), text.split_whitespace().count().to_string()),
        ("Items shown".to_owned(), paths.to_string()),
    ]
}

/// A `.fault` file in a tab of its own, editable.
pub fn viewer(path: &str) -> Result<TabContent, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    Ok(TabContent::Text(Text { text, editable: true, caption: "Fault file".into() }))
}

/// Saving the edited text of a `.fault` file writes it back.
pub fn save(path: &str, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| e.to_string())
}
