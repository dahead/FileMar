//! The settings backup's state: exporting the settings to a file and replacing them with an exported file. The file
//! is chosen in the system's file dialog; reading and writing run on a worker, the answer comes back as a
//! [`Msg::Backup`]. The current settings are replaced only after a question, and a copy of them is kept next to
//! `settings.toml`.

use super::super::msg::{BackupDone as Done, Msg, TransferFailure};
use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use filemar_core::settings::{LeftOut, Settings};
use filemar_i18n::{t, tf};
use filemar_ui_base::notice::{Notice, Shown};
use futures::channel::mpsc::UnboundedSender;
use gpui::{App, PathPromptOptions};
use std::path::{Path, PathBuf};

/// The copy of the settings an import replaces, in the config folder.
pub(crate) const BEFORE_IMPORT: &str = "settings.before-import.toml";

/// The file name the export dialog suggests.
const EXPORT_NAME: &str = "filemar-settings.toml";

/// An import that waits for the user's answer.
struct Replace {
    settings: Box<Settings>,
    /// The file read.
    from: PathBuf,
    /// The values this version could not read.
    left_out: LeftOut,
}

#[derive(Default)]
pub(crate) struct Backup {
    /// A file dialog or a worker is busy.
    running: bool,
    question: Option<Replace>,
    /// The last result.
    message: Option<Shown>,
}

impl Backup {
    /// A file dialog or a worker is busy, or the question waits.
    pub(crate) fn busy(&self) -> bool {
        self.running || self.question.is_some()
    }

    /// The import waiting for the question's answer: the file and the values this version could not read.
    pub(crate) fn question(&self) -> Option<(&Path, &LeftOut)> {
        self.question.as_ref().map(|q| (q.from.as_path(), &q.left_out))
    }

    /// The last result.
    pub(crate) fn message(&self) -> Option<&Shown> {
        self.message.as_ref()
    }

    /// The user said no to replacing the settings.
    pub(crate) fn cancel_question(&mut self) {
        self.question = None;
    }

    /// Asks where to save `settings` and writes them there.
    pub(crate) fn export(&mut self, settings: Settings, tx: UnboundedSender<Msg>, cx: &mut App) {
        self.start();
        let home = std::env::home_dir().unwrap_or_default();
        let chosen = cx.prompt_for_new_path(&home, Some(EXPORT_NAME));
        cx.spawn(async move |_| {
            let path = match chosen.await {
                Ok(Ok(Some(path))) => path,
                Ok(Err(e)) => return send(&tx, dialog_failed(e)),
                _ => return send(&tx, Done::Canceled),
            };
            filemar_ui_base::worker::spawn("settings-export", move || {
                let done = match settings.export(&path) {
                    Ok(()) => Done::Exported(path),
                    Err(e) => Done::Failed(TransferFailure::File(e)),
                };
                send(&tx, done);
            });
        })
        .detach();
    }

    /// Asks for an exported file and reads it; the question to replace the settings follows.
    pub(crate) fn import(&mut self, tx: UnboundedSender<Msg>, cx: &mut App) {
        self.start();
        let case = filemar_platform::current().path_case();
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t("prefs.import").into()),
        };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn(async move |_| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(e)) => return send(&tx, dialog_failed(e)),
                _ => None,
            };
            let Some(path) = path else { return send(&tx, Done::Canceled) };
            filemar_ui_base::worker::spawn("settings-import", move || {
                let done = match Settings::import(&path, case) {
                    Ok((mut settings, left_out)) => {
                        settings.list.map_modes(|mode| crate::app::views::registry().known(mode));
                        Done::Read { settings: Box::new(settings), from: path, left_out }
                    }
                    Err(e) => Done::Failed(TransferFailure::Import(e)),
                };
                send(&tx, done);
            });
        })
        .detach();
    }

    fn start(&mut self) {
        self.running = true;
        self.message = None;
    }

    /// The user said yes to replacing the settings; `current` are the settings in use.
    pub(crate) fn replace(&mut self, current: Settings, tx: UnboundedSender<Msg>, cx: &mut App) {
        let Some(Replace { settings, from, .. }) = self.question.take() else { return };
        self.running = true;
        let copy = Discovery::get(cx).config_dir().join(BEFORE_IMPORT);
        filemar_ui_base::worker::spawn("settings-import", move || {
            // No copy, no import: the current settings would be gone for good.
            let done = match current.export(&copy) {
                Ok(()) => Done::Imported { settings, from, kept_copy: copy },
                Err(e) => Done::Failed(TransferFailure::File(e)),
            };
            send(&tx, done);
        });
    }

    /// A file dialog or a worker finished. Returns true when settings were imported.
    pub(crate) fn done(&mut self, done: Done, cx: &mut App) -> bool {
        self.running = false;
        let imported = matches!(done, Done::Imported { .. });
        let notice = match done {
            Done::Exported(path) => Some(Notice::info(tf!("prefs.saved", path.display()))),
            Done::Read { settings, from, left_out } => {
                self.question = Some(Replace { settings, from, left_out });
                None
            }
            Done::Imported { settings, from, kept_copy } => {
                SettingsStore::change(cx, |s| *s = *settings);
                cx.refresh_windows();
                Some(Notice::info(tf!("prefs.settings_use_now_previous", from.display(), kept_copy.display())))
            }
            Done::Failed(e) => Some(Notice::error(tf!("common.did_not_work", e))),
            Done::Canceled => None,
        };
        self.message = notice.as_ref().map(Notice::shown);
        imported
    }
}

fn send(tx: &UnboundedSender<Msg>, done: Done) {
    let _ = tx.unbounded_send(Msg::Backup(done));
}

fn dialog_failed(e: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Done {
    Done::Failed(TransferFailure::FileDialog(e.into()))
}
