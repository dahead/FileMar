//! Batch rename: computes new names for a selection (preview) and executes the renames (see
//! [`execute`]). Order of operations per item: search/replace, pattern, case, cleanup, checks.

mod execute;
mod pattern;

pub use execute::{Rename, RenameError, RenameResult, execute, rename_one};

use pattern::{Fill, Pattern};

use crate::listing::ItemKind;
use crate::path::PathCase;
use crate::path::{FileName, NameParts, NameRules, NameShape};
use crate::time::Timestamp;
use filemar_i18n::{Choice, tr_mark};
use regex::{NoExpand, Regex, RegexBuilder};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    NameOnly,
    ExtensionOnly,
    NameAndExtension,
}

impl Choice for Scope {
    const ALL: &'static [Self] = &[Scope::NameOnly, Scope::ExtensionOnly, Scope::NameAndExtension];

    fn label(self) -> &'static str {
        match self {
            Scope::NameOnly => tr_mark!("common.name"),
            Scope::ExtensionOnly => tr_mark!("common.extension"),
            Scope::NameAndExtension => tr_mark!("rename.name_extension"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CaseChange {
    #[default]
    Unchanged,
    Lower,
    Upper,
    Title,
}

impl Choice for CaseChange {
    const ALL: &'static [Self] = &[CaseChange::Unchanged, CaseChange::Lower, CaseChange::Upper, CaseChange::Title];

    fn label(self) -> &'static str {
        match self {
            CaseChange::Unchanged => tr_mark!("rename.unchanged"),
            CaseChange::Lower => tr_mark!("rename.lowercase"),
            CaseChange::Upper => tr_mark!("rename.uppercase"),
            CaseChange::Title => tr_mark!("rename.title_case"),
        }
    }
}

/// How the search text is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchMode {
    /// As it is.
    #[default]
    Text,
    /// As a regular expression; the replacement may use `$1`, `${name}`.
    Regex,
}

/// How many digits the counter `{n}` has at least (zero-padded): 1 to 10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Digits(u8);

impl Digits {
    pub const MIN: u8 = 1;
    pub const MAX: u8 = 10;

    /// `digits` when it is 1 to 10.
    pub fn new(digits: u8) -> Option<Digits> {
        (Self::MIN..=Self::MAX).contains(&digits).then_some(Digits(digits))
    }

    pub fn get(self) -> u8 {
        self.0
    }

    fn width(self) -> usize {
        usize::from(self.0)
    }
}

impl Default for Digits {
    fn default() -> Self {
        Digits(1)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameOptions {
    pub search: String,
    pub replace: String,
    pub mode: SearchMode,
    pub match_case: bool,
    /// Replace every match, not only the first.
    pub replace_all: bool,
    pub scope: Scope,
    /// Tokens: `{name}` (stem after search/replace), `{n}` (counter), `{date}` (modified, local), `{today}`.
    pub pattern: String,
    pub start: u32,
    pub digits: Digits,
    pub case: CaseChange,
}

impl Default for RenameOptions {
    fn default() -> Self {
        Self {
            search: String::new(),
            replace: String::new(),
            mode: SearchMode::Text,
            match_case: false,
            replace_all: true,
            scope: Scope::NameOnly,
            pattern: "{name}".into(),
            start: 1,
            digits: Digits::default(),
            case: CaseChange::Unchanged,
        }
    }
}

/// An item to rename, in display order (the counter follows this order).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameSource {
    pub name: FileName,
    pub kind: ItemKind,
    /// Last write time.
    pub modified: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenameProblem {
    InvalidRegex,
    EmptyName,
    InvalidCharacters,
    ReservedName,
    /// Two items would get the same name.
    Duplicate,
    /// Another item in the folder already has this name.
    AlreadyExists,
}

impl RenameProblem {
    pub fn message(self) -> &'static str {
        match self {
            RenameProblem::InvalidRegex => filemar_i18n::t("rename.invalid_regular_expression"),
            RenameProblem::EmptyName => filemar_i18n::t("rename.empty_name"),
            RenameProblem::InvalidCharacters => filemar_i18n::t("rename.invalid_characters"),
            RenameProblem::ReservedName => filemar_i18n::t("rename.reserved_name"),
            RenameProblem::Duplicate => filemar_i18n::t("rename.duplicate_name"),
            RenameProblem::AlreadyExists => filemar_i18n::t("common.already_exists"),
        }
    }
}

/// A search text that is no valid regular expression, and why.
#[derive(Clone, Debug)]
pub struct RegexError(regex::Error);

impl std::fmt::Display for RegexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for RegexError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenamePreview {
    pub old: FileName,
    /// The name it would get; not a valid name where `problem` says so.
    pub new: String,
    pub problem: Option<RenameProblem>,
}

impl RenamePreview {
    /// Will this item be renamed?
    pub fn is_change(&self) -> bool {
        self.problem.is_none() && self.new != self.old.as_str()
    }
}

/// What the preview needs to know about the target folder.
pub struct FolderContext<'a> {
    pub rules: NameRules,
    pub case: PathCase,
    /// Does a name exist in the folder? (Sources are excluded by the caller's check order.)
    pub exists: &'a dyn Fn(&str) -> bool,
    /// Local dates (the date part of the chosen date format, safe in file names): of a time, and of today.
    pub date: &'a dyn Fn(Timestamp) -> String,
    pub today: String,
}

/// Computes the new name of every source and its problems.
pub fn preview(sources: &[RenameSource], options: &RenameOptions, ctx: &FolderContext) -> Vec<RenamePreview> {
    let search = match compile(options) {
        Ok(search) => search,
        Err(_) => {
            let problem = Some(RenameProblem::InvalidRegex);
            return sources
                .iter()
                .map(|s| RenamePreview { old: s.name.clone(), new: s.name.to_string(), problem })
                .collect();
        }
    };
    let pattern = Pattern::parse(&options.pattern);
    let mut previews: Vec<RenamePreview> = sources
        .iter()
        .enumerate()
        .map(|(index, src)| {
            let new = new_name(src, index, options, &pattern, search.as_ref(), ctx);
            let problem = ctx.rules.problem(&new).map(|p| match p {
                crate::path::NameProblem::Empty => RenameProblem::EmptyName,
                crate::path::NameProblem::InvalidCharacters => RenameProblem::InvalidCharacters,
                crate::path::NameProblem::Reserved => RenameProblem::ReservedName,
            });
            RenamePreview { old: src.name.clone(), new, problem }
        })
        .collect();
    mark_collisions(&mut previews, ctx);
    previews
}

fn compile(options: &RenameOptions) -> Result<Option<Regex>, RegexError> {
    if options.search.is_empty() {
        return Ok(None);
    }
    let source = match options.mode {
        SearchMode::Text => regex::escape(&options.search),
        SearchMode::Regex => options.search.clone(),
    };
    RegexBuilder::new(&source).case_insensitive(!options.match_case).build().map(Some).map_err(RegexError)
}

fn replace(text: &str, re: &Regex, options: &RenameOptions) -> String {
    let limit = if options.replace_all { 0 } else { 1 };
    match options.mode {
        SearchMode::Regex => re.replacen(text, limit, options.replace.as_str()).into_owned(),
        SearchMode::Text => re.replacen(text, limit, NoExpand(&options.replace)).into_owned(),
    }
}

fn new_name(
    src: &RenameSource,
    index: usize,
    o: &RenameOptions,
    pattern: &Pattern,
    re: Option<&Regex>,
    ctx: &FolderContext,
) -> String {
    let shape = NameShape::of(src.kind);
    let NameParts { stem, ext } = shape.split(src.name.as_str());
    let ext = ext.strip_prefix('.').unwrap_or(ext);
    let (mut stem, mut ext) = (stem.to_owned(), ext.to_owned());
    if let Some(re) = re {
        match o.scope {
            Scope::NameOnly => stem = replace(&stem, re, o),
            Scope::ExtensionOnly => ext = replace(&ext, re, o),
            Scope::NameAndExtension => {
                let full = replace(src.name.as_str(), re, o);
                let NameParts { stem: s, ext: e } = shape.split(&full);
                (stem, ext) = (s.to_owned(), e.strip_prefix('.').unwrap_or(e).to_owned());
            }
        }
    }
    if o.scope != Scope::ExtensionOnly && !pattern.keeps_name() {
        let counter = o.start.saturating_add(index as u32);
        let date = src.modified.map(ctx.date).unwrap_or_default();
        let fill = Fill { name: &stem, counter, digits: o.digits, date: &date, today: &ctx.today };
        let expanded = pattern.expand(&fill);
        // An empty token ({date} of an item without a date) must not leave "name .ext".
        stem = expanded.trim().to_owned();
    }
    if o.scope != Scope::ExtensionOnly {
        stem = change_case(&stem, o.case);
    }
    if o.scope != Scope::NameOnly {
        ext = change_case(&ext, o.case);
    }
    let full = if ext.is_empty() { stem } else { format!("{stem}.{ext}") };
    ctx.rules.clean(&full).to_owned()
}

pub(crate) fn change_case(s: &str, case: CaseChange) -> String {
    match case {
        CaseChange::Unchanged => s.to_owned(),
        CaseChange::Lower => s.to_lowercase(),
        CaseChange::Upper => s.to_uppercase(),
        CaseChange::Title => {
            let mut out = String::with_capacity(s.len());
            let mut word_start = true;
            for c in s.chars() {
                if word_start && c.is_alphabetic() {
                    out.extend(c.to_uppercase());
                } else {
                    out.extend(c.to_lowercase());
                }
                word_start = !c.is_alphanumeric() && c != '\'';
            }
            out
        }
    }
}

/// Marks duplicates among the new names, then names taken by files that are not being renamed. An item with a
/// problem keeps its name, so a target equal to its name is taken too; that can stop further items, so this repeats
/// until nothing changes (the folder is asked about a name once).
fn mark_collisions(previews: &mut [RenamePreview], ctx: &FolderContext) {
    let sources: std::collections::HashSet<String> =
        previews.iter().map(|p| ctx.case.key(p.old.as_str()).into_owned()).collect();
    let mut first = true;
    loop {
        // The names that stay: of items that are skipped.
        let staying: std::collections::HashSet<String> = previews
            .iter()
            .filter(|p| p.problem.is_some())
            .map(|p| ctx.case.key(p.old.as_str()).into_owned())
            .collect();
        let mut counts: HashMap<String, usize> = HashMap::new();
        for p in previews.iter().filter(|p| p.problem.is_none()) {
            *counts.entry(ctx.case.key(&p.new).into_owned()).or_default() += 1;
        }
        let mut changed = false;
        for p in previews.iter_mut().filter(|p| p.problem.is_none() && p.new != p.old.as_str()) {
            let key = ctx.case.key(&p.new).into_owned();
            p.problem = if counts[&key] > 1 {
                Some(RenameProblem::Duplicate)
            } else if staying.contains(&key) || (first && !sources.contains(&key) && (ctx.exists)(&p.new)) {
                Some(RenameProblem::AlreadyExists)
            } else {
                continue;
            };
            changed = true;
        }
        if !changed {
            return;
        }
        first = false;
    }
}
