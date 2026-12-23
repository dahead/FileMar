//! What a look through the user's folders found ([`Survey`]), and what of it might belong into the office
//! ([`Survey::finds`]). Where and how often filemar looks is up to the user ([`SearchPlaces`], [`SearchInterval`]),
//! and so is how long ago a change may be ([`Lookback`]).

use super::office::Office;
use super::project::ProjectId;
use super::suggestion::{Find, Ground, Kinship};
use super::title::Title;
use super::words::{Word, Words};
use filemar_fs::listing::{Ext, ItemKind};
use filemar_fs::path::{ItemPath, LocalPath, PathCase, PathKey};
use filemar_fs::time::Timestamp;
use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// How often filemar looks for what could be suggested.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchInterval {
    Never,
    #[default]
    Hour,
    FourHours,
    Day,
}

impl Choice for SearchInterval {
    const ALL: &'static [SearchInterval] =
        &[SearchInterval::Hour, SearchInterval::FourHours, SearchInterval::Day, SearchInterval::Never];

    fn label(self) -> &'static str {
        match self {
            SearchInterval::Never => tr_mark!("office.search_never"),
            SearchInterval::Hour => tr_mark!("office.search_hour"),
            SearchInterval::FourHours => tr_mark!("office.search_four_hours"),
            SearchInterval::Day => tr_mark!("office.search_day"),
        }
    }
}

impl SearchInterval {
    /// The time from one look to the next; `None` for no look at all.
    pub fn wait(self) -> Option<Duration> {
        const HOUR: Duration = Duration::from_secs(60 * 60);
        match self {
            SearchInterval::Never => None,
            SearchInterval::Hour => Some(HOUR),
            SearchInterval::FourHours => Some(4 * HOUR),
            SearchInterval::Day => Some(24 * HOUR),
        }
    }
}

/// How long ago something may have been changed to be suggested, in days.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u16", into = "u16")]
pub struct Lookback(u16);

impl Lookback {
    /// Those the user can choose from.
    pub const ALL: [Lookback; 8] = [
        Lookback(7),
        Lookback(14),
        Lookback(30),
        Lookback(60),
        Lookback(90),
        Lookback(180),
        Lookback(365),
        Lookback(730),
    ];

    pub fn days(self) -> u16 {
        self.0
    }

    pub fn time(self) -> Duration {
        const DAY: Duration = Duration::from_secs(24 * 60 * 60);
        DAY * u32::from(self.0)
    }
}

impl Default for Lookback {
    fn default() -> Lookback {
        Lookback(30)
    }
}

impl From<u16> for Lookback {
    /// The one nearest to `days`.
    fn from(days: u16) -> Lookback {
        Lookback::ALL.into_iter().min_by_key(|one| one.0.abs_diff(days)).unwrap_or_default()
    }
}

impl From<Lookback> for u16 {
    fn from(lookback: Lookback) -> u16 {
        lookback.0
    }
}

/// The folders filemar looks through: the user's home folder until they choose others.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SearchPlaces(Option<Vec<LocalPath>>);

impl SearchPlaces {
    pub fn are_usual(&self) -> bool {
        self.0.is_none()
    }

    pub fn folders(&self, home: Option<&LocalPath>) -> Vec<LocalPath> {
        self.0.clone().unwrap_or_else(|| home.cloned().into_iter().collect())
    }

    pub fn add(&mut self, folder: LocalPath, home: Option<&LocalPath>, case: PathCase) {
        let mut folders = self.folders(home);
        if !folders.iter().any(|there| there.same(&folder, case)) {
            folders.push(folder);
        }
        self.0 = Some(folders);
    }

    pub fn remove(&mut self, folder: &LocalPath, home: Option<&LocalPath>, case: PathCase) {
        let mut folders = self.folders(home);
        folders.retain(|there| !there.same(folder, case));
        self.0 = Some(folders);
    }
}

/// What lies in a folder that is the root of a project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootMark(&'static str);

impl RootMark {
    const ALL: [&'static str; 12] = [
        ".git",
        ".hg",
        ".svn",
        "Cargo.toml",
        "package.json",
        "pyproject.toml",
        "go.mod",
        "pom.xml",
        "build.gradle",
        "CMakeLists.txt",
        "composer.json",
        "Gemfile",
    ];

    /// The mark that the file or folder `name` is.
    pub fn of(name: &str) -> Option<RootMark> {
        Self::ALL.into_iter().find(|mark| *mark == name).map(RootMark)
    }

    pub fn name(self) -> &'static str {
        self.0
    }
}

/// Why a folder looks like a project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderSign {
    Root(RootMark),
    /// It lies directly in a folder where the user keeps their work.
    AmongWork,
}

/// A folder that looks like a project.
#[derive(Clone, Debug)]
pub struct FoundFolder {
    pub path: LocalPath,
    pub sign: FolderSign,
    /// The last change of a file in it.
    pub changed: Timestamp,
}

/// A file that lies in no project's root.
#[derive(Clone, Debug)]
pub struct LooseFile {
    pub path: LocalPath,
    /// What stands at the top of a text file.
    pub title: Option<Title>,
    pub changed: Timestamp,
}

impl LooseFile {
    /// Whether it is something written, no picture, music or program. Those often have names that say nothing.
    fn is_document(&self) -> bool {
        const KINDS: [&str; 20] = [
            "txt", "md", "markdown", "rst", "org", "adoc", "tex", "rtf", "odt", "ods", "odp", "doc", "docx", "xls",
            "xlsx", "ppt", "pptx", "pdf", "csv", "html",
        ];
        Ext::of_path(self.path.as_path()).is_some_and(|ext| KINDS.contains(&ext.as_str()))
    }

    /// The words of its name.
    fn name_words(&self) -> Words {
        Words::of(&stem(&self.path))
    }

    /// The words of its name and its title.
    fn words(&self) -> Words {
        let title = self.title.as_ref().map_or("", |title| title.as_str());
        self.name_words().and(title)
    }
}

fn name(path: &LocalPath) -> String {
    path.as_path().file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

fn stem(path: &LocalPath) -> String {
    Ext::split(&name(path)).0.to_owned()
}

/// What a look through the user's folders found.
#[derive(Clone, Debug, Default)]
pub struct Survey {
    pub folders: Vec<FoundFolder>,
    pub files: Vec<LooseFile>,
    /// The folders that hold all sorts of things, such as the documents and the downloads: to lie there together says
    /// nothing.
    pub mixed: Vec<LocalPath>,
}

/// The places of all projects' files on this computer.
#[derive(Debug, Default)]
pub(super) struct Belongings {
    files: HashSet<PathKey>,
    /// The folders they lie in, up to the root.
    above: HashSet<PathKey>,
}

impl Belongings {
    pub(super) fn of(office: &Office, case: PathCase) -> Belongings {
        let mut belongings = Belongings::default();
        let files = office.projects().flat_map(|project| project.files.iter());
        for path in files.filter_map(|file| file.path().local()) {
            belongings.files.insert(case.path_key(path.as_path()));
            belongings.above.extend(path.as_path().ancestors().skip(1).map(|folder| case.path_key(folder)));
        }
        belongings
    }

    /// Whether the item at `path` belongs to a project, itself or with a folder it lies in.
    pub(super) fn have(&self, path: &LocalPath, case: PathCase) -> bool {
        path.as_path().ancestors().any(|at| self.files.contains(&case.path_key(at)))
    }

    /// Whether something in the folder at `path` belongs to a project.
    pub(super) fn reach_into(&self, path: &LocalPath, case: PathCase) -> bool {
        self.above.contains(&case.path_key(path.as_path()))
    }
}

/// A project as files are compared with it.
struct Relative {
    id: ProjectId,
    name: Words,
    /// The words in the names of its files, and the folder each lies in.
    files: Vec<(Words, Option<PathKey>)>,
}

impl Relative {
    fn of(office: &Office, case: PathCase) -> Vec<Relative> {
        let undone = office.projects().filter(|project| !project.status.is_done());
        let relative = undone.map(|project| {
            let files = project.files.iter().filter(|file| !file.kind().is_folder());
            let files = files.filter_map(|file| file.path().local());
            Relative {
                id: project.id(),
                name: Words::of(project.name.as_str()),
                files: files.map(|path| (Words::of(&stem(path)), folder_key(path, case))).collect(),
            }
        });
        relative.collect()
    }

    /// How `file` belongs to the project, if it seems to. In a `mixed` folder its neighbors say nothing.
    fn kinship(&self, file: &LooseFile, mixed: bool, case: PathCase) -> Option<Kinship> {
        /// So many of the project's files make a folder one of the project.
        const AT_HOME: usize = 2;
        /// So many words are no coincidence.
        const MANY_WORDS: usize = 2;
        let folder = if mixed { String::new() } else { file.path.folder().map(|f| name(&f)).unwrap_or_default() };
        if self.name.are_in(&file.words().and(&folder)) {
            return Some(Kinship::Name);
        }
        let (own, at) = (file.name_words(), folder_key(&file.path, case));
        let is_version = |(words, folder): &(Words, Option<PathKey>)| {
            own.are_those_of(words) && (own.count() >= MANY_WORDS || *folder == at)
        };
        if self.files.iter().any(is_version) {
            return Some(Kinship::Version);
        }
        let neighbors = self.files.iter().filter(|(_, folder)| *folder == at).count();
        (!mixed && neighbors >= AT_HOME).then_some(Kinship::Neighbor)
    }
}

fn folder_key(path: &LocalPath, case: PathCase) -> Option<PathKey> {
    path.folder().map(|folder| case.path_key(folder.as_path()))
}

impl Survey {
    /// What of it might belong into `office`, whatever the user said to it before.
    pub fn finds(&self, office: &Office, case: PathCase) -> Vec<Find> {
        let belongings = Belongings::of(office, case);
        let relatives = Relative::of(office, case);
        let mixed: HashSet<PathKey> = self.mixed.iter().map(|folder| case.path_key(folder.as_path())).collect();
        let mut finds = Vec::new();
        let mut kin = KinFolders { case, found: HashMap::new() };
        for folder in &self.folders {
            let words = Words::of(&name(&folder.path));
            let named = relatives.iter().filter(|project| project.name.are_in(&words));
            if let Some(project) = named.max_by_key(|project| project.name.count()) {
                kin.add(project.id, &folder.path, folder.changed);
            }
            if let Some(name) = Title::parse(&name(&folder.path)) {
                finds.push(Find::Folder {
                    path: ItemPath::Local(folder.path.clone()),
                    name,
                    sign: folder.sign,
                    changed: folder.changed,
                });
            }
        }
        let mut kin_files = Vec::new();
        let mut lonely = Vec::new();
        for file in self.files.iter().filter(|file| !belongings.have(&file.path, case)) {
            let folder = file.path.folder();
            let is_mixed = folder.as_ref().is_none_or(|folder| mixed.contains(&case.path_key(folder.as_path())));
            let related = relatives.iter().filter_map(|p| Some((p, p.kinship(file, is_mixed, case)?)));
            // The closest kinship, and by the name the most exact one.
            let Some((project, kinship)) = related.min_by_key(|(p, kinship)| (*kinship, usize::MAX - p.name.count()))
            else {
                lonely.push(file);
                continue;
            };
            match folder {
                Some(folder) if !is_mixed && project.name.are_in(&Words::of(&name(&folder))) => {
                    kin.add(project.id, &folder, file.changed);
                }
                _ => kin_files.push((project.id, file, kinship)),
            }
        }
        kin_files.retain(|(project, file, _)| !kin.hold(*project, &file.path));
        finds.extend(kin_files.into_iter().map(|(project, file, kinship)| Find::Kin {
            project,
            item: ItemPath::Local(file.path.clone()),
            kind: ItemKind::File,
            kinship,
            changed: file.changed,
        }));
        finds.extend(kin.into_finds());
        finds.extend(self.groups(lonely, case));
        finds
    }

    /// The files in one folder that have a word in common, where the folder itself is no project.
    fn groups(&self, lonely: Vec<&LooseFile>, case: PathCase) -> Vec<Find> {
        let projects: HashSet<PathKey> = self.folders.iter().map(|f| case.path_key(f.path.as_path())).collect();
        let mut by_folder: HashMap<PathKey, (LocalPath, Vec<Candidate<'_>>)> = HashMap::new();
        for file in lonely.into_iter().filter(|file| file.is_document()) {
            let Some(folder) = file.path.folder() else { continue };
            if !folder.as_path().ancestors().any(|at| projects.contains(&case.path_key(at))) {
                let (_, files) =
                    by_folder.entry(case.path_key(folder.as_path())).or_insert_with(|| (folder, Vec::new()));
                files.push((file.words(), file));
            }
        }
        let mut groups = Vec::new();
        for (folder, mut files) in by_folder.into_values() {
            while let Some(word) = shared_word(&files) {
                let together = files.extract_if(.., |(words, _)| words.iter().any(|other| *other == word));
                let mut files: Vec<&LooseFile> = together.map(|(_, file)| file).collect();
                files.sort_by_key(|file| std::cmp::Reverse(file.changed));
                let Some(name) = Title::parse(word.as_str()) else { continue };
                groups.push(Find::Group {
                    folder: ItemPath::Local(folder.clone()),
                    word,
                    name,
                    files: files.iter().map(|file| (ItemPath::Local(file.path.clone()), file.changed)).collect(),
                });
            }
        }
        groups
    }
}

/// A file that may be in a group, with its words.
type Candidate<'a> = (Words, &'a LooseFile);

/// The word most of the files have in common, where they are enough to be a group.
fn shared_word(files: &[Candidate<'_>]) -> Option<Word> {
    let mut counts: HashMap<&Word, usize> = HashMap::new();
    for word in files.iter().flat_map(|(words, _)| words.iter()).filter(|word| word.is_telling()) {
        *counts.entry(word).or_default() += 1;
    }
    // Of words that are as frequent the longest says most; the alphabet keeps the choice the same each time.
    let rank = |(word, count): &(&Word, usize)| (*count, word.as_str().chars().count(), word.as_str().to_lowercase());
    let (word, _) = counts.into_iter().filter(|(_, count)| *count >= Ground::SMALLEST_GROUP).max_by_key(rank)?;
    Some(word.clone())
}

/// The folders that are named like a project, each once.
struct KinFolders {
    case: PathCase,
    found: HashMap<(ProjectId, PathKey), (LocalPath, Timestamp)>,
}

impl KinFolders {
    fn add(&mut self, project: ProjectId, folder: &LocalPath, changed: Timestamp) {
        let key = (project, self.case.path_key(folder.as_path()));
        let (_, latest) = self.found.entry(key).or_insert_with(|| (folder.clone(), changed));
        *latest = (*latest).max(changed);
    }

    /// Whether one of the project's holds the item at `path`.
    fn hold(&self, project: ProjectId, path: &LocalPath) -> bool {
        path.as_path().ancestors().any(|at| self.found.contains_key(&(project, self.case.path_key(at))))
    }

    fn into_finds(self) -> impl Iterator<Item = Find> {
        self.found.into_iter().map(|((project, _), (folder, changed))| Find::Kin {
            project,
            item: ItemPath::Local(folder),
            kind: ItemKind::Folder,
            kinship: Kinship::Name,
            changed,
        })
    }
}
