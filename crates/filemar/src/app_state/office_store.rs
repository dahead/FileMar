//! The office of the office view (projects, tasks, sticky notes) and the history of its changes, one for all windows.
//! It is read on the projects file's thread right after the start, and a change is written a moment later. What
//! another filemar process wrote is joined in when this process writes and when one of its windows is activated. When
//! filemar moves or renames files, the projects follow. The office view changes the office through [`KEEPER`].

use super::notices::StoreNotices;
use crate::persist::{FileNews, SharedRecord};
use filemar_core::store::{ConfigDir, StoredFile};
use filemar_fs::path::{ItemPath, LocalPath, PathCase};
use filemar_fs::rename::Rename;
use filemar_fs::transfer::Move;
use filemar_view_office::keeper::{OfficeKeeper, set_keeper};
use filemar_view_office::model::{ChangeId, History, Office};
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
    /// Goes up with every change of the office.
    version: u64,
}

impl Global for OfficeStore {}

impl OfficeStore {
    /// Sets the store and has the projects file in `dir` read.
    pub(crate) fn install(dir: ConfigDir, case: PathCase, cx: &mut App) {
        let (news, mut heard) = futures::channel::mpsc::unbounded();
        let office = SharedRecord::new(Office::default(), Office::default(), dir, case, news);
        office.look();
        cx.set_global(Self { office, history: History::default(), version: 0 });
        set_keeper(&KEEPER, cx);
        cx.spawn(async move |cx| {
            while let Some(news) = heard.next().await {
                cx.update(|cx| match news {
                    FileNews::Record(record) => {
                        if cx.update_global::<Self, _>(|s, _| s.office.hear(record, case)) {
                            Self::changed(cx);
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
        let followed = cx.update_global::<Self, _>(|s, _| {
            s.history.follow(moves, case);
            s.office.get_mut().follow(moves, case)
        });
        if followed {
            Self::changed_here(cx);
        }
    }

    /// The office is another one now: the windows that show it follow.
    fn changed(cx: &mut App) {
        cx.update_global::<Self, _>(|s, _| s.version += 1);
        cx.refresh_windows();
    }

    /// This process changed the office: it is written a moment later.
    fn changed_here(cx: &mut App) {
        Self::changed(cx);
        if cx.update_global::<Self, _>(|s, _| s.office.mark_changed()) {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(SAVE_DELAY).await;
                cx.update(|cx| cx.update_global::<Self, _>(|s, _| s.office.save()));
            })
            .detach();
        }
    }

    /// Goes one step through the history with `step`; returns whether there was one.
    fn step(step: fn(&mut History, &mut Office, PathCase) -> bool, cx: &mut App) -> bool {
        let case = filemar_platform::current().path_case();
        let stepped = cx.update_global::<Self, _>(|s, _| step(&mut s.history, s.office.get_mut(), case));
        if stepped {
            Self::changed_here(cx);
        }
        stepped
    }

    /// Writes what is pending and stops the file's thread (at exit).
    pub(crate) fn finish(cx: &mut App) {
        cx.update_global::<Self, _>(|s, _| s.office.finish());
    }
}

/// The keeper of the office for the office view.
static KEEPER: StoreKeeper = StoreKeeper;

struct StoreKeeper;

impl OfficeKeeper for StoreKeeper {
    fn office<'a>(&self, cx: &'a App) -> &'a Office {
        cx.global::<OfficeStore>().office.get()
    }

    fn version(&self, cx: &App) -> u64 {
        cx.global::<OfficeStore>().version
    }

    fn change(&self, id: ChangeId, f: &mut dyn FnMut(&mut Office), cx: &mut App) {
        let changed = cx.update_global::<OfficeStore, _>(|s, _| {
            let before = s.office.get().clone();
            f(s.office.get_mut());
            let changed = before != *s.office.get();
            s.history.record(id, before, s.office.get());
            changed
        });
        if changed {
            OfficeStore::changed_here(cx);
        }
    }

    fn undo(&self, cx: &mut App) -> bool {
        OfficeStore::step(History::undo, cx)
    }

    fn redo(&self, cx: &mut App) -> bool {
        OfficeStore::step(History::redo, cx)
    }
}
