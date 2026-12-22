//! The office of the office view (projects, tasks, sticky notes) and the history of its changes, one for all windows.
//! It is read on the projects file's thread right after the start, and a change is written a moment later. What
//! another filemar process wrote is joined in when this process writes and when one of its windows is activated. When
//! filemar moves or renames files, the projects follow.

use super::notices::StoreNotices;
use crate::persist::{FileNews, SharedRecord};
use filemar_core::store::{ConfigDir, StoredFile};
use filemar_fs::path::{ItemPath, LocalPath, PathCase};
use filemar_fs::rename::Rename;
use filemar_fs::transfer::Move;
use filemar_view_office::model::{History, Office};
use futures::StreamExt as _;
use gpui::{App, BorrowAppContext as _, Global};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Changes within this time are written together.
const SAVE_DELAY: Duration = Duration::from_millis(500);

pub(crate) struct OfficeStore {
    /// Empty until the file was read; what it holds is joined in then.
    office: SharedRecord<Office>,
    history: History,
}

impl Global for OfficeStore {}

impl OfficeStore {
    /// Sets the store and has the projects file in `dir` read.
    pub(crate) fn install(dir: ConfigDir, case: PathCase, cx: &mut App) {
        let (news, mut heard) = futures::channel::mpsc::unbounded();
        let office = SharedRecord::new(Office::default(), Office::default(), dir, case, news);
        office.look();
        cx.set_global(Self { office, history: History::default() });
        cx.spawn(async move |cx| {
            while let Some(news) = heard.next().await {
                cx.update(|cx| match news {
                    FileNews::Record(record) => {
                        if cx.update_global::<Self, _>(|s, _| s.office.hear(record, case)) {
                            cx.refresh_windows();
                        }
                    }
                    FileNews::Flawed(report) => StoreNotices::tell(StoredFile::Projects, &report, cx),
                });
            }
        })
        .detach();
    }

    /// Reads the file again if another filemar process wrote it (a window was activated).
    pub(crate) fn look(cx: &App) {
        cx.global::<Self>().office.look();
    }

    /// filemar moved or renamed items on this computer: the projects' files among them follow.
    pub(crate) fn follow_local(moves: &[Move<LocalPath>], cx: &mut App) {
        let item = |path: &LocalPath| ItemPath::Local(path.clone());
        let moves: Vec<_> = moves.iter().map(|m| Move { from: item(&m.from), to: item(&m.to) }).collect();
        Self::follow(&moves, cx);
    }

    /// filemar moved or renamed the items at these paths, on this computer or on servers. A path that is neither (one
    /// inside an archive) belongs to no project.
    pub(crate) fn follow_paths(moves: &[Move<PathBuf>], cx: &mut App) {
        let item = |path: &Path| crate::archive::item_path(path);
        let moves: Vec<_> =
            moves.iter().filter_map(|m| Some(Move { from: item(&m.from)?, to: item(&m.to)? })).collect();
        Self::follow(&moves, cx);
    }

    /// Items of a server's folder were renamed. (On this computer that is an undo step, which the projects follow.)
    pub(crate) fn follow_on_server(folder: &Path, renames: &[Rename], cx: &mut App) {
        let moves: Vec<_> =
            renames.iter().map(|r| Move { from: folder.join(&r.old), to: folder.join(&r.new) }).collect();
        Self::follow_paths(&moves, cx);
    }

    /// filemar moved or renamed items: the projects' files among them follow, also in the changes that can be undone.
    fn follow(moves: &[Move<ItemPath>], cx: &mut App) {
        let case = filemar_platform::current().path_case();
        let schedule = cx.update_global::<Self, _>(|s, _| {
            s.history.follow(moves, case);
            s.office.get_mut().follow(moves, case) && s.office.mark_changed()
        });
        if schedule {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(SAVE_DELAY).await;
                cx.update(|cx| cx.update_global::<Self, _>(|s, _| s.office.save()));
            })
            .detach();
        }
    }

    /// Writes what is pending and stops the file's thread (at exit).
    pub(crate) fn finish(cx: &mut App) {
        cx.update_global::<Self, _>(|s, _| s.office.finish());
    }
}
