//! Events for a plugin and the theme they carry.

use filemar_core::secret::Secret;
use serde::{Deserialize, Serialize};

/// An event for a plugin; see `filemar_plugin_api::abi::events`. Theme, language and setting events also update
/// what the host keeps for the plugin.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Event {
    /// `reason`: `FOLDER_*`; `names`: the items that changed (`FOLDER_CHANGED`; empty: not known).
    Folder {
        folder: String,
        reason: u32,
        names: Vec<String>,
    },
    /// `pane`: `PANE_TAB` / `PANE_SECOND`; `count`: selected items; `paths`: empty when more than
    /// `EVENT_PATHS_MAX`; `focused` empty: none.
    Selection {
        window: String,
        tab: u64,
        pane: u32,
        folder: String,
        count: u64,
        paths: Vec<String>,
        focused: String,
    },
    Tab {
        window: String,
        tab: u64,
        folder: String,
    },
    Theme(Theme),
    Language(String),
    /// `APP_*`.
    App(u32),
    /// `button`: -1 for none (cancelled); `values`: the form's `(control id, value)`, overwritten when dropped
    /// (passwords among them).
    Dialog {
        id: u64,
        button: i64,
        values: Vec<(String, Secret)>,
    },
    /// A live field of an open form changed.
    DialogChanged {
        id: u64,
        field: String,
        value: Secret,
    },
    /// A file operation the plugin asked for ended; `result`: `RESULT_*`, `errors`: one line per item that failed.
    JobEnded {
        job: u64,
        result: u32,
        errors: String,
    },
    /// A file operation the plugin asked for made progress; `fraction` below 0: unknown; `item`: the current item.
    JobProgress {
        job: u64,
        fraction: f64,
        item: String,
        done: u64,
        total: u64,
    },
    Setting {
        id: String,
        value: String,
    },
    /// filemar no longer waits for the answer of the job, or the user cancelled the plugin's own work.
    JobCancelled(u64),
    /// The user paused / resumed the job (API 0.9).
    JobPaused(u64),
    JobResumed(u64),
    /// No list shows or holds the children of the container `path` any more (API 0.9).
    NodeReleased {
        path: String,
    },
    /// A surface of the plugin shows in `window` next to the list that shows `folder` (API 0.9).
    SurfaceShown {
        surface: String,
        window: String,
        folder: String,
    },
    /// No window shows the surface any more.
    SurfaceHidden {
        surface: String,
    },
    /// The user changed a control of a widget surface in `window`; `value` may be a password.
    SurfaceChanged {
        surface: String,
        window: String,
        control: String,
        value: Secret,
    },
    /// The user pressed a button of a widget surface; `values`: every control's `(id, value)`.
    SurfaceButton {
        surface: String,
        window: String,
        button: String,
        values: Vec<(String, Secret)>,
    },
    /// The selection of a node surface changed: the selected nodes' paths and the focused one (empty: none).
    SurfaceSelection {
        surface: String,
        window: String,
        paths: Vec<String>,
        focused: String,
    },
    /// The input, size, focus, visibility or motion of a canvas surface.
    Canvas(super::CanvasEvent),
}

impl Event {
    /// The `EVENT_*` flag of the event; of a canvas's event its `EVENT_CANVAS_*` kind, which is no flag.
    pub fn flag(&self) -> u32 {
        use filemar_plugin_api::abi::*;
        match self {
            Event::Folder { .. } => EVENT_FOLDER,
            Event::Selection { .. } => EVENT_SELECTION,
            Event::Tab { .. } => EVENT_TAB,
            Event::Theme(_) => EVENT_THEME,
            Event::Language(_) => EVENT_LANGUAGE,
            Event::App(_) => EVENT_APP,
            Event::Dialog { .. } => EVENT_DIALOG,
            Event::DialogChanged { .. } => EVENT_DIALOG_CHANGED,
            Event::JobEnded { .. } => EVENT_JOB_ENDED,
            Event::JobProgress { .. } => EVENT_JOB_PROGRESS,
            Event::Setting { .. } => EVENT_SETTING,
            Event::JobCancelled(_) => EVENT_JOB_CANCELLED,
            Event::JobPaused(_) => EVENT_JOB_PAUSED,
            Event::JobResumed(_) => EVENT_JOB_RESUMED,
            Event::NodeReleased { .. } => EVENT_NODE_RELEASED,
            Event::SurfaceShown { .. } => EVENT_SURFACE_SHOWN,
            Event::SurfaceHidden { .. } => EVENT_SURFACE_HIDDEN,
            Event::SurfaceChanged { .. } => EVENT_SURFACE_CHANGED,
            Event::SurfaceButton { .. } => EVENT_SURFACE_BUTTON,
            Event::SurfaceSelection { .. } => EVENT_SURFACE_SELECTION,
            // No flag: a kind of its own.
            Event::Canvas(event) => event.input.kind(),
        }
    }

    /// Answers, settings and surface events reach the plugin without a subscription.
    pub fn always(&self) -> bool {
        matches!(self, Event::Canvas(_)) || self.flag() & filemar_plugin_api::abi::EVENT_ALL == 0
    }
}

/// See `filemar_plugin_api::abi::FmTheme` (colors `0xAARRGGBB`).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Theme {
    pub dark: bool,
    pub window: u32,
    pub content: u32,
    pub layer: u32,
    pub text: u32,
    pub text_secondary: u32,
    pub accent: u32,
    pub divider: u32,
    pub error: u32,
    pub warning: u32,
    pub success: u32,
}
