//! Counts the changed files of all projects for the calendar ([`changed_files`]). A worker reads the folders again now
//! and then while the office is to be seen ([`look_again`]); one count serves all windows.

use crate::keeper::keeper;
use crate::model::{ChangedFiles, Places};
use filemar_fs::control::Control;
use filemar_fs::day::Day;
use filemar_fs::listing::{DirReader, ItemMeta, stat_std};
use filemar_fs::path::LocalPath;
use filemar_fs::search::{SearchOptions, walk};
use filemar_view::view_host::ViewHost;
use gpui::{App, Global};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// When the folders are read again.
enum Reading {
    /// A worker reads them.
    Runs,
    /// Not before this time.
    Rests(Instant),
}

#[derive(Default)]
struct Counted {
    files: Rc<ChangedFiles>,
    /// What was read, or is being read.
    places: Places,
    reading: Option<Reading>,
}

impl Global for Counted {}

/// The number of files last changed on each day, as far as it is known.
pub(crate) fn changed_files(cx: &App) -> Rc<ChangedFiles> {
    cx.try_global::<Counted>().map(|counted| counted.files.clone()).unwrap_or_default()
}

/// Reads the projects' folders on a worker if they changed or were not read for a while.
pub(crate) fn look_again(host: &'static dyn ViewHost, cx: &mut App) {
    /// How long a count is good at least.
    const REST: Duration = Duration::from_secs(5 * 60);
    /// Reading large folders takes at most one part in this many of the time.
    const SHARE: u32 = 30;
    let places = Places::of(keeper(cx).office(cx).projects(), host.path_case());
    let counted = cx.default_global::<Counted>();
    let is_due = match counted.reading {
        None => true,
        Some(Reading::Runs) => false,
        Some(Reading::Rests(until)) => places != counted.places || Instant::now() >= until,
    };
    if !is_due {
        return;
    }
    counted.reading = Some(Reading::Runs);
    counted.places = places.clone();
    let reader = host.dir_reader();
    let count = move || {
        let start = Instant::now();
        (count(&places, &*reader), start.elapsed())
    };
    filemar_ui_base::worker::run_app(cx, "office-changes", count, |done, cx| {
        let counted = cx.global_mut::<Counted>();
        let took = done.as_ref().map_or(Duration::ZERO, |(_, took)| *took);
        counted.reading = Some(Reading::Rests(Instant::now() + REST.max(took * SHARE)));
        if let Some((files, _)) = done
            && files != *counted.files
        {
            counted.files = Rc::new(files);
            cx.refresh_windows();
        }
    });
}

/// Blocking: worker threads only. A folder itself is no file; what is in it counts, hidden or not.
fn count(places: &Places, reader: &dyn DirReader) -> ChangedFiles {
    let options = SearchOptions { include_hidden: true, ..SearchOptions::default() };
    let mut files = ChangedFiles::default();
    let mut take = |meta: &ItemMeta| {
        if !meta.kind.is_folder()
            && let Some(day) = meta.modified.and_then(Day::of_time)
        {
            files.count(day);
        }
    };
    for place in places.iter() {
        let place: &LocalPath = place;
        match stat_std(place.as_path()) {
            Some(meta) if meta.kind.is_folder() => {
                walk(place, reader, &options, Control::never(), &mut |_, _, meta| {
                    take(meta);
                    true
                });
            }
            Some(meta) => take(&meta),
            None => {}
        }
    }
    files
}
