//! What filemar suggests for the office ([`Suggestion`]): a new project, or files for one there is. It is made of
//! [`Find`]s, less those the user has already answered. An [`Answer`] is kept with the office, so that what was
//! discarded never comes back, and is taken back like any other change.

use super::join::{self, Record};
use super::office::Office;
use super::project::ProjectId;
use super::survey::{Belongings, FolderSign, RootMark};
use super::title::Title;
use super::words::Word;
use filemar_fs::day::Day;
use filemar_fs::listing::ItemKind;
use filemar_fs::path::{ItemKey, ItemPath, PathCase};
use filemar_fs::time::Timestamp;
use filemar_fs::transfer::Move;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// How a file seems to belong to a project, the closest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kinship {
    /// It is called like the project, or its title is.
    Name,
    /// It is called like one of the project's files, up to a number.
    Version,
    /// It lies in a folder with several of the project's files.
    Neighbor,
}

/// What was found on the disk and might belong into the office.
#[derive(Clone, Debug, PartialEq)]
pub enum Find {
    /// A folder that looks like a project of its own.
    Folder { path: ItemPath, name: Title, sign: FolderSign, changed: Timestamp },
    /// Files in one folder that have a word in common, the ones changed last first.
    Group { folder: ItemPath, word: Word, name: Title, files: Vec<(ItemPath, Timestamp)> },
    /// Something that seems to belong to a project.
    Kin { project: ProjectId, item: ItemPath, kind: ItemKind, kinship: Kinship, changed: Timestamp },
}

/// What a find is about, by which it is known again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    Folder(ItemPath),
    Group { folder: ItemPath, word: Word },
    Kin { project: ProjectId, item: ItemPath },
}

/// The comparison key of a [`Subject`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum SubjectKey {
    Folder(ItemKey),
    Group(ItemKey, Word),
    Kin(ProjectId, ItemKey),
}

impl Subject {
    pub(super) fn key(&self, case: PathCase) -> SubjectKey {
        match self {
            Subject::Folder(path) => SubjectKey::Folder(path.key(case)),
            Subject::Group { folder, word } => SubjectKey::Group(folder.key(case), word.clone()),
            Subject::Kin { project, item } => SubjectKey::Kin(*project, item.key(case)),
        }
    }

    /// The project it is about, where that is one there is.
    pub(super) fn project(&self) -> Option<ProjectId> {
        match self {
            Subject::Folder(_) | Subject::Group { .. } => None,
            Subject::Kin { project, .. } => Some(*project),
        }
    }

    fn path_mut(&mut self) -> &mut ItemPath {
        match self {
            Subject::Folder(path) | Subject::Group { folder: path, .. } | Subject::Kin { item: path, .. } => path,
        }
    }
}

/// What the user said to a find they did not accept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// They never want to see it again.
    Never,
    /// It may come back on this day.
    Later(Day),
}

impl Reply {
    fn silences(self, today: Day) -> bool {
        match self {
            Reply::Never => true,
            Reply::Later(day) => today < day,
        }
    }
}

/// An answered find.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Answer {
    pub(super) subject: Subject,
    pub(super) reply: Reply,
}

impl Record for Answer {
    type Key = SubjectKey;

    fn key(&self, case: PathCase) -> SubjectKey {
        self.subject.key(case)
    }

    fn joined(base: &Self, mine: &Self, theirs: &Self, _: PathCase) -> Self {
        Answer {
            subject: join::value(&base.subject, &mine.subject, &theirs.subject),
            reply: join::value(&base.reply, &mine.reply, &theirs.reply),
        }
    }
}

impl Answer {
    /// The answer after files were moved; `None` where that changes nothing.
    pub(super) fn moved(&self, moves: &[Move<ItemPath>], case: PathCase) -> Option<Answer> {
        let mut answer = self.clone();
        let path = answer.subject.path_mut();
        *path = Move::follow(moves, path, case)?;
        Some(answer)
    }

    /// The answer after the project `from` became a part of `into`; `None` where that changes nothing.
    pub(super) fn merged(&self, from: ProjectId, into: ProjectId) -> Option<Answer> {
        match &self.subject {
            Subject::Kin { project, item } if *project == from => {
                Some(Answer { subject: Subject::Kin { project: into, item: item.clone() }, reply: self.reply })
            }
            Subject::Kin { .. } | Subject::Folder(_) | Subject::Group { .. } => None,
        }
    }
}

/// Why something looks like a project.
#[derive(Clone, Debug, PartialEq)]
pub enum Ground {
    Root(RootMark),
    AmongWork,
    /// Its files have a word in common.
    Group,
}

impl Ground {
    /// So many files with a common word are a group.
    pub(super) const SMALLEST_GROUP: usize = 3;
}

impl From<FolderSign> for Ground {
    fn from(sign: FolderSign) -> Ground {
        match sign {
            FolderSign::Root(mark) => Ground::Root(mark),
            FolderSign::AmongWork => Ground::AmongWork,
        }
    }
}

/// What a suggestion would do.
#[derive(Clone, Debug, PartialEq)]
pub enum Aim {
    NewProject {
        name: Title,
        ground: Ground,
        subject: Subject,
    },
    /// Clip its items to this project.
    Files(ProjectId),
}

/// A file or folder that would be clipped to the project.
#[derive(Clone, Debug, PartialEq)]
pub struct SuggestedItem {
    pub path: ItemPath,
    pub kind: ItemKind,
    /// How it belongs to a project there is.
    pub kinship: Option<Kinship>,
}

/// A message to the user, who accepts it, discards it or is reminded later.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub aim: Aim,
    pub items: Vec<SuggestedItem>,
    /// The last change of what it is about.
    pub changed: Timestamp,
}

impl Suggestion {
    /// At most this many files for a project are in one message; others follow once it is answered.
    const MOST_ITEMS: usize = 8;

    /// What an answer to all of it is about.
    pub fn subjects(&self) -> Vec<Subject> {
        match &self.aim {
            Aim::NewProject { subject, .. } => vec![subject.clone()],
            Aim::Files(project) => {
                self.items.iter().map(|item| Subject::Kin { project: *project, item: item.path.clone() }).collect()
            }
        }
    }
}

/// What the user said and what they have, to tell which finds are news.
struct Known<'a> {
    office: &'a Office,
    belongings: Belongings,
    replies: HashMap<SubjectKey, Reply>,
    today: Day,
    case: PathCase,
}

impl Known<'_> {
    fn is_silenced(&self, subject: &Subject) -> bool {
        self.replies.get(&subject.key(self.case)).is_some_and(|reply| reply.silences(self.today))
    }

    fn is_never(&self, subject: &Subject) -> bool {
        self.replies.get(&subject.key(self.case)) == Some(&Reply::Never)
    }

    /// Whether neither the item nor anything in it belongs to a project.
    fn is_free(&self, item: &ItemPath) -> bool {
        item.local()
            .is_some_and(|path| !self.belongings.have(path, self.case) && !self.belongings.reach_into(path, self.case))
    }

    fn takes_files(&self, project: ProjectId) -> bool {
        self.office.project(project).is_some_and(|project| !project.status.is_done())
    }
}

impl Office {
    /// What of `finds` is to be suggested today: nothing the user has or has answered. The latest first.
    pub fn suggestions(&self, finds: &[Find], today: Day, case: PathCase) -> Vec<Suggestion> {
        let replies = self.answers().map(|answer| (answer.key(case), answer.reply)).collect();
        let known = Known { office: self, belongings: Belongings::of(self, case), replies, today, case };
        // A folder that may belong to a project is no project of its own, unless the user said it does not.
        let mut kin_folders: HashSet<ItemKey> = HashSet::new();
        let mut kin: HashMap<ProjectId, Vec<(SuggestedItem, Timestamp)>> = HashMap::new();
        let mut suggestions = Vec::new();
        for find in finds {
            let Find::Kin { project, item, kind, kinship, changed } = find else { continue };
            let subject = Subject::Kin { project: *project, item: item.clone() };
            if !known.takes_files(*project) || !known.is_free(item) || known.is_never(&subject) {
                continue;
            }
            kin_folders.insert(item.key(case));
            if !known.is_silenced(&subject) {
                let item = SuggestedItem { path: item.clone(), kind: *kind, kinship: Some(*kinship) };
                kin.entry(*project).or_default().push((item, *changed));
            }
        }
        for (project, mut items) in kin {
            items.sort_by(|(a, a_changed), (b, b_changed)| {
                let latest = Reverse(a_changed).cmp(&Reverse(b_changed));
                latest.then_with(|| a.path.to_string().cmp(&b.path.to_string()))
            });
            items.truncate(Suggestion::MOST_ITEMS);
            let Some(changed) = items.first().map(|(_, changed)| *changed) else { continue };
            let items = items.into_iter().map(|(item, _)| item).collect();
            suggestions.push(Suggestion { aim: Aim::Files(project), items, changed });
        }
        for find in finds {
            match find {
                Find::Kin { .. } => {}
                Find::Folder { path, name, sign, changed } => {
                    let subject = Subject::Folder(path.clone());
                    if known.is_free(path) && !kin_folders.contains(&path.key(case)) && !known.is_silenced(&subject) {
                        let aim = Aim::NewProject { name: name.clone(), ground: (*sign).into(), subject };
                        let item = SuggestedItem { path: path.clone(), kind: ItemKind::Folder, kinship: None };
                        suggestions.push(Suggestion { aim, items: vec![item], changed: *changed });
                    }
                }
                Find::Group { folder, word, name, files } => {
                    let subject = Subject::Group { folder: folder.clone(), word: word.clone() };
                    let free: Vec<_> = files.iter().filter(|(path, _)| known.is_free(path)).collect();
                    let Some((_, changed)) = free.first() else { continue };
                    if free.len() >= Ground::SMALLEST_GROUP && !known.is_silenced(&subject) {
                        let aim = Aim::NewProject { name: name.clone(), ground: Ground::Group, subject };
                        let item =
                            |path: &ItemPath| SuggestedItem { path: path.clone(), kind: ItemKind::File, kinship: None };
                        let items = free.iter().map(|(path, _)| item(path)).collect();
                        suggestions.push(Suggestion { aim, items, changed: *changed });
                    }
                }
            }
        }
        let first = |s: &Suggestion| s.items.first().map(|item| item.path.to_string());
        suggestions.sort_by(|a, b| Reverse(a.changed).cmp(&Reverse(b.changed)).then_with(|| first(a).cmp(&first(b))));
        suggestions
    }

    /// Does what `suggestion` says; returns the project that has its items now, `None` where that is gone.
    pub fn accept(&mut self, suggestion: &Suggestion, case: PathCase) -> Option<ProjectId> {
        let id = match &suggestion.aim {
            Aim::NewProject { name, .. } => self.add_project(name.clone()),
            Aim::Files(project) => *project,
        };
        let project = self.project_mut(id)?;
        for item in &suggestion.items {
            project.files.add(item.path.clone(), item.kind, case);
        }
        self.withdraw(&suggestion.subjects(), case);
        Some(id)
    }
}
