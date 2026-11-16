//! Batch rename: computes new names for a selection (preview) and executes the renames (see
//! [`execute`]). Order of operations per item: search/replace, pattern, case, cleanup, checks.

mod execute;
mod many;
mod pattern;

pub use execute::{RenameResult, execute, is_case_alias, rename_case};
pub use many::{execute_many, rename_many_job};

use crate::naming::{NameRules, split_name};
use crate::paths::PathCase;
use regex::{NoExpand, Regex, RegexBuilder};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    NameOnly,
    ExtensionOnly,
    NameAndExtension,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CaseChange {
    #[default]
    Unchanged,
    Lower,
    Upper,
    Title,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameOptions {
    pub search: String,
    pub replace: String,
    /// `search` is a regular expression; `replace` may use `$1`, `${name}`.
    pub use_regex: bool,
    pub match_case: bool,
    /// Replace every match, not only the first.
    pub replace_all: bool,
    pub scope: Scope,
    /// Tokens: `{name}` (stem after search/replace), `{n}` (counter), `{date}` (modified, local), `{today}`.
    pub pattern: String,
    pub start: u32,
    /// Minimum digits of `{n}` (zero-padded), 1..=10.
    pub digits: u8,
    pub case: CaseChange,
}

impl Default for RenameOptions {
    fn default() -> Self {
        Self {
            search: String::new(),
            replace: String::new(),
            use_regex: false,
            match_case: false,
            replace_all: true,
            scope: Scope::NameOnly,
            pattern: "{name}".into(),
            start: 1,
            digits: 1,
            case: CaseChange::Unchanged,
        }
    }
}

/// An item to rename, in display order (the counter follows this order).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameSource {
    pub name: String,
    pub is_dir: bool,
    /// Last write time, Unix seconds (0 = unknown).
    pub modified: i64,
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
            RenameProblem::InvalidRegex => crate::i18n::t("rename.invalid_regular_expression"),
            RenameProblem::EmptyName => crate::i18n::t("rename.empty_name"),
            RenameProblem::InvalidCharacters => crate::i18n::t("rename.invalid_characters"),
            RenameProblem::ReservedName => crate::i18n::t("rename.reserved_name"),
            RenameProblem::Duplicate => crate::i18n::t("rename.duplicate_name"),
            RenameProblem::AlreadyExists => crate::i18n::t("common.already_exists"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenamePreview {
    pub old: String,
    pub new: String,
    pub problem: Option<RenameProblem>,
}

impl RenamePreview {
    /// Will this item be renamed?
    pub fn is_change(&self) -> bool {
        self.problem.is_none() && self.new != self.old
    }
}

/// What the preview needs to know about the target folder.
pub struct FolderContext<'a> {
    pub rules: NameRules,
    pub case: PathCase,
    /// Does a name exist in the folder? (Sources are excluded by the caller's check order.)
    pub exists: &'a dyn Fn(&str) -> bool,
    /// Local dates (the date part of the chosen date format, safe in file names): of a Unix time, and of today.
    pub date: &'a dyn Fn(i64) -> String,
    pub today: String,
}

/// Computes the new name of every source and its problems.
pub fn preview(sources: &[RenameSource], options: &RenameOptions, ctx: &FolderContext) -> Vec<RenamePreview> {
    let search = match compile(options) {
        Ok(search) => search,
        Err(()) => {
            let problem = Some(RenameProblem::InvalidRegex);
            return sources
                .iter()
                .map(|s| RenamePreview { old: s.name.clone(), new: s.name.clone(), problem })
                .collect();
        }
    };
    let mut previews: Vec<RenamePreview> = sources
        .iter()
        .enumerate()
        .map(|(index, src)| {
            let new = new_name(src, index, options, search.as_ref(), ctx);
            let problem = ctx.rules.problem(&new).map(|p| match p {
                crate::naming::NameProblem::Empty => RenameProblem::EmptyName,
                crate::naming::NameProblem::InvalidCharacters => RenameProblem::InvalidCharacters,
                crate::naming::NameProblem::Reserved => RenameProblem::ReservedName,
            });
            RenamePreview { old: src.name.clone(), new, problem }
        })
        .collect();
    mark_collisions(&mut previews, ctx);
    previews
}

fn compile(options: &RenameOptions) -> Result<Option<Regex>, ()> {
    if options.search.is_empty() {
        return Ok(None);
    }
    let source = if options.use_regex { options.search.clone() } else { regex::escape(&options.search) };
    RegexBuilder::new(&source).case_insensitive(!options.match_case).build().map(Some).map_err(|_| ())
}

fn replace(text: &str, re: &Regex, options: &RenameOptions) -> String {
    let limit = if options.replace_all { 0 } else { 1 };
    if options.use_regex {
        re.replacen(text, limit, options.replace.as_str()).into_owned()
    } else {
        re.replacen(text, limit, NoExpand(&options.replace)).into_owned()
    }
}

fn new_name(src: &RenameSource, index: usize, o: &RenameOptions, re: Option<&Regex>, ctx: &FolderContext) -> String {
    let (stem, ext) = split_name(&src.name, src.is_dir);
    let ext = ext.strip_prefix('.').unwrap_or(ext);
    let (mut stem, mut ext) = (stem.to_owned(), ext.to_owned());
    if let Some(re) = re {
        match o.scope {
            Scope::NameOnly => stem = replace(&stem, re, o),
            Scope::ExtensionOnly => ext = replace(&ext, re, o),
            Scope::NameAndExtension => {
                let full = replace(&src.name, re, o);
                let (s, e) = split_name(&full, src.is_dir);
                (stem, ext) = (s.to_owned(), e.strip_prefix('.').unwrap_or(e).to_owned());
            }
        }
    }
    if o.scope != Scope::ExtensionOnly && !o.pattern.is_empty() && !o.pattern.eq_ignore_ascii_case("{name}") {
        let counter = o.start.saturating_add(index as u32);
        let date = if src.modified != 0 { (ctx.date)(src.modified) } else { String::new() };
        let expanded = pattern::expand(&o.pattern, &stem, counter, o.digits.clamp(1, 10), &date, &ctx.today);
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

pub fn change_case(s: &str, case: CaseChange) -> String {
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
        previews.iter().map(|p| ctx.case.key(&p.old).into_owned()).collect();
    let mut first = true;
    loop {
        // The names that stay: of items that are skipped.
        let staying: std::collections::HashSet<String> =
            previews.iter().filter(|p| p.problem.is_some()).map(|p| ctx.case.key(&p.old).into_owned()).collect();
        let mut counts: HashMap<String, usize> = HashMap::new();
        for p in previews.iter().filter(|p| p.problem.is_none()) {
            *counts.entry(ctx.case.key(&p.new).into_owned()).or_default() += 1;
        }
        let mut changed = false;
        for p in previews.iter_mut().filter(|p| p.problem.is_none() && p.new != p.old) {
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

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
