//! Events for a plugin: what the host keeps up to date from them, and their delivery – each as a struct of its
//! own, with its kind.

use super::worker::Running;
use crate::protocol::Event;
use filemar_plugin_api::abi::{
    self, EVENT_PATHS_MAX, FmAppEvent, FmDialogChangedEvent, FmDialogEvent, FmFolderEvent, FmJobEndedEvent, FmJobEvent,
    FmJobProgressEvent, FmLanguageEvent, FmNodeReleasedEvent, FmSelectionEvent, FmSettingEvent, FmStr, FmStrList,
    FmTabEvent, FmTheme,
};
use std::ffi::c_void;

/// Updates what the host keeps for the plugin (theme, language, settings, cancelled work), then hands `event`
/// to the plugin if it subscribed to it (answers always); false if it has no event handler.
pub(super) fn deliver(running: &Running, event: &Event) -> bool {
    let ctx = &running.context;
    match event {
        Event::Theme(theme) => ctx.set_theme(*theme),
        Event::Language(language) => ctx.set_language(language),
        Event::Setting { id, value } => ctx.set_setting_value(id.clone(), value.clone()),
        Event::JobCancelled(job) => ctx.close_job(*job),
        Event::JobEnded { job, .. } => ctx.end_started(*job),
        _ => {}
    }
    if !event.always() && !ctx.subscribed_to(event.flag()) {
        return running.api.on_event.is_some();
    }
    deliver_struct(running, event)
}

/// More names or paths than the API allows say as little as none: the plugin reads the folder or the selection.
fn listed(all: &[String]) -> Vec<FmStr> {
    if all.len() > EVENT_PATHS_MAX { Vec::new() } else { all.iter().map(|p| FmStr::new(p)).collect() }
}

/// The event's own struct with its kind.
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
        Event::JobCancelled(job) => job_event(&send, abi::EVENT_JOB_CANCELLED, *job),
        Event::JobPaused(job) => job_event(&send, abi::EVENT_JOB_PAUSED, *job),
        Event::JobResumed(job) => job_event(&send, abi::EVENT_JOB_RESUMED, *job),
        Event::JobProgress { job, fraction, item, done, total } => hand!(
            abi::EVENT_JOB_PROGRESS,
            FmJobProgressEvent {
                size: size_of::<FmJobProgressEvent>(),
                job: *job,
                fraction: if fraction.is_finite() { *fraction } else { -1.0 },
                done: *done,
                total: *total,
                item: FmStr::new(item),
            }
        ),
        Event::JobEnded { job, result, errors } => {
            let errors: Vec<FmStr> = errors.lines().filter(|line| !line.is_empty()).map(FmStr::new).collect();
            hand!(
                abi::EVENT_JOB_ENDED,
                FmJobEndedEvent {
                    size: size_of::<FmJobEndedEvent>(),
                    job: *job,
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
