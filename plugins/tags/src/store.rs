//! What the plugin keeps in its storage folder: the tags the user defined (`tags.tsv`: id, name, color) and the
//! index of tagged items (`index.tsv`: path, tags). The attributes in the files stay the truth – they cannot be
//! searched, so the index is the cache the lists of tagged items come from; it learns from every folder shown and every
//! tag set, and forgets items that lost their tags or are gone.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

/// A tag the user defined (or one found in a file).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    /// Stable for the tag's life: names the plugin's mark and icon of it.
    pub id: u32,
    pub name: String,
    /// `0xRRGGBB`.
    pub color: u32,
}

impl Tag {
    pub fn mark_id(&self) -> String {
        format!("tag-{}", self.id)
    }

    pub fn icon_id(&self) -> String {
        format!("dot-{}", self.id)
    }

    /// The id of the node type of the tag's node (each tag has its own, drawn with the tag's dot).
    pub fn type_id(&self) -> String {
        format!("kind-{}", self.id)
    }

    /// The id of the tag's node below the root: its own id, so the node keeps its address when it is renamed.
    pub fn node_id(&self) -> String {
        self.id.to_string()
    }
}

/// The colors a tag can have: (name, `0xRRGGBB`).
pub const COLORS: [(&str, u32); 8] = [
    ("Red", 0xE5484D),
    ("Orange", 0xF76B15),
    ("Yellow", 0xD4A20E),
    ("Green", 0x30A46C),
    ("Blue", 0x0090FF),
    ("Purple", 0x8E4EC6),
    ("Pink", 0xD6409F),
    ("Gray", 0x8B8D98),
];

/// Tags found in files but not defined get this color.
const FOUND_COLOR: u32 = 0x8B8D98;

/// Why a name cannot be a tag; `None`: it can.
pub fn invalid_name(name: &str) -> Option<&'static str> {
    if name.trim().is_empty() {
        Some("Enter a name.")
    } else if name.contains([',', '\t', '\n', '\r']) {
        Some("A tag name cannot contain a comma.")
    } else if name.len() > 100 {
        Some("The name is too long.")
    } else {
        None
    }
}

#[derive(Debug, Default)]
pub struct Store {
    dir: PathBuf,
    pub tags: Vec<Tag>,
    next_id: u32,
    /// Path → its tags, in the attribute's order.
    pub index: BTreeMap<String, Vec<String>>,
    /// There was no `tags.tsv`: the tags are the default ones and not saved yet.
    pub first_start: bool,
}

/// What a look at an indexed item found ([`Store::learn`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// Its tags as the file has them now (none: it lost them).
    Tags(Vec<String>),
    /// The item is gone, its folder is there: deleted or renamed.
    Gone,
    /// Nothing can be said: its folder is not there (a volume that is not mounted, a share that is away) or the
    /// attribute cannot be read. The index keeps what it knows.
    Unknown,
}

/// Looks at `path` (file access: on the worker only).
pub fn look(path: &Path) -> Seen {
    match crate::attrs::read(path) {
        Ok(tags) if !tags.is_empty() => Seen::Tags(tags),
        // Windows reads a missing file like one without tags (its stream is missing as well): look at the file.
        read if path.symlink_metadata().is_ok() => read.map_or(Seen::Unknown, Seen::Tags),
        _ if path.parent().is_some_and(Path::is_dir) => Seen::Gone,
        _ => Seen::Unknown,
    }
}

impl Store {
    /// Reads the storage folder `dir`; without `tags.tsv` (the first start) the colors are the tags, named by
    /// `translate`. Only a file that is not there is a first start: one that cannot be read (locked for a moment,
    /// no permission) is an error, so the user's tags are not replaced by the defaults.
    pub fn load(dir: &Path, translate: impl Fn(&str) -> String) -> io::Result<Store> {
        let mut store = Store { dir: dir.to_path_buf(), ..Store::default() };
        match std::fs::read(dir.join("tags.tsv")) {
            Ok(bytes) => {
                // A damaged byte costs its own line, not the file.
                let text = String::from_utf8_lossy(&bytes);
                for line in text.lines() {
                    let mut parts = line.split('\t');
                    let (Some(id), Some(name), Some(color)) = (parts.next(), parts.next(), parts.next()) else {
                        continue;
                    };
                    let (Ok(id), Ok(color)) = (id.parse(), u32::from_str_radix(color.trim_start_matches('#'), 16))
                    else {
                        continue;
                    };
                    if invalid_name(name).is_none() && store.tag(name).is_none() {
                        store.tags.push(Tag { id, name: name.to_owned(), color });
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                for (name, color) in COLORS {
                    store.tags.push(Tag { id: store.tags.len() as u32 + 1, name: translate(name), color });
                }
                store.first_start = true;
            }
            Err(e) => return Err(e),
        }
        store.next_id = store.tags.iter().map(|t| t.id).max().unwrap_or(0) + 1;
        if let Ok(bytes) = std::fs::read(dir.join("index.tsv")) {
            for line in String::from_utf8_lossy(&bytes).lines() {
                if let Some((path, tags)) = line.split_once('\t') {
                    let tags = crate::attrs::parse(tags);
                    if !tags.is_empty() {
                        store.index.insert(path.to_owned(), tags);
                    }
                }
            }
        }
        Ok(store)
    }

    /// Writes `tags.tsv`.
    pub fn save_tags(&self) -> io::Result<()> {
        let text: String = self.tags.iter().map(|t| format!("{}\t{}\t#{:06X}\n", t.id, t.name, t.color)).collect();
        write_atomic(&self.dir.join("tags.tsv"), &text)
    }

    /// Writes `index.tsv`.
    pub fn save_index(&self) -> io::Result<()> {
        let mut text = String::new();
        for (path, tags) in &self.index {
            text.push_str(path);
            text.push('\t');
            text.push_str(&crate::attrs::format(tags));
            text.push('\n');
        }
        write_atomic(&self.dir.join("index.tsv"), &text)
    }

    pub fn tag(&self, name: &str) -> Option<&Tag> {
        self.tags.iter().find(|t| t.name == name)
    }

    /// Defines a tag (the caller checked the name).
    pub fn add_tag(&mut self, name: &str, color: u32) -> Tag {
        let tag = Tag { id: self.next_id, name: name.to_owned(), color };
        self.next_id += 1;
        self.tags.push(tag.clone());
        tag
    }

    /// Defines the tags among `names` that are not defined yet (found in files); returns them.
    pub fn define_found<'a>(&mut self, names: impl IntoIterator<Item = &'a String>) -> Vec<Tag> {
        let mut new = Vec::new();
        for name in names {
            if self.tag(name).is_none() && invalid_name(name).is_none() {
                new.push(self.add_tag(name, FOUND_COLOR));
            }
        }
        new
    }

    /// Records the tags of `path` (none: forgets it); true when the index changed.
    pub fn set_item(&mut self, path: &str, tags: Vec<String>) -> bool {
        if tags.is_empty() {
            return self.index.remove(path).is_some();
        }
        if self.index.get(path) == Some(&tags) {
            return false;
        }
        self.index.insert(path.to_owned(), tags);
        true
    }

    /// Takes what a look at indexed items found; true when the index changed.
    pub fn learn(&mut self, seen: Vec<(String, Seen)>) -> bool {
        let mut changed = false;
        for (path, seen) in seen {
            changed |= match seen {
                Seen::Tags(tags) => self.set_item(&path, tags),
                Seen::Gone => self.index.remove(&path).is_some(),
                Seen::Unknown => false,
            };
        }
        changed
    }

    /// Takes what a folder read found (each tagged item's path and tags): the folder's other items are forgotten,
    /// except those of `unread` (items whose attribute could not be read). True when the index changed. Looks only
    /// at the folder's range of the index.
    pub fn reconcile_folder(&mut self, folder: &Path, found: &[(String, Vec<String>)], unread: &[String]) -> bool {
        let keep: HashSet<&str> =
            found.iter().map(|(p, _)| p.as_str()).chain(unread.iter().map(String::as_str)).collect();
        let gone: Vec<String> = self
            .folder_entries(&folder.to_string_lossy())
            .filter(|(path, ..)| !keep.contains(path.as_str()))
            .map(|(path, ..)| path.clone())
            .collect();
        let mut changed = !gone.is_empty();
        for path in &gone {
            self.index.remove(path);
        }
        for (path, tags) in found {
            changed |= self.set_item(path, tags.clone());
        }
        changed
    }

    /// How many indexed items have each tag, in one pass over the index.
    pub fn counts(&self) -> HashMap<&str, usize> {
        let mut counts = HashMap::new();
        for tag in self.index.values().flatten() {
            *counts.entry(tag.as_str()).or_insert(0) += 1;
        }
        counts
    }

    /// The indexed items directly inside `folder`, as (path, name, tags), in name order: one range of the sorted
    /// index.
    pub fn folder_entries<'a>(
        &'a self,
        folder: &str,
    ) -> impl Iterator<Item = (&'a String, &'a str, &'a Vec<String>)> + 'a {
        let prefix = folder_prefix(folder);
        let start = (std::ops::Bound::Included(prefix.as_str()), std::ops::Bound::Unbounded);
        self.index
            .range::<str, _>(start)
            .map_while(move |(path, tags)| Some((path, path.strip_prefix(prefix.as_str())?, tags)))
            .filter(|(_, name, _)| !name.is_empty() && !name.contains(['/', std::path::MAIN_SEPARATOR]))
    }

    /// The indexed items with tag `tag` (`None`: every tagged item).
    pub fn items(&self, tag: Option<&str>) -> Vec<String> {
        self.index
            .iter()
            .filter(|(_, tags)| tag.is_none_or(|t| tags.iter().any(|x| x == t)))
            .map(|(p, _)| p.clone())
            .collect()
    }

    /// Renames tag `old` in the definitions. The index follows file by file, as each file is changed
    /// ([`Store::set_item`]): a file that still has the old name keeps it in the index too.
    pub fn rename(&mut self, old: &str, new: &str) {
        if let Some(tag) = self.tags.iter_mut().find(|t| t.name == old) {
            tag.name = new.to_owned();
        }
    }

    /// Removes tag `name` from the definitions (the index follows file by file, see [`Store::rename`]); returns
    /// it.
    pub fn delete(&mut self, name: &str) -> Option<Tag> {
        let at = self.tags.iter().position(|t| t.name == name)?;
        Some(self.tags.remove(at))
    }
}

/// `folder` with the separator its items' paths have after it (`/a` → `/a/`, `/` stays).
fn folder_prefix(folder: &str) -> String {
    if folder.ends_with(['/', std::path::MAIN_SEPARATOR]) {
        folder.to_owned()
    } else {
        format!("{folder}{}", std::path::MAIN_SEPARATOR)
    }
}

/// Writes `path` through a temporary file, so a crash never leaves half a file.
fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
