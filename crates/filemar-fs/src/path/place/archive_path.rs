//! A path inside an archive: `/`-separated parts from the archive's root, as the archive spells them. The root is
//! a value of its own ([`ArchivePath::root`]), not an empty text callers test for.

use std::fmt;

/// Kept as its text without a leading or trailing `/` (`docs/a.txt`; the root's text is empty).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ArchivePath(String);

impl ArchivePath {
    pub fn root() -> ArchivePath {
        ArchivePath(String::new())
    }

    /// A name as an archive or a typed address writes it: `\` read as `/`, no leading `./` or `/`, no trailing `/`.
    pub fn normalized(text: &str) -> ArchivePath {
        let text = text.replace('\\', "/");
        ArchivePath(text.trim_start_matches("./").trim_matches('/').to_owned())
    }

    /// The single part `name` below the root, as it is (a name on disk becoming an entry of a new archive).
    pub fn of_name(name: &str) -> ArchivePath {
        ArchivePath(name.trim_matches('/').to_owned())
    }

    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    /// The item `name` in this folder, the name as it is.
    pub fn join(&self, name: &str) -> ArchivePath {
        let name = name.trim_matches('/');
        match self.is_root() {
            true => ArchivePath(name.to_owned()),
            false => ArchivePath(format!("{}/{name}", self.0)),
        }
    }

    /// The folder this item is in; `None` for the root.
    pub fn parent(&self) -> Option<ArchivePath> {
        if self.is_root() {
            return None;
        }
        Some(ArchivePath(self.0.rfind('/').map_or_else(String::new, |cut| self.0[..cut].to_owned())))
    }

    /// The last part; `None` for the root.
    pub fn name(&self) -> Option<&str> {
        self.parts().next_back()
    }

    /// The first part (the item at the archive's root this one is in or is); `None` for the root.
    pub fn top(&self) -> Option<&str> {
        self.parts().next()
    }

    /// The parts from the root down (none for the root).
    pub fn parts(&self) -> impl DoubleEndedIterator<Item = &str> {
        self.0.split('/').filter(|p| !p.is_empty())
    }

    /// This path relative to `folder` (`a/b/c` relative to `a` is `b/c`; relative to the root it is all of it);
    /// `None` when it is not below `folder`, or is `folder` itself.
    pub fn below(&self, folder: &ArchivePath) -> Option<&str> {
        let rest = match folder.is_root() {
            true => self.0.as_str(),
            false => self.0.strip_prefix(folder.0.as_str())?.strip_prefix('/')?,
        };
        (!rest.is_empty()).then_some(rest)
    }

    /// Splits this path after its first part that `find` recognizes (an archive inside the archive): `find` gets
    /// the path to each part from the root down, and the split gives that path, what `find` made of it, and the
    /// rest of the path below it.
    pub fn split_at<T>(
        &self,
        mut find: impl FnMut(&ArchivePath) -> Option<T>,
    ) -> Option<(ArchivePath, T, ArchivePath)> {
        let mut start = 0;
        for part in self.0.split('/') {
            let end = start + part.len();
            let item = ArchivePath(self.0[..end].to_owned());
            if let Some(found) = (!part.is_empty()).then(|| find(&item)).flatten() {
                let rest = self.0[end..].trim_matches('/').to_owned();
                return Some((item, found, ArchivePath(rest)));
            }
            start = end + 1;
        }
        None
    }

    /// The text the archive stores (empty for the root).
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ArchivePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
