//! Looks through the user's folders for what could be suggested ([`suggestions`]). A worker does it now and then, as
//! often as the settings say, once the office is used ([`look_again`]); one search serves all windows.

use crate::dates::today;
use crate::keeper::keeper;
use crate::model::{
    Find, FolderSign, FoundFolder, LooseFile, Office, RootMark, SearchPlaces, Suggestion, Survey, Title,
};
use crate::prefs::PREFS;
use filemar_fs::day::Day;
use filemar_fs::listing::{Attr, CloudState, DirReader, Ext, ItemMeta, Volumes};
use filemar_fs::path::{LocalPath, PathCase};
use filemar_fs::time::Timestamp;
use filemar_view::view_host::{LocationKind, ViewHost};
use gpui::{App, Global};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::Read as _;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Where a worker looks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Region {
    /// The folders it looks through.
    searched: Vec<LocalPath>,
    /// Those the user keeps their work in, one folder for each.
    desks: Vec<LocalPath>,
    /// Those that hold all sorts of things.
    mixed: Vec<LocalPath>,
}

/// The user's home folder.
pub(crate) fn home(host: &'static dyn ViewHost, cx: &App) -> Option<LocalPath> {
    host.locations(cx).iter().find(|location| location.kind == LocationKind::Home).map(|home| home.path.clone())
}

impl Region {
    /// `None` while the user's folders are not known yet.
    fn of(places: &SearchPlaces, host: &'static dyn ViewHost, cx: &App) -> Option<Region> {
        let home = home(host, cx)?;
        let case = host.path_case();
        let searched = places.folders(Some(&home));
        let mut region = Region { desks: searched.clone(), mixed: searched.clone(), searched: Vec::new() };
        for location in host.locations(cx) {
            match location.kind {
                LocationKind::Desktop | LocationKind::Documents => {
                    region.desks.push(location.path.clone());
                    region.mixed.push(location.path.clone());
                }
                LocationKind::Home
                | LocationKind::Downloads
                | LocationKind::Pictures
                | LocationKind::Music
                | LocationKind::Videos
                | LocationKind::Cloud(_) => region.mixed.push(location.path.clone()),
                LocationKind::Folder
                | LocationKind::FixedDrive
                | LocationKind::RemovableDrive
                | LocationKind::OpticalDrive
                | LocationKind::NetworkDrive { .. } => {}
            }
        }
        // A folder in another one is looked through with that.
        for (index, place) in searched.iter().enumerate() {
            let is_in = |(other, folder): (usize, &LocalPath)| {
                other != index && case.is_under(place.as_path(), folder.as_path()) && !(folder.same(place, case))
            };
            if !searched.iter().enumerate().any(is_in) {
                region.searched.push(place.clone());
            }
        }
        Some(region)
    }
}

/// What was found, and when.
struct Found {
    region: Region,
    survey: Arc<Survey>,
    ended: Instant,
    took: Duration,
}

/// What is suggested, as long as nothing changes.
struct Shown {
    version: u64,
    day: Day,
    suggestions: Rc<[Suggestion]>,
}

/// Whether filemar looks for something to suggest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Search {
    /// The user does not want it.
    Off,
    /// The first look is not over yet.
    Runs,
    Done,
}

struct Scouts {
    started: Instant,
    /// Whether a worker is on its way.
    works: bool,
    found: Option<Found>,
    finds: Vec<Find>,
    /// The office's version the finds are for.
    compared: Option<u64>,
    shown: Option<Shown>,
}

impl Default for Scouts {
    fn default() -> Scouts {
        Scouts { started: Instant::now(), works: false, found: None, finds: Vec::new(), compared: None, shown: None }
    }
}

impl Global for Scouts {}

/// What a worker is sent for.
enum Errand {
    /// Look through the folders.
    Search(Region),
    /// The office changed: compare what was found with it again.
    Compare(Arc<Survey>),
}

/// Sends a worker if a look is due or the office changed since the last one. `used`: the user was in the office.
pub(crate) fn look_again(host: &'static dyn ViewHost, used: bool, cx: &mut App) {
    /// The start of the program is not held up, and the office is read by then.
    const PAUSE: Duration = Duration::from_secs(10);
    /// A look through large folders takes at most one part in this many of the time.
    const SHARE: u32 = 30;
    let version = keeper(cx).version(cx);
    let is_used = used || keeper(cx).office(cx).is_used();
    let scouts = cx.default_global::<Scouts>();
    if !is_used || scouts.works || scouts.started.elapsed() < PAUSE {
        return;
    }
    let prefs = PREFS.get(host.view_sections(cx));
    let Some(wait) = prefs.search_interval.wait() else {
        let scouts = cx.global_mut::<Scouts>();
        scouts.found = None;
        scouts.finds.clear();
        scouts.shown = None;
        return;
    };
    let Some(region) = Region::of(&prefs.search_places, host, cx) else { return };
    let scouts = cx.global_mut::<Scouts>();
    let errand = match &scouts.found {
        Some(found) if found.region == region && found.ended.elapsed() < wait.max(found.took * SHARE) => {
            if scouts.compared == Some(version) {
                return;
            }
            Errand::Compare(found.survey.clone())
        }
        Some(_) | None => Errand::Search(region),
    };
    scouts.works = true;
    let (office, reader, case) = (keeper(cx).office(cx).clone(), host.dir_reader(), host.path_case());
    let work = move || errand.run(&office, &*reader, case);
    filemar_ui_base::worker::run_app(cx, "office-scout", work, move |done, cx| {
        let scouts = cx.global_mut::<Scouts>();
        scouts.works = false;
        scouts.compared = Some(version);
        let Some((found, finds)) = done else { return };
        if let Some(found) = found {
            scouts.found = Some(found);
        }
        scouts.finds = finds;
        scouts.shown = None;
        cx.refresh_windows();
    });
}

impl Errand {
    /// Blocking: worker threads only.
    fn run(self, office: &Office, reader: &dyn DirReader, case: PathCase) -> (Option<Found>, Vec<Find>) {
        match self {
            Errand::Search(region) => {
                let start = Instant::now();
                let survey = Arc::new(survey(&region, reader, case));
                let finds = survey.finds(office, case);
                (Some(Found { region, survey, ended: Instant::now(), took: start.elapsed() }), finds)
            }
            Errand::Compare(survey) => (None, survey.finds(office, case)),
        }
    }
}

/// What filemar suggests now.
pub(crate) fn suggestions(host: &'static dyn ViewHost, cx: &mut App) -> Rc<[Suggestion]> {
    let (version, day) = (keeper(cx).version(cx), today());
    let office = keeper(cx).office(cx);
    let Some(scouts) = cx.try_global::<Scouts>() else { return Rc::new([]) };
    if let Some(shown) = scouts.shown.as_ref().filter(|shown| shown.version == version && shown.day == day) {
        return shown.suggestions.clone();
    }
    let suggestions: Rc<[Suggestion]> = office.suggestions(&scouts.finds, day, host.path_case()).into();
    cx.global_mut::<Scouts>().shown = Some(Shown { version, day, suggestions: suggestions.clone() });
    suggestions
}

pub(crate) fn search(host: &'static dyn ViewHost, cx: &App) -> Search {
    let is_off = PREFS.get(host.view_sections(cx)).search_interval.wait().is_none();
    match cx.try_global::<Scouts>().and_then(|scouts| scouts.found.as_ref()) {
        _ if is_off => Search::Off,
        Some(_) => Search::Done,
        None => Search::Runs,
    }
}

/// Looks through all of `region`. Only what was changed lately is found: the office is about current work.
fn survey(region: &Region, reader: &dyn DirReader, case: PathCase) -> Survey {
    const LATELY: Duration = Duration::from_secs(30 * 24 * 60 * 60);
    let mut look = Look {
        reader,
        case,
        volumes: Volumes::default(),
        special: HashMap::new(),
        since: Timestamp::now().checked_sub(LATELY),
        survey: Survey { mixed: region.mixed.clone(), ..Survey::default() },
    };
    for folder in &region.mixed {
        look.special.insert(case.path_key(folder.as_path()), Habit::Mixed);
    }
    for folder in &region.desks {
        look.special.insert(case.path_key(folder.as_path()), Habit::Desk);
    }
    for place in &region.searched {
        look.volumes = reader.volumes(place);
        look.folder(place, Standing::Free, 0);
    }
    look.survey
}

/// What the user does with a folder that is known to be no project itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Habit {
    /// All sorts of things lie in it.
    Mixed,
    /// It holds their work, one folder for each.
    Desk,
}

/// Whether a folder lies in a project's root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    Free,
    InProject,
}

/// What is to be known of a folder to judge the one it lies in.
#[derive(Clone, Copy, Debug, Default)]
struct Glance {
    /// It is a project's root or has one somewhere in it.
    has_root: bool,
    /// The last change of a file in it.
    changed: Option<Timestamp>,
}

struct Look<'a> {
    reader: &'a dyn DirReader,
    case: PathCase,
    volumes: Volumes,
    special: HashMap<filemar_fs::path::PathKey, Habit>,
    /// Older things are left out.
    since: Option<Timestamp>,
    survey: Survey,
}

impl Look<'_> {
    fn is_recent(&self, changed: Timestamp) -> bool {
        self.since.is_none_or(|since| changed >= since)
    }

    /// Looks through `folder` and all below it. Hidden things, caches and other file systems are left out.
    fn folder(&mut self, folder: &LocalPath, standing: Standing, depth: usize) -> Glance {
        /// No one keeps their work deeper than this.
        const DEEPEST: usize = 64;
        let mut entries: Vec<(OsString, ItemMeta)> = Vec::new();
        // What cannot be read is as good as empty.
        let _ = self.reader.read_dir(folder, &mut |name, meta| entries.push((name.to_owned(), meta)));
        if depth > DEEPEST || entries.iter().any(|(name, _)| name == CACHE_TAG) {
            return Glance::default();
        }
        let habit = self.special.get(&self.case.path_key(folder.as_path())).copied();
        let mark = match (standing, habit) {
            (Standing::Free, None) => entries.iter().find_map(|(name, _)| RootMark::of(name.to_str()?)),
            (Standing::Free, Some(_)) | (Standing::InProject, _) => None,
        };
        let inside = if mark.is_some() { Standing::InProject } else { standing };
        let mut glance = Glance { has_root: mark.is_some(), changed: None };
        let mut among: Vec<(LocalPath, Timestamp)> = Vec::new();
        for (name, meta) in entries {
            if meta.attrs.has(Attr::Hidden) || meta.attrs.has(Attr::System) || is_left_out(&name) {
                continue;
            }
            let path = folder.join(&name);
            if !meta.kind.is_folder() {
                glance.changed = glance.changed.max(meta.modified);
                if inside == Standing::Free {
                    self.file(path, &meta);
                }
            } else if self.volumes.enters(self.reader, &path, meta.attrs) {
                let below = self.folder(&path, inside, depth + 1);
                glance.has_root |= below.has_root;
                glance.changed = glance.changed.max(below.changed);
                let is_plain = !below.has_root && !self.special.contains_key(&self.case.path_key(path.as_path()));
                among.extend(below.changed.filter(|_| is_plain).map(|changed| (path, changed)));
            }
        }
        // Where some folders are projects the others beside them are too.
        let holds_work = match habit {
            Some(Habit::Desk) => true,
            Some(Habit::Mixed) => false,
            None => glance.has_root && inside == Standing::Free,
        };
        if holds_work {
            for (path, changed) in among {
                self.found(path, FolderSign::AmongWork, changed);
            }
        }
        if let (Some(mark), Some(changed)) = (mark, glance.changed) {
            self.found(folder.clone(), FolderSign::Root(mark), changed);
        }
        glance
    }

    fn found(&mut self, path: LocalPath, sign: FolderSign, changed: Timestamp) {
        if self.is_recent(changed) {
            self.survey.folders.push(FoundFolder { path, sign, changed });
        }
    }

    fn file(&mut self, path: LocalPath, meta: &ItemMeta) {
        if let Some(changed) = meta.modified.filter(|changed| self.is_recent(*changed)) {
            let is_here = meta.attrs.cloud_state() != CloudState::OnlineOnly;
            let title = if is_here { title_of(&path) } else { None };
            self.survey.files.push(LooseFile { path, title, changed });
        }
    }
}

/// The file that marks a folder as a cache (the Cache Directory Tagging Specification).
const CACHE_TAG: &str = "CACHEDIR.TAG";

/// Whether a program made what has this name: packages that can be fetched again, or the last version of a file.
fn is_left_out(name: &OsString) -> bool {
    const PACKAGES: [&str; 2] = ["node_modules", "__pycache__"];
    const OLD_VERSION: &str = "~";
    name.to_str().is_some_and(|name| PACKAGES.contains(&name) || name.ends_with(OLD_VERSION))
}

/// What stands at the top of a text file: its first line that says something.
fn title_of(path: &LocalPath) -> Option<Title> {
    const TEXTS: [&str; 6] = ["txt", "md", "markdown", "rst", "org", "adoc"];
    const HEAD: u64 = 2048;
    const LONGEST: usize = 120;
    if !Ext::of_path(path.as_path()).is_some_and(|ext| TEXTS.contains(&ext.as_str())) {
        return None;
    }
    let mut head = Vec::new();
    File::open(path.as_path()).ok()?.take(HEAD).read_to_end(&mut head).ok()?;
    let text = String::from_utf8_lossy(&head);
    let line = text.lines().find(|line| line.chars().any(char::is_alphanumeric))?;
    // Without the signs that make it a heading.
    let line = line.trim_start_matches(|c: char| !c.is_alphanumeric());
    Title::parse(&line.chars().take(LONGEST).collect::<String>())
}
