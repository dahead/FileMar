//! What a batch rename will do: the items with the user's choice for each (left out, a name typed by hand), the
//! recipe and the preview computed from them on the UI thread (names in memory, no I/O), and what changes in the
//! names that are shown.

use filemar_fs::path::PathKey;
use filemar_fs::rename::{
    self, FolderContext, Inclusion, NameChoice, NameDiff, Rename, RenameItem, RenamePreview, RenameRecipe, RenameSource,
};
use filemar_fs::time::Timestamp;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// How many items are included: what the check box above the column shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Coverage {
    All,
    Some,
    None,
}

pub(super) struct RenamePlan {
    folder: PathBuf,
    items: Vec<RenameItem>,
    /// Name keys (case rules of the platform) of everything in the folder.
    existing: HashSet<PathKey>,
    recipe: RenameRecipe,
    /// The recipe the previews were computed for; `None` after a choice changed.
    computed: Option<RenameRecipe>,
    previews: Vec<RenamePreview>,
    /// What changes in each name, by index: made when its row is drawn, dropped with the previews.
    diffs: HashMap<usize, NameDiff>,
}

/// `{date}` / `{today}`: the date part of the date format chosen in the settings.
fn date(time: Timestamp) -> String {
    let mut out = String::new();
    filemar_ui_base::format::date_format().write_date(Some(time), &mut out);
    out
}

impl RenamePlan {
    /// Renames `sources` in `folder`; `existing` holds the name keys of everything in the folder (conflicts).
    pub(super) fn new(
        folder: PathBuf,
        sources: Vec<RenameSource>,
        existing: HashSet<PathKey>,
        recipe: RenameRecipe,
    ) -> Self {
        let mut plan = RenamePlan {
            folder,
            items: sources.into_iter().map(RenameItem::new).collect(),
            existing,
            recipe,
            computed: None,
            previews: Vec::new(),
            diffs: HashMap::new(),
        };
        plan.recompute();
        plan
    }

    /// Changes the recipe and updates the preview when it differs from the one it was computed for.
    pub(super) fn change(&mut self, f: impl FnOnce(&mut RenameRecipe)) {
        f(&mut self.recipe);
        self.recompute();
    }

    fn recompute(&mut self) {
        if self.computed.as_ref() == Some(&self.recipe) {
            return;
        }
        let case = filemar_platform::current().path_case();
        let exists = |name: &str| self.existing.contains(&case.path_key(Path::new(name)));
        let ctx = FolderContext {
            rules: filemar_platform::current().name_rules(),
            case,
            exists: &exists,
            date: &date,
            today: date(Timestamp::now()),
        };
        self.previews = rename::preview(&self.items, &self.recipe, &ctx);
        self.diffs.clear();
        self.computed = Some(self.recipe.clone());
    }

    /// Changes the choice for the item at `index` and updates the preview.
    fn choose(&mut self, index: usize, f: impl FnOnce(&mut RenameItem)) {
        let Some(item) = self.items.get_mut(index) else { return };
        f(item);
        self.computed = None;
        self.recompute();
    }

    /// Includes the item at `index` or leaves it out.
    pub(super) fn toggle(&mut self, index: usize) {
        self.choose(index, |i| i.choice.inclusion = i.choice.inclusion.toggled());
    }

    /// Includes every item, or leaves every item out when all are included.
    pub(super) fn toggle_all(&mut self) {
        let to = if self.coverage() == Coverage::All { Inclusion::LeftOut } else { Inclusion::Included };
        self.items.iter_mut().for_each(|i| i.choice.inclusion = to);
        self.computed = None;
        self.recompute();
    }

    pub(super) fn coverage(&self) -> Coverage {
        let included = self.items.iter().filter(|i| i.choice.inclusion == Inclusion::Included).count();
        match included {
            0 => Coverage::None,
            n if n == self.items.len() => Coverage::All,
            _ => Coverage::Some,
        }
    }

    /// Gives the item at `index` its name from `name` (typed by hand or the recipe's again); includes it.
    pub(super) fn set_name(&mut self, index: usize, name: NameChoice) {
        self.choose(index, |i| {
            i.choice.name = name;
            i.choice.inclusion = Inclusion::Included;
        });
    }

    /// The item at `index` (what it is and what was chosen for it).
    pub(super) fn item(&self, index: usize) -> Option<&RenameItem> {
        self.items.get(index)
    }

    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }

    pub(super) fn recipe(&self) -> &RenameRecipe {
        &self.recipe
    }

    /// How many items were chosen in the list.
    pub(super) fn count(&self) -> usize {
        self.items.len()
    }

    pub(super) fn previews(&self) -> &[RenamePreview] {
        &self.previews
    }

    /// What changes in the name at `index` (empty when it does not change or cannot be taken).
    pub(super) fn diff(&mut self, index: usize) -> &NameDiff {
        let preview = &self.previews[index];
        self.diffs.entry(index).or_insert_with(|| match preview.problem {
            None => rename::diff(preview.old.as_str(), &preview.new),
            Some(_) => NameDiff::default(),
        })
    }

    /// How many names change.
    pub(super) fn changes(&self) -> usize {
        self.previews.iter().filter(|r| r.is_change()).count()
    }

    /// How many names cannot be taken (they are skipped).
    pub(super) fn problems(&self) -> usize {
        self.previews.iter().filter(|r| r.problem.is_some()).count()
    }

    /// Every change, for the worker.
    pub(super) fn renames(&self) -> Vec<Rename> {
        let rename = |r: &RenamePreview| Rename { old: r.old.as_str().into(), new: r.new.clone().into() };
        self.previews.iter().filter(|r| r.is_change()).map(rename).collect()
    }
}
