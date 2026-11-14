//! Entries of virtual file systems (API 0.9) in a compact form: every text of a list in one string, the entries as
//! fixed-size records pointing into it. The same form travels over the socket (no per-entry allocation on either
//! side) and is what filemar keeps for a shown level.

use serde::{Deserialize, Serialize};

/// A text in [`EntryList::text`]: byte offset and length.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Span {
    pub start: u32,
    pub len: u32,
}

/// One entry; see `filemar_plugin_api::abi::FmEntry`. Its texts are [`Span`]s of its list; what most entries of a
/// path list lack (a real path other than the id, icon, chain, size and times) is in
/// [`EntryList::extras`], so an entry without it takes 28 bytes.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EntryRec {
    pub id: Span,
    /// Empty: the id.
    pub label: Span,
    /// Index into [`EntryList::extras`]; [`NO_EXTRA`]: none.
    pub extra: u32,
    /// The entry's cells: `cell_count` spans from `first_cell` in [`EntryList::cells`].
    pub first_cell: u32,
    pub cell_count: u16,
    /// `ENTRY_FILE` … `ENTRY_OTHER`.
    pub kind: u8,
    /// `ENTRY_*` flags and [`REAL_IS_ID`].
    pub flags: u8,
}

/// [`EntryRec::extra`] of an entry without extras.
pub const NO_EXTRA: u32 = u32::MAX;
/// [`EntryRec::flags`]: the entry's real path is its id (an entry of a path list).
pub const REAL_IS_ID: u8 = 0x80;

/// What an entry has besides its id, label and cells.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EntryExtra {
    pub real_path: Span,
    pub icon: Span,
    /// The entry's chain: its index in [`EntryList::chains`] plus one; 0: it lies in the level.
    pub chain: u32,
    pub bytes: u64,
    pub modified: i64,
    pub created: i64,
}

/// A chain of segments between a level and entries that lie deeper: `count` spans from `first` in
/// [`EntryList::segments`]. Entries that follow each other with the same chain share one.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChainRec {
    pub first: u32,
    pub count: u32,
}

/// Entries with their texts in one string.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EntryList {
    pub text: String,
    pub entries: Vec<EntryRec>,
    pub extras: Vec<EntryExtra>,
    pub cells: Vec<Span>,
    pub chains: Vec<ChainRec>,
    pub segments: Vec<Span>,
}

/// What one entry is made of, borrowed (building an [`EntryList`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntryParts<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub real_path: &'a str,
    pub icon: &'a str,
    pub kind: u8,
    pub flags: u8,
    pub bytes: u64,
    pub modified: i64,
    pub created: i64,
}

impl EntryList {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The text of `span`.
    pub fn str(&self, span: Span) -> &str {
        let start = span.start as usize;
        self.text.get(start..start + span.len as usize).unwrap_or_default()
    }

    pub fn id(&self, i: usize) -> &str {
        self.str(self.entries[i].id)
    }

    /// The shown name: the label, else the id.
    pub fn label(&self, i: usize) -> &str {
        let e = &self.entries[i];
        if e.label.len == 0 { self.str(e.id) } else { self.str(e.label) }
    }

    /// The `ENTRY_*` flags of entry `i` (without [`REAL_IS_ID`]).
    pub fn flags(&self, i: usize) -> u8 {
        self.entries[i].flags & !REAL_IS_ID
    }

    /// The extras of entry `i`, if it has any.
    pub fn extra(&self, i: usize) -> Option<&EntryExtra> {
        self.extras.get(self.entries[i].extra as usize)
    }

    /// The real path of entry `i`; empty: none.
    pub fn real_path(&self, i: usize) -> &str {
        if self.entries[i].flags & REAL_IS_ID != 0 {
            return self.id(i);
        }
        self.extra(i).map_or("", |x| self.str(x.real_path))
    }

    /// The id of the registered icon of entry `i`; empty: none.
    pub fn icon(&self, i: usize) -> &str {
        self.extra(i).map_or("", |x| self.str(x.icon))
    }

    /// The segments between the level and entry `i`; none for an entry that lies in the level.
    pub fn chain(&self, i: usize) -> impl ExactSizeIterator<Item = &str> + Clone {
        let rec = self.extra(i).and_then(|x| self.chains.get((x.chain as usize).wrapping_sub(1)));
        let (first, count) = rec.map_or((0, 0), |c| (c.first as usize, c.count as usize));
        self.segments.get(first..first + count).unwrap_or_default().iter().map(|&s| self.str(s))
    }

    /// Whether entry `i` lies deeper than the level.
    pub fn has_chain(&self, i: usize) -> bool {
        self.extra(i).is_some_and(|x| x.chain != 0)
    }

    /// The chain's number for `chain` (0: none), reusing the chain pushed last when it is the same.
    fn push_chain<'c>(&mut self, chain: impl ExactSizeIterator<Item = &'c str> + Clone) -> u32 {
        if chain.len() == 0 {
            return 0;
        }
        if let Some(last) = self.chains.last() {
            let spans = &self.segments[last.first as usize..][..last.count as usize];
            if spans.len() == chain.len() && spans.iter().zip(chain.clone()).all(|(&s, c)| self.str(s) == c) {
                return self.chains.len() as u32;
            }
        }
        let first = self.segments.len() as u32;
        for segment in chain {
            let span = self.push_str(segment);
            self.segments.push(span);
        }
        self.chains.push(ChainRec { first, count: self.segments.len() as u32 - first });
        self.chains.len() as u32
    }

    /// Size, modified and created time of entry `i` (zero without extras).
    pub fn meta(&self, i: usize) -> (u64, i64, i64) {
        self.extra(i).map_or((0, 0, 0), |x| (x.bytes, x.modified, x.created))
    }

    /// Cell `column` of entry `i` (the plugin's own columns of the answer, in order); empty when it has none.
    pub fn cell(&self, i: usize, column: usize) -> &str {
        let e = &self.entries[i];
        if column >= e.cell_count as usize {
            return "";
        }
        self.cells.get(e.first_cell as usize + column).map_or("", |&s| self.str(s))
    }

    fn push_str(&mut self, s: &str) -> Span {
        if s.is_empty() {
            return Span::default();
        }
        let start = self.text.len() as u32;
        self.text.push_str(s);
        Span { start, len: s.len() as u32 }
    }

    /// Appends an entry that lies in the level, and its cells.
    pub fn push<'c>(&mut self, parts: EntryParts<'_>, cells: impl IntoIterator<Item = &'c str>) {
        self.push_deep(parts, cells, [].into_iter());
    }

    /// Appends an entry, its cells (at most `u16::MAX`) and the chain between the level and it. The text grows
    /// beyond 4 GB only with absurd lists, which the limits on entries and frames rule out first.
    pub fn push_deep<'c>(
        &mut self,
        parts: EntryParts<'_>,
        cells: impl IntoIterator<Item = &'c str>,
        chain: impl ExactSizeIterator<Item = &'c str> + Clone,
    ) {
        let first_cell = self.cells.len() as u32;
        for cell in cells.into_iter().take(usize::from(u16::MAX)) {
            let span = self.push_str(cell);
            self.cells.push(span);
        }
        let id = self.push_str(parts.id);
        // The texts of an entry of a path list are its path, its file name and its path again: stored once.
        let label = match parts.id.strip_suffix(parts.label) {
            Some(head) if !parts.label.is_empty() => {
                Span { start: id.start + head.len() as u32, len: parts.label.len() as u32 }
            }
            _ => self.push_str(parts.label),
        };
        let real_is_id = !parts.real_path.is_empty() && parts.real_path == parts.id;
        let real_path = if real_is_id { "" } else { parts.real_path };
        use filemar_plugin_api::abi::{ENTRY_HAS_CREATED, ENTRY_HAS_MODIFIED, ENTRY_HAS_SIZE};
        let has = (ENTRY_HAS_SIZE | ENTRY_HAS_MODIFIED | ENTRY_HAS_CREATED) as u8;
        let has_meta = parts.flags & has != 0 || parts.bytes != 0 || parts.modified != 0 || parts.created != 0;
        let chain = self.push_chain(chain);
        let texts = [real_path, parts.icon];
        let extra = if has_meta || chain != 0 || texts.iter().any(|t| !t.is_empty()) {
            let [real_path, icon] = texts.map(|t| self.push_str(t));
            let (bytes, modified, created) = (parts.bytes, parts.modified, parts.created);
            self.extras.push(EntryExtra { real_path, icon, chain, bytes, modified, created });
            self.extras.len() as u32 - 1
        } else {
            NO_EXTRA
        };
        let flags = (parts.flags & !REAL_IS_ID) | if real_is_id { REAL_IS_ID } else { 0 };
        let cell_count = (self.cells.len() as u32 - first_cell) as u16;
        self.entries.push(EntryRec { id, label, extra, first_cell, cell_count, kind: parts.kind, flags });
    }

    /// The parts of entry `i` (borrowed from this list) and its cells.
    pub fn parts(&self, i: usize) -> (EntryParts<'_>, impl Iterator<Item = &str>) {
        let e = &self.entries[i];
        let x = self.extra(i).copied().unwrap_or_default();
        let parts = EntryParts {
            id: self.str(e.id),
            label: self.str(e.label),
            real_path: self.real_path(i),
            icon: self.str(x.icon),
            kind: e.kind,
            flags: e.flags & !REAL_IS_ID,
            bytes: x.bytes,
            modified: x.modified,
            created: x.created,
        };
        (parts, (0..e.cell_count as usize).map(move |c| self.cell(i, c)))
    }

    /// Appends a copy of entry `i` of `other`.
    pub fn push_from(&mut self, other: &EntryList, i: usize) {
        let (parts, cells) = other.parts(i);
        self.push_deep(parts, cells, other.chain(i));
    }

    /// Replaces entry `at` with a copy of entry `i` of `other` (its texts are appended; the old ones stay in the
    /// arena until the list is read again).
    pub fn replace_from(&mut self, at: usize, other: &EntryList, i: usize) {
        self.push_from(other, i);
        if let Some(rec) = self.entries.pop() {
            self.entries[at] = rec;
        }
    }

    /// Room for `entries` more entries with `text` bytes of texts, exactly (no slack for large lists).
    pub fn reserve_exact(&mut self, entries: usize, text: usize) {
        self.entries.reserve_exact(entries);
        self.text.reserve_exact(text);
    }

    /// Gives back what the list reserved beyond its contents.
    pub fn shrink_to_fit(&mut self) {
        self.text.shrink_to_fit();
        self.entries.shrink_to_fit();
        self.extras.shrink_to_fit();
        self.cells.shrink_to_fit();
        self.chains.shrink_to_fit();
        self.segments.shrink_to_fit();
    }

    /// Moves the entries of `other` to the end of this list.
    pub fn append(&mut self, other: EntryList) {
        if self.entries.is_empty() && self.text.is_empty() {
            *self = other;
            return;
        }
        let (text, cells, extras) = (self.text.len() as u32, self.cells.len() as u32, self.extras.len() as u32);
        let (chains, segments) = (self.chains.len() as u32, self.segments.len() as u32);
        let shift = |s: Span| if s.len == 0 { s } else { Span { start: s.start + text, len: s.len } };
        self.text.push_str(&other.text);
        self.cells.extend(other.cells.into_iter().map(shift));
        self.extras.extend(other.extras.into_iter().map(|x| EntryExtra {
            real_path: shift(x.real_path),
            icon: shift(x.icon),
            chain: if x.chain == 0 { 0 } else { x.chain + chains },
            ..x
        }));
        self.segments.extend(other.segments.into_iter().map(shift));
        self.chains.extend(other.chains.into_iter().map(|c| ChainRec { first: c.first + segments, ..c }));
        self.entries.extend(other.entries.into_iter().map(|e| EntryRec {
            id: shift(e.id),
            label: shift(e.label),
            extra: if e.extra == NO_EXTRA { NO_EXTRA } else { e.extra + extras },
            first_cell: e.first_cell + cells,
            ..e
        }));
    }

    /// Bytes a message takes for the list, a little more rather than less.
    pub fn wire_size(&self) -> usize {
        self.text.len()
            + 25
            + self.entries.len() * 40
            + self.extras.len() * 60
            + (self.cells.len() + self.segments.len() + self.chains.len()) * 10
    }

    /// Heap bytes the list keeps.
    pub fn heap_bytes(&self) -> usize {
        self.text.capacity()
            + self.entries.capacity() * size_of::<EntryRec>()
            + self.extras.capacity() * size_of::<EntryExtra>()
            + (self.cells.capacity() + self.segments.capacity()) * size_of::<Span>()
            + self.chains.capacity() * size_of::<ChainRec>()
    }
}

/// The description of a chain; see `filemar_plugin_api::abi::FmLevel`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Level {
    pub title: String,
    pub address: String,
    /// Status bar text.
    pub status: String,
    /// Id of a profile of the plugin; empty: the folder's.
    pub profile: String,
    /// Paths of entries to select; empty: the selection stays.
    pub selected: Vec<String>,
}

/// What a level offers; see `filemar_plugin_api::abi::FmProfile`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    /// Shown columns: built-in names and `plugin:<id>`.
    pub columns: Vec<String>,
    /// Sort column on the first show of a level; empty: unchanged.
    pub sort: String,
    /// `SORT_*`.
    pub sort_order: u32,
    /// Id of one of the plugin's columns to group by on that first show; empty: unchanged.
    pub group_by: String,
    /// `VIEW_*`; `VIEW_DEFAULT`: unchanged.
    pub view: u32,
    /// `CAN_*` flags: what filemar may ask of the level's entries.
    pub capabilities: u32,
}

/// How far a job is; see `filemar_plugin_api::abi::FmHostApi::job_progress`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct JobProgress {
    /// 0..=1; below 0: unknown.
    pub fraction: f64,
    pub done: u64,
    pub total: u64,
    /// What the job works on; may be empty.
    pub item: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(ids: &[&str]) -> EntryList {
        let mut l = EntryList::default();
        for id in ids {
            l.push(EntryParts { id, label: "", ..EntryParts::default() }, [*id, "c2"]);
        }
        l
    }

    #[test]
    fn a_path_named_entry_keeps_its_texts_once() {
        let mut l = EntryList::default();
        let path = "/data/report.pdf";
        l.push(EntryParts { id: path, label: "report.pdf", real_path: path, ..EntryParts::default() }, []);
        assert_eq!((l.id(0), l.label(0), l.real_path(0), l.text.len()), (path, "report.pdf", path, path.len()));
        assert_eq!((l.extras.len(), size_of::<EntryRec>()), (0, 28));
        let mut other = EntryList::default();
        other.push(EntryParts { id: "x", ..EntryParts::default() }, []);
        other.append(l);
        assert_eq!((other.label(1), other.real_path(1)), ("report.pdf", path));
    }

    #[test]
    fn texts_and_cells_come_back_after_appending() {
        let mut a = list(&["a", ""]);
        a.append(list(&["b/c"]));
        assert_eq!(
            (a.len(), a.id(1), a.label(2), a.cell(2, 0), a.cell(2, 1), a.cell(2, 2)),
            (3, "", "b/c", "b/c", "c2", "")
        );
        let encoded = postcard::to_allocvec(&a).unwrap();
        assert!(a.wire_size() >= encoded.len());
        assert_eq!(postcard::from_bytes::<EntryList>(&encoded).unwrap(), a);
    }

    #[test]
    fn entries_that_follow_each_other_share_their_chain() {
        let mut l = list(&["top"]);
        let part = |id| EntryParts { id, ..EntryParts::default() };
        for id in ["a", "b"] {
            l.push_deep(part(id), [], ["x", ""].into_iter());
        }
        l.push_deep(part("c"), [], ["y"].into_iter());
        assert_eq!((l.chains.len(), l.has_chain(0), l.has_chain(2)), (2, false, true));
        assert_eq!(l.chain(2).collect::<Vec<_>>(), ["x", ""]);
        let mut all = list(&["first"]);
        all.push_deep(part("z"), [], ["x", ""].into_iter());
        all.append(l);
        let chains: Vec<Vec<&str>> = (0..all.len()).map(|i| all.chain(i).collect()).collect();
        assert_eq!(chains, [vec![], vec!["x", ""], vec![], vec!["x", ""], vec!["x", ""], vec!["y"]]);
        all.push_from(&all.clone(), 5);
        assert_eq!((all.chain(6).collect::<Vec<_>>(), all.chains.len()), (vec!["y"], 3));
        let encoded = postcard::to_allocvec(&all).unwrap();
        assert!(all.wire_size() >= encoded.len());
    }
}
