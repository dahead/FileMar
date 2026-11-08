//! What the plugin keeps in its storage folder: the tags the user defined (`tags.tsv`: id, name, color) and the
//! index of tagged items (`index.tsv`: path, tags). The attributes in the files stay the truth – they cannot be
//! searched, so the index is the cache the virtual folders list from; it learns from every folder shown and every
//! tag set, and forgets items that lost their tags or are gone.

use std::collections::BTreeMap;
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
}

impl Store {
    /// Reads the storage folder `dir`; without `tags.tsv` (the first start) the colors are the tags, named by
    /// `translate`.
    pub fn load(dir: &Path, translate: impl Fn(&str) -> String) -> Store {
        let mut store = Store { dir: dir.to_path_buf(), ..Store::default() };
        match std::fs::read_to_string(dir.join("tags.tsv")) {
            Ok(text) => {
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
            Err(_) => {
                for (name, color) in COLORS {
                    store.tags.push(Tag { id: store.tags.len() as u32 + 1, name: translate(name), color });
                }
            }
        }
        store.next_id = store.tags.iter().map(|t| t.id).max().unwrap_or(0) + 1;
        if let Ok(text) = std::fs::read_to_string(dir.join("index.tsv")) {
            for line in text.lines() {
                if let Some((path, tags)) = line.split_once('\t') {
                    let tags = crate::attrs::parse(tags);
                    if !tags.is_empty() {
                        store.index.insert(path.to_owned(), tags);
                    }
                }
            }
        }
        store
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

    /// Takes what a folder read found (each tagged item's path and tags): the folder's other items are forgotten.
    /// True when the index changed.
    pub fn reconcile_folder(&mut self, folder: &Path, found: &[(String, Vec<String>)]) -> bool {
        let before = self.index.len();
        let mut changed = false;
        self.index.retain(|path, _| {
            let inside = Path::new(path).parent() == Some(folder);
            let keep = !inside || found.iter().any(|(p, _)| p == path);
            changed |= !keep;
            keep
        });
        for (path, tags) in found {
            changed |= self.set_item(path, tags.clone());
        }
        changed || self.index.len() != before
    }

    /// The indexed items with tag `tag` (`None`: every tagged item).
    pub fn items(&self, tag: Option<&str>) -> Vec<String> {
        self.index
            .iter()
            .filter(|(_, tags)| tag.is_none_or(|t| tags.iter().any(|x| x == t)))
            .map(|(p, _)| p.clone())
            .collect()
    }

    /// Renames tag `old` in the definitions and the index.
    pub fn rename(&mut self, old: &str, new: &str) {
        if let Some(tag) = self.tags.iter_mut().find(|t| t.name == old) {
            tag.name = new.to_owned();
        }
        for tags in self.index.values_mut() {
            for t in tags.iter_mut().filter(|t| *t == old) {
                *t = new.to_owned();
            }
        }
    }

    /// Removes tag `name` from the definitions and the index; returns it.
    pub fn delete(&mut self, name: &str) -> Option<Tag> {
        let at = self.tags.iter().position(|t| t.name == name)?;
        for tags in self.index.values_mut() {
            tags.retain(|t| t != name);
        }
        self.index.retain(|_, tags| !tags.is_empty());
        Some(self.tags.remove(at))
    }
}

/// Writes `path` through a temporary file, so a crash never leaves half a file.
fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_first_start_has_the_color_tags_and_they_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::load(dir.path(), |s| format!("[{s}]"));
        assert_eq!(store.tags[0].name, "[Red]");
        let work = store.add_tag("Work", 0x123456);
        store.set_item("/a/b.txt", tags(&["Work", "[Red]"]));
        store.save_tags().unwrap();
        store.save_index().unwrap();
        let again = Store::load(dir.path(), |s| s.to_owned());
        assert_eq!(again.tag("Work"), Some(&work));
        assert_eq!(again.items(Some("[Red]")), ["/a/b.txt"]);
        assert_eq!(again.next_id, work.id + 1);
    }

    #[test]
    fn a_folder_read_replaces_what_the_index_knew_of_that_folder() {
        let mut store = Store::default();
        store.set_item("/w/a", tags(&["Red"]));
        store.set_item("/w/b", tags(&["Red"]));
        store.set_item("/w/sub/c", tags(&["Red"]));
        assert!(store.reconcile_folder(Path::new("/w"), &[("/w/b".into(), tags(&["Blue"]))]));
        assert_eq!(store.items(None), ["/w/b", "/w/sub/c"]);
        assert!(!store.reconcile_folder(Path::new("/w"), &[("/w/b".into(), tags(&["Blue"]))]));
    }

    #[test]
    fn renaming_and_deleting_follow_the_index() {
        let mut store = Store::default();
        store.add_tag("Red", 1);
        store.set_item("/a", tags(&["Red", "Work"]));
        store.set_item("/b", tags(&["Red"]));
        store.rename("Red", "Urgent");
        assert_eq!(store.index["/a"], tags(&["Urgent", "Work"]));
        assert!(store.delete("Urgent").is_some());
        assert_eq!(store.items(None), ["/a"]);
    }

    #[test]
    fn names_with_commas_are_refused() {
        assert!(invalid_name("a,b").is_some() && invalid_name(" ").is_some() && invalid_name("Work").is_none());
    }
}
