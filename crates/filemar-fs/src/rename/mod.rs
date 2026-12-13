//! Batch rename: computes new names for a selection from a [`RenameRecipe`] (preview), shows what changes in each
//! name ([`diff`]) and executes the renames ([`execute`]). Order of operations per item: the replacements in order,
//! pattern, case, cleanup, checks.

mod diff;
mod execute;
mod pattern;
mod recipe;

pub use diff::{NameDiff, diff};
pub use execute::{Rename, RenameError, RenameResult, execute, rename_one};
pub use recipe::{
    CaseChange, CaseRule, CompiledReplacement, Counter, Digits, RegexError, RenameRecipe, Replacement, Scope,
    SearchMode,
};

use pattern::{Fill, Pattern};

use crate::listing::ItemKind;
use crate::path::PathCase;
use crate::path::{FileName, NameParts, NameRules, NameShape};
use crate::time::Timestamp;
use std::collections::HashMap;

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
pub fn preview(sources: &[RenameSource], recipe: &RenameRecipe, ctx: &FolderContext) -> Vec<RenamePreview> {
    let rules: Result<Vec<_>, RegexError> =
        recipe.replacements.iter().filter_map(|r| r.compile().transpose()).collect();
    let Ok(rules) = rules else {
        let problem = Some(RenameProblem::InvalidRegex);
        return sources
            .iter()
            .map(|s| RenamePreview { old: s.name.clone(), new: s.name.to_string(), problem })
            .collect();
    };
    let pattern = Pattern::parse(&recipe.pattern);
    let mut previews: Vec<RenamePreview> = sources
        .iter()
        .enumerate()
        .map(|(index, src)| {
            let new = new_name(src, index, recipe, &pattern, &rules, ctx);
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

/// A name split into its stem and its extension (without the dot) while the recipe works on it.
struct Parts {
    stem: String,
    ext: String,
}

impl Parts {
    fn split(shape: NameShape, name: &str) -> Parts {
        let NameParts { stem, ext } = shape.split(name);
        Parts { stem: stem.to_owned(), ext: ext.strip_prefix('.').unwrap_or(ext).to_owned() }
    }

    fn join(&self) -> String {
        if self.ext.is_empty() { self.stem.clone() } else { format!("{}.{}", self.stem, self.ext) }
    }

    /// Applies `f` to the part(s) `scope` names; the whole name is split again afterwards.
    fn change(&mut self, scope: Scope, shape: NameShape, f: impl Fn(&str) -> String) {
        match scope {
            Scope::NameOnly => self.stem = f(&self.stem),
            Scope::ExtensionOnly => self.ext = f(&self.ext),
            Scope::NameAndExtension => *self = Parts::split(shape, &f(&self.join())),
        }
    }
}

fn new_name(
    src: &RenameSource,
    index: usize,
    recipe: &RenameRecipe,
    pattern: &Pattern,
    rules: &[CompiledReplacement<'_>],
    ctx: &FolderContext,
) -> String {
    let shape = NameShape::of(src.kind);
    let mut parts = Parts::split(shape, src.name.as_str());
    for rule in rules {
        parts.change(rule.scope(), shape, |text| rule.apply(text));
    }
    if !pattern.keeps_name() {
        let counter = recipe.counter.start.saturating_add(index as u32);
        let date = src.modified.map(ctx.date).unwrap_or_default();
        let fill = Fill { name: &parts.stem, counter, digits: recipe.counter.digits, date: &date, today: &ctx.today };
        // An empty token ({date} of an item without a date) must not leave "name .ext".
        parts.stem = pattern.expand(&fill).trim().to_owned();
    }
    let case = recipe.case;
    if case.change != CaseChange::Unchanged {
        parts.change(case.scope, shape, |text| case.change.apply(text));
    }
    ctx.rules.clean(&parts.join()).to_owned()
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
