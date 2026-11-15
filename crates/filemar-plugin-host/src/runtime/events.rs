//! Events for a plugin: what the host keeps up to date from them, and their delivery – each as a struct of its
//! own to a plugin of API 0.9, all in one `FmEvent` to a plugin built for 0.8.

use super::worker::Running;
use crate::protocol::Event;
use filemar_plugin_api::abi::{
    self, EVENT_PATHS_MAX, FmAppEvent, FmDialogChangedEvent, FmDialogEvent, FmEvent, FmFolderEvent, FmJobEndedEvent,
    FmJobEvent, FmJobProgressEvent, FmLanguageEvent, FmNodeReleasedEvent, FmSelectionEvent, FmSettingEvent, FmStr,
    FmStrList, FmTabEvent, FmTheme,
};
use std::ffi::c_void;

/// The first minor version whose plugins get each event as a struct of its own.
const FIRST_MINOR: u16 = 9;

/// Updates what the host keeps for the plugin (theme, language, settings, cancelled work), then hands `event`
/// to the plugin if it subscribed to it (answers always); false if it has no event handler.
pub(super) fn deliver(running: &Running, event: &Event) -> bool {
    let ctx = &running.context;
    match event {
        Event::Theme(theme) => ctx.set_theme(*theme),
        Event::Language(language) => ctx.set_language(language),
        Event::Setting { id, value } => ctx.set_setting_value(id.clone(), value.clone()),
        Event::ProgressCancelled(id) => ctx.cancel_progress(*id),
        Event::JobCancelled(job) => ctx.close_job(*job),
        Event::Operation { id, .. } => ctx.end_started(*id),
        _ => {}
    }
    if !event.always() && !ctx.subscribed_to(event.flag()) {
        return running.api.event.is_some() || running.api.on_event.is_some();
    }
    if ctx.api_minor() >= FIRST_MINOR { deliver_struct(running, event) } else { deliver_all_in_one(running, event) }
}

/// More names or paths than the API allows say as little as none: the plugin reads the folder or the selection.
fn listed(all: &[String]) -> Vec<FmStr> {
    if all.len() > EVENT_PATHS_MAX { Vec::new() } else { all.iter().map(|p| FmStr::new(p)).collect() }
}

/// API 0.9: the event's own struct with its kind.
fn deliver_struct(running: &Running, event: &Event) -> bool {
    let Some(handler) = running.api.on_event else { return false };
    let send = |kind: u32, raw: *const c_void| {
        // SAFETY: a live plugin table; the struct `raw` points to and everything in it live for the call; calls
        // are serialized because only this thread calls the plugin.
        unsafe { handler(running.api.plugin, kind, raw) };
        true
    };
    macro_rules! hand {
        ($kind:expr, $raw:expr) => {{
            let raw = $raw;
            send($kind, (&raw const raw).cast())
        }};
    }
    match event {
        Event::Folder { folder, reason, names } => {
            let names = listed(names);
            hand!(
                abi::EVENT_FOLDER,
                FmFolderEvent {
                    size: size_of::<FmFolderEvent>(),
                    folder: FmStr::new(folder),
                    reason: *reason,
                    names: FmStrList::new(&names),
                }
            )
        }
        Event::Selection { window, tab, pane, folder, count, paths, focused } => {
            let paths = listed(paths);
            hand!(
                abi::EVENT_SELECTION,
                FmSelectionEvent {
                    size: size_of::<FmSelectionEvent>(),
                    window: FmStr::new(window),
                    tab: *tab,
                    pane: *pane,
                    folder: FmStr::new(folder),
                    count: *count,
                    paths: FmStrList::new(&paths),
                    focused: FmStr::new(focused),
                }
            )
        }
        Event::Tab { window, tab, folder } => hand!(
            abi::EVENT_TAB,
            FmTabEvent {
                size: size_of::<FmTabEvent>(),
                window: FmStr::new(window),
                tab: *tab,
                folder: FmStr::new(folder),
            }
        ),
        Event::Theme(theme) => hand!(
            abi::EVENT_THEME,
            FmTheme {
                size: size_of::<FmTheme>(),
                dark: u32::from(theme.dark),
                window: theme.window,
                content: theme.content,
                layer: theme.layer,
                text: theme.text,
                text_secondary: theme.text_secondary,
                accent: theme.accent,
                divider: theme.divider,
                error: theme.error,
                warning: theme.warning,
                success: theme.success,
            }
        ),
        Event::Language(language) => hand!(
            abi::EVENT_LANGUAGE,
            FmLanguageEvent { size: size_of::<FmLanguageEvent>(), language: FmStr::new(language) }
        ),
        Event::App(reason) => hand!(abi::EVENT_APP, FmAppEvent { size: size_of::<FmAppEvent>(), reason: *reason }),
        Event::Dialog { id, button, values, .. } => {
            let ids: Vec<FmStr> = values.iter().map(|(control, _)| FmStr::new(control)).collect();
            let values: Vec<FmStr> = values.iter().map(|(_, value)| FmStr::new(value)).collect();
            hand!(
                abi::EVENT_DIALOG,
                FmDialogEvent {
                    size: size_of::<FmDialogEvent>(),
                    dialog: *id,
                    button: *button,
                    ids: FmStrList::new(&ids),
                    values: FmStrList::new(&values),
                }
            )
        }
        Event::DialogChanged { id, field, value } => hand!(
            abi::EVENT_DIALOG_CHANGED,
            FmDialogChangedEvent {
                size: size_of::<FmDialogChangedEvent>(),
                dialog: *id,
                control: FmStr::new(field),
                value: FmStr::new(value),
            }
        ),
        Event::Setting { id, value } => hand!(
            abi::EVENT_SETTING,
            FmSettingEvent { size: size_of::<FmSettingEvent>(), id: FmStr::new(id), value: FmStr::new(value) }
        ),
        // The plugin's own work and the requests of filemar are jobs alike.
        Event::ProgressCancelled(job) | Event::JobCancelled(job) => job_event(&send, abi::EVENT_JOB_CANCELLED, *job),
        Event::JobPaused(job) => job_event(&send, abi::EVENT_JOB_PAUSED, *job),
        Event::JobResumed(job) => job_event(&send, abi::EVENT_JOB_RESUMED, *job),
        Event::OperationProgress { id, fraction, text, done_bytes, total_bytes } => hand!(
            abi::EVENT_JOB_PROGRESS,
            FmJobProgressEvent {
                size: size_of::<FmJobProgressEvent>(),
                job: *id,
                fraction: if fraction.is_finite() { *fraction } else { -1.0 },
                done: *done_bytes,
                total: *total_bytes,
                item: FmStr::new(text),
            }
        ),
        Event::Operation { id, result, text } => {
            let errors: Vec<FmStr> = text.lines().filter(|line| !line.is_empty()).map(FmStr::new).collect();
            hand!(
                abi::EVENT_JOB_ENDED,
                FmJobEndedEvent {
                    size: size_of::<FmJobEndedEvent>(),
                    job: *id,
                    result: *result,
                    errors: FmStrList::new(&errors),
                }
            )
        }
        Event::NodeReleased { path } => hand!(
            abi::EVENT_NODE_RELEASED,
            FmNodeReleasedEvent { size: size_of::<FmNodeReleasedEvent>(), path: FmStr::new(path) }
        ),
        Event::SurfaceShown { .. }
        | Event::SurfaceHidden { .. }
        | Event::SurfaceChanged { .. }
        | Event::SurfaceButton { .. }
        | Event::SurfaceSelection { .. }
        | Event::Canvas(_) => super::surface_events::deliver(event, &send).unwrap_or(false),
    }
}

fn job_event(send: &dyn Fn(u32, *const c_void) -> bool, kind: u32, job: u64) -> bool {
    let raw = FmJobEvent { size: size_of::<FmJobEvent>(), job };
    send(kind, (&raw const raw).cast())
}

/// API 0.8: every event in one `FmEvent`.
fn deliver_all_in_one(running: &Running, event: &Event) -> bool {
    let Some(handler) = running.api.event else { return false };
    let mut raw = FmEvent {
        size: size_of::<FmEvent>(),
        kind: event.flag(),
        reason: 0,
        folder: FmStr::EMPTY,
        window: FmStr::EMPTY,
        tab: 0,
        id: 0,
        value: 0,
        choice: -1,
        text: FmStr::EMPTY,
        name: FmStr::EMPTY,
        paths: FmStrList::EMPTY,
        pane: 0,
        fraction: 0.0,
        done_bytes: 0,
        total_bytes: 0,
    };
    let paths: Vec<FmStr>;
    match event {
        Event::Folder { folder, reason, names } => {
            paths = listed(names);
            (raw.folder, raw.reason, raw.paths) = (FmStr::new(folder), *reason, FmStrList::new(&paths));
        }
        Event::Selection { window, tab, pane, folder, count, paths: selected, focused } => {
            paths = listed(selected);
            (raw.window, raw.tab, raw.pane) = (FmStr::new(window), *tab, *pane);
            raw.value = i64::try_from(*count).unwrap_or(i64::MAX);
            (raw.folder, raw.paths, raw.text) = (FmStr::new(folder), FmStrList::new(&paths), FmStr::new(focused));
        }
        Event::Tab { window, tab, folder } => {
            (raw.window, raw.tab, raw.folder) = (FmStr::new(window), *tab, FmStr::new(folder));
        }
        Event::Theme(_) => {}
        Event::Language(language) => raw.text = FmStr::new(language),
        Event::App(reason) => raw.reason = *reason,
        Event::Dialog { id, button, text, choice, .. } => {
            (raw.id, raw.value, raw.text, raw.choice) = (*id, *button, FmStr::new(text), *choice);
        }
        Event::Operation { id, result, text } => (raw.id, raw.reason, raw.text) = (*id, *result, FmStr::new(text)),
        Event::OperationProgress { id, fraction, text, done_bytes, total_bytes } => {
            (raw.id, raw.fraction, raw.text) =
                (*id, if fraction.is_finite() { *fraction } else { -1.0 }, FmStr::new(text));
            (raw.done_bytes, raw.total_bytes) = (*done_bytes, *total_bytes);
        }
        Event::ProgressCancelled(id) => raw.id = *id,
        Event::Setting { id, value } => (raw.name, raw.text) = (FmStr::new(id), FmStr::new(value)),
        Event::DialogChanged { id, field, value } => {
            (raw.id, raw.name, raw.text) = (*id, FmStr::new(field), FmStr::new(value));
        }
        Event::JobCancelled(job) | Event::JobPaused(job) | Event::JobResumed(job) => raw.id = *job,
        Event::NodeReleased { path } => raw.folder = FmStr::new(path),
        // Surfaces are of API 0.9: a plugin of 0.8 has none.
        Event::SurfaceShown { .. }
        | Event::SurfaceHidden { .. }
        | Event::SurfaceChanged { .. }
        | Event::SurfaceButton { .. }
        | Event::SurfaceSelection { .. }
        | Event::Canvas(_) => return false,
    }
    // SAFETY: a live plugin table; `raw` and every string it points to live for the call; calls are serialized
    // because only this thread calls the plugin.
    unsafe { handler(running.api.plugin, &raw) };
    true
}
