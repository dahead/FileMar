//! "Compare files": two selected files – in one list, or one in each of the two lists – are compared on a thread of
//! the plugin's own with a cancellable progress in the status bar; the result comes as a message. Files of different
//! sizes are reported at once, without reading them. With the setting "Ask how to compare files" a dialog first
//! offers byte by byte or the checksums of both files; otherwise they are compared byte by byte right away.

use crate::files::{self, Algorithm, Stop};
use crate::texts::{number, size, text};
use filemar_plugin_api::{
    Control, ControlKind, DialogId, Form, Host, Invocation, JobShow, Level, ListRef, Pane, SelectionInfo,
};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Setting: ask how to compare (else byte by byte).
pub const ASK: &str = "ask";
/// The dialog's control that picks the method; its values are indexes into [`methods`].
pub const METHOD: &str = "method";
/// Time between two progress updates.
const UPDATE: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Bytes,
    Checksums(Algorithm),
}

/// The methods in the order the dialog lists them.
fn methods() -> Vec<Method> {
    std::iter::once(Method::Bytes).chain(Algorithm::ALL.map(Method::Checksums)).collect()
}

/// The two files to compare: two selected in the list the command ran in, or one there and one selected in the other
/// list of the window (`tab`: the tab's own list, `second`: the second list).
fn pick(selection: &[String], tab: Option<SelectionInfo>, second: Option<SelectionInfo>) -> Option<(String, String)> {
    match selection {
        [a, b] => Some((a.clone(), b.clone())),
        [a] => {
            let (tab, second) = (tab?, second?);
            let other = if tab.active { second } else { tab };
            match other.paths.as_slice() {
                [b] if b != a => Some((a.clone(), b.clone())),
                _ => None,
            }
        }
        _ => None,
    }
}

pub struct FilesJob {
    host: Host,
    /// The open "Compare files" dialog: its id and the files.
    pending: Option<(DialogId, String, String)>,
    /// The method picked last (preselected next time).
    last: usize,
    running: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    /// The comparison's job (0: none yet) and whether the user cancelled it.
    job: Arc<AtomicU64>,
    cancelled: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FilesJob {
    pub fn new(host: Host) -> FilesJob {
        let (running, stop, job, cancelled) = (Arc::default(), Arc::default(), Arc::default(), Arc::default());
        FilesJob { host, pending: None, last: 0, running, stop, job, cancelled, thread: None }
    }

    /// Runs "Compare files" for the selection of `invocation`.
    pub fn invoke(&mut self, invocation: &Invocation<'_>) {
        let host = self.host;
        let selection: Vec<String> = invocation.selection().map(str::to_owned).collect();
        let (tab, second) = if selection.len() == 1 {
            let list = |pane| ListRef { window: "", tab: 0, pane };
            (host.selection(&list(Pane::Tab)).ok(), host.selection(&list(Pane::Second)).ok())
        } else {
            (None, None)
        };
        let Some((a, b)) = pick(&selection, tab, second) else {
            let msg = "Select two files to compare – in one list, or one in each of the two lists.";
            host.show_status(&text(&host, msg, &[]), true);
            return;
        };
        if !host.setting_bool(ASK) {
            self.start(a, b, Method::Bytes);
            return;
        }
        let labels: Vec<(String, String)> = methods()
            .iter()
            .enumerate()
            .map(|(i, m)| match m {
                Method::Bytes => (i.to_string(), text(&host, "Byte by byte", &[])),
                Method::Checksums(alg) => (i.to_string(), text(&host, "{} checksums", &[alg.name()])),
            })
            .collect();
        let choices: Vec<(&str, &str)> = labels.iter().map(|(v, l)| (v.as_str(), l.as_str())).collect();
        let (title, question) = (
            text(&host, "Compare files", &[]),
            text(&host, "How should “{}” and “{}” be compared?", &[&name(&a, &b), &name(&b, &a)]),
        );
        let last = self.last.to_string();
        let method = Control { id: METHOD, kind: ControlKind::Choice(&choices), value: &last, ..Control::default() };
        let form = Form { title: &title, text: &question, controls: &[method], ..Form::default() };
        match host.show_form(&form) {
            Ok(id) => self.pending = Some((id, a, b)),
            Err(e) => host.warn(&format!("cannot show the dialog: {e}")),
        }
    }

    /// The answer of the dialog `id`: the button and the value of its control [`METHOD`].
    pub fn answered(&mut self, id: DialogId, button: Option<usize>, method: Option<&str>) {
        let Some((_, a, b)) = self.pending.take_if(|(p, ..)| *p == id) else { return };
        if button == Some(0)
            && let Some(c) = method.and_then(|m| m.parse::<usize>().ok())
            && let Some(&method) = methods().get(c)
        {
            self.last = c;
            self.start(a, b, method);
        }
    }

    /// The user cancelled the job `job`.
    pub fn cancelled(&self, job: u64) {
        if job != 0 && self.job.load(Ordering::Acquire) == job {
            self.cancelled.store(true, Ordering::Release);
        }
    }

    fn start(&mut self, a: String, b: String, method: Method) {
        let host = self.host;
        if self.running.swap(true, Ordering::AcqRel) {
            host.show_status(&text(&host, "A comparison of files is running already.", &[]), true);
            return;
        }
        if let Some(old) = self.thread.take() {
            let _ = old.join();
        }
        let (running, stop) = (self.running.clone(), self.stop.clone());
        let job = Job { id: self.job.clone(), cancelled: self.cancelled.clone() };
        let spawned = std::thread::Builder::new().name("compare files".into()).spawn(move || {
            run(&host, &stop, &job, &a, &b, method);
            running.store(false, Ordering::Release);
        });
        match spawned {
            Ok(thread) => self.thread = Some(thread),
            Err(e) => {
                self.running.store(false, Ordering::Release);
                host.error(&format!("cannot start the comparison: {e}"));
            }
        }
    }
}

impl Drop for FilesJob {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// How a file is named in messages: its name, else (both have the same name) its folder's name and its name, else
/// its whole path.
fn name(path: &str, other: &str) -> String {
    let tail = |p: &str, n: usize| -> std::path::PathBuf {
        let parts: Vec<_> = Path::new(p).components().collect();
        parts[parts.len().saturating_sub(n)..].iter().collect()
    };
    for n in 1..=2 {
        let mine = tail(path, n);
        if mine != tail(other, n) {
            return mine.to_string_lossy().into_owned();
        }
    }
    path.to_owned()
}

/// The comparison's job as the plugin's thread sees it.
struct Job {
    id: Arc<AtomicU64>,
    cancelled: Arc<AtomicBool>,
}

fn run(host: &Host, stop: &AtomicBool, job: &Job, a: &str, b: &str, method: Method) {
    let (na, nb) = (name(a, b), name(b, a));
    let title = text(host, "Compare files", &[]);
    let show = |message: &str, error: bool| {
        let level = if error { Level::Error } else { Level::Info };
        let _ = host.show_form(&Form { title: &title, text: message, level, ..Form::default() });
    };
    let sizes = std::fs::metadata(a).and_then(|ma| Ok((ma, std::fs::metadata(b)?)));
    let (ma, mb) = match sizes {
        Ok((ma, mb)) if ma.is_file() && mb.is_file() => (ma, mb),
        Ok(_) => {
            let msg = "Select two files to compare – in one list, or one in each of the two lists.";
            return host.show_status(&text(host, msg, &[]), true);
        }
        Err(e) => return show(&text(host, "Cannot compare the files: {}", &[&e.to_string()]), true),
    };
    if ma.len() != mb.len() {
        let (sa, sb) = (number(host, ma.len()), number(host, mb.len()));
        return show(&text(host, "“{}” and “{}” differ in size: {} and {} bytes.", &[&na, &nb, &sa, &sb]), false);
    }
    let total = match method {
        Method::Bytes => ma.len(),
        Method::Checksums(_) => ma.len() * 2,
    };
    job.cancelled.store(false, Ordering::Release);
    let show_job = JobShow { cancellable: true, status_bar: true };
    let progress = host.job_start(&text(host, "Comparing files", &[]), show_job).unwrap_or(0);
    job.id.store(progress, Ordering::Release);
    let mut last: Option<Instant> = None;
    let mut go_on = |done: u64| {
        if stop.load(Ordering::Relaxed) || job.cancelled.load(Ordering::Acquire) {
            return false;
        }
        if progress != 0 && last.is_none_or(|t| t.elapsed() >= UPDATE) {
            last = Some(Instant::now());
            let fraction = if total == 0 { 1.0 } else { done as f64 / total as f64 };
            let item = text(host, "{} of {}", &[&size(host, done), &size(host, total)]);
            let _ = host.job_progress(progress, Some(fraction), done, total, &item);
        }
        true
    };
    let result = match method {
        Method::Bytes => files::first_difference(Path::new(a), Path::new(b), &mut go_on).map(|at| match at {
            None => text(host, "“{}” and “{}” have the same contents ({}).", &[&na, &nb, &size(host, ma.len())]),
            Some(at) => {
                let (dec, hex) = (number(host, at), format!("0x{at:X}"));
                text(host, "“{}” and “{}” differ first at byte offset {} ({}).", &[&na, &nb, &dec, &hex])
            }
        }),
        Method::Checksums(alg) => files::checksum(Path::new(a), alg, &mut go_on).and_then(|sa| {
            let sb = files::checksum(Path::new(b), alg, &mut |done| go_on(ma.len() + done))?;
            let verdict = if sa == sb {
                text(host, "The checksums are the same: the files have the same contents.", &[])
            } else {
                text(host, "The checksums differ: the files have different contents.", &[])
            };
            Ok(format!("{}\n\n{na}:\n{sa}\n\n{nb}:\n{sb}\n\n{verdict}", alg.name()))
        }),
    };
    if progress != 0 {
        let _ = host.job_end(progress);
    }
    match result {
        Ok(message) => show(&message, false),
        Err(Stop::Cancelled) if stop.load(Ordering::Relaxed) => {}
        Err(Stop::Cancelled) => host.show_status(&text(host, "The comparison of the files was cancelled.", &[]), false),
        Err(Stop::Failed(path, e)) => show(&text(host, "Cannot read “{}”: {}", &[&path, &e]), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selected(paths: &[&str], active: bool) -> Option<SelectionInfo> {
        Some(SelectionInfo { paths: paths.iter().map(|p| p.to_string()).collect(), active, ..SelectionInfo::default() })
    }

    #[test]
    fn picks_two_files_of_one_list_or_one_of_each_list() {
        let own = |p: &[&str]| p.iter().map(|p| p.to_string()).collect::<Vec<_>>();
        let pair = |a: &str, b: &str| Some((a.to_owned(), b.to_owned()));
        assert_eq!(pick(&own(&["/a", "/b"]), None, None), pair("/a", "/b"));
        // One selected in the active list (here the tab's), one in the other list.
        assert_eq!(pick(&own(&["/a"]), selected(&["/a"], true), selected(&["/x/b"], false)), pair("/a", "/x/b"));
        assert_eq!(pick(&own(&["/b"]), selected(&["/a"], false), selected(&["/b"], true)), pair("/b", "/a"));
        // Not two files: nothing, three, or the other list with none, two or the same.
        assert_eq!(pick(&[], None, None), None);
        assert_eq!(pick(&own(&["/a", "/b", "/c"]), None, None), None);
        assert_eq!(pick(&own(&["/a"]), selected(&["/a"], true), None), None);
        assert_eq!(pick(&own(&["/a"]), selected(&["/a"], true), selected(&["/b", "/c"], false)), None);
        assert_eq!(pick(&own(&["/a"]), selected(&["/a"], true), selected(&["/a"], false)), None);
    }

    #[test]
    fn names_files_by_name_unless_both_have_the_same() {
        assert_eq!(name("/x/a.txt", "/y/b.txt"), "a.txt");
        assert_eq!(name("/x/a.txt", "/y/a.txt"), "x/a.txt");
        assert_eq!(name("/p/x/a.txt", "/q/x/a.txt"), "/p/x/a.txt");
    }
}
