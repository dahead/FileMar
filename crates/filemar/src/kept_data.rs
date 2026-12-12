//! Clearing what filemar keeps besides the settings (core `kept_data`): each chosen kind as a whole, by whoever
//! holds its data. What lives in the session, the settings and the tag index goes at once; the files on disk
//! (stills of videos, waveforms, thumbnails, the facts about this computer) are removed on a worker, which answers
//! with what could not be removed.

use crate::app_state::discovery::Discovery;
use crate::app_state::session_store::SessionStore;
use crate::app_state::settings_store::SettingsStore;
use crate::tag_index::{Msg, TagIndexService};
use filemar_audio::waveform::WaveformCache;
use filemar_core::kept_data::{KeptChoice, KeptData};
use filemar_core::store::StoredFile;
use gpui::App;
use std::io;

/// A kind that could not be cleared in full, and why.
pub(crate) struct ClearFailure {
    pub(crate) kind: KeptData,
    pub(crate) error: io::Error,
}

/// The kinds this system offers for clearing: every one, but the thumbnails only where filemar can reach them
/// (Windows keeps them itself).
pub(crate) fn offered() -> Vec<KeptData> {
    let thumbnails = filemar_platform::current().icons().thumbnail_cache().is_some();
    KeptData::ALL.into_iter().filter(|&kind| kind != KeptData::Thumbnails || thumbnails).collect()
}

/// Removing one kind's files, for the worker.
type RemoveFiles = Box<dyn FnOnce() -> io::Result<()> + Send>;

/// Clears the kinds of `choice`. `done` gets what could not be cleared, on a worker thread, once the files are
/// gone. Returns whether that worker started (if not, `done` is never called and the files stay).
pub(crate) fn clear(choice: &KeptChoice, done: impl FnOnce(Vec<ClearFailure>) + Send + 'static, cx: &mut App) -> bool {
    let platform = filemar_platform::current();
    let mut files: Vec<(KeptData, RemoveFiles)> = Vec::new();
    for kind in choice.kinds() {
        match kind {
            KeptData::History => {
                SessionStore::change(cx, |session| session.forget_history());
                SessionStore::save(cx);
            }
            KeptData::ColumnWidths => {
                let views = crate::app::views::registry().specs();
                SettingsStore::change_if(cx, |settings| {
                    // Every view is asked: `any` must not cut the round short.
                    let forgot = views.iter().filter_map(|spec| spec.forget_widths).map(|f| f(&mut settings.views));
                    forgot.fold(false, |any, some| any | some)
                });
            }
            KeptData::FolderViews => SettingsStore::change(cx, |settings| settings.list.forget_looks()),
            KeptData::TagIndex => TagIndexService::get(cx).send(Msg::Clear),
            KeptData::ViewData => files.push((
                kind,
                Box::new(move || {
                    let stills = platform.videos().storyboard_cache().map_or(Ok(()), |cache| cache.clear());
                    let waves = WaveformCache::kept().map_or(Ok(()), |cache| cache.clear());
                    stills.and(waves)
                }),
            )),
            KeptData::Thumbnails => files.push((
                kind,
                Box::new(move || platform.icons().thumbnail_cache().map_or(Ok(()), |cache| cache.clear())),
            )),
            KeptData::MachineFacts => {
                let file = Discovery::get(cx).config_dir().file(StoredFile::MachineCache);
                files.push((
                    kind,
                    Box::new(move || match std::fs::remove_file(file) {
                        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                        _ => Ok(()),
                    }),
                ));
            }
        }
    }
    filemar_ui_base::worker::spawn("clear-data", move || {
        let failures = files.into_iter().filter_map(|(kind, remove)| {
            let error = remove().err()?;
            Some(ClearFailure { kind, error })
        });
        done(failures.collect());
    })
}
