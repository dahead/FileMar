//! What the plugins say on the side: their log lines (Settings → Plugins shows them) and the commands that run (a
//! failed one names the error logged during it). Kept behind a `RefCell`, so taking a log line or a finished call
//! does not change the shared state – that would build every window's bars and wake every list
//! ([`super::pump`]). The settings window follows the logs through the [`LogsChanged`] global.

use super::{Notice, Plugins};
use filemar_plugin_host::client::{CallId, HostEvent, LogLevel};
use std::cell::Ref;
use std::collections::{HashMap, VecDeque};

/// Log lines kept per plugin (shown in Settings → Plugins).
pub const LOG_LINES: usize = 200;

/// One line of a plugin's log.
#[derive(Clone, Debug)]
pub struct LogLine {
    pub level: LogLevel,
    pub text: String,
}

/// Set when plugins logged (observed by the settings window only).
pub struct LogsChanged;

impl gpui::Global for LogsChanged {}

/// A command that runs: the window it was run from, its plugin and title, and how many lines the plugin had logged
/// when it started (for the failure message).
pub(super) struct Call {
    pub window: String,
    pub plugin: String,
    pub title: String,
    pub logged: u64,
}

/// A plugin's newest log lines.
#[derive(Default)]
pub(super) struct Log {
    pub lines: VecDeque<LogLine>,
    /// Lines written since the start, including those dropped.
    pub written: u64,
}

#[derive(Default)]
pub(super) struct Journal {
    pub logs: HashMap<String, Log>,
    pub calls: HashMap<CallId, Call>,
}

impl Journal {
    fn push(&mut self, plugin: String, level: LogLevel, text: String) {
        if matches!(level, LogLevel::Error | LogLevel::Warn) {
            eprintln!("plugin {plugin}: {text}");
        }
        let log = self.logs.entry(plugin).or_default();
        if log.lines.len() == LOG_LINES {
            log.lines.pop_front();
        }
        log.lines.push_back(LogLine { level, text });
        log.written += 1;
    }

    /// The newest error `plugin` logged after its `logged`-th line.
    fn error_since(&self, plugin: &str, logged: u64) -> Option<String> {
        let log = self.logs.get(plugin)?;
        let new = usize::try_from(log.written - logged).unwrap_or(usize::MAX);
        log.lines.iter().rev().take(new).find(|l| l.level == LogLevel::Error).map(|l| l.text.clone())
    }
}

impl Plugins {
    pub(super) fn journal(&self) -> std::cell::RefMut<'_, Journal> {
        self.journal.borrow_mut()
    }

    /// The log of plugin `id`, oldest line first.
    pub fn log(&self, id: &str) -> Ref<'_, VecDeque<LogLine>> {
        Ref::map(self.journal.borrow(), |j| j.logs.get(id).map_or(&EMPTY_LOG, |l| &l.lines))
    }

    /// Adds a line to `plugin`'s log.
    pub fn push_log(&self, plugin: String, level: LogLevel, text: String) {
        self.journal().push(plugin, level, text);
    }

    /// Records a command that runs (see [`Self::call_done`]).
    pub(super) fn call_started(&self, call: CallId, window: &str, plugin: &str, title: &str) {
        let mut journal = self.journal();
        let logged = journal.logs.get(plugin).map_or(0, |l| l.written);
        let call_info = Call { window: window.to_owned(), plugin: plugin.to_owned(), title: title.to_owned(), logged };
        journal.calls.insert(call, call_info);
    }

    /// A command ended; a failed one is reported in its window, with the error the plugin logged meanwhile.
    pub(super) fn call_done(&self, call: CallId, ok: bool) -> Option<Notice> {
        let mut journal = self.journal();
        let call = journal.calls.remove(&call)?;
        if ok {
            return None;
        }
        let text = match journal.error_since(&call.plugin, call.logged) {
            Some(reason) => filemar_core::tf!("“{}” failed: {}", call.title, reason),
            None => filemar_core::tf!("“{}” failed.", call.title),
        };
        Some(Notice::CallFailed { window: call.window, text })
    }

    /// Takes the events that leave the shared state as it is (log lines, finished calls, queries and actions);
    /// hands every other event back for [`Self::apply`]. `logged` is set when a line was logged.
    pub fn take_quiet(&self, event: HostEvent, logged: &mut bool) -> Taken {
        match event {
            HostEvent::Log { plugin, level, text } => {
                self.push_log(plugin, level, text);
                *logged = true;
                Taken::Quiet(None)
            }
            HostEvent::CallDone { call, ok } => Taken::Quiet(self.call_done(call, ok)),
            HostEvent::Query { plugin, query, request } => Taken::Quiet(Some(Notice::Query { plugin, query, request })),
            HostEvent::Action { plugin, action } => Taken::Quiet(Some(Notice::Action { plugin, action })),
            HostEvent::QueryDropped { query } => {
                super::queries::dropped(query);
                Taken::Quiet(None)
            }
            other => Taken::Loud(other),
        }
    }
}

/// What [`Plugins::take_quiet`] did with an event.
pub enum Taken {
    /// Taken, without changing the shared state; what the user should learn about it.
    Quiet(Option<Notice>),
    /// For [`Plugins::apply`].
    Loud(HostEvent),
}

static EMPTY_LOG: VecDeque<LogLine> = VecDeque::new();
