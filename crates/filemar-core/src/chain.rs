//! Locations in a plugin's virtual file system (API 0.9): a chain of segments – each any string, also empty, `.`,
//! `..` or one holding `/` – kept reversibly in filemar's path string, so history, tabs and sessions store it like
//! any other path: `::Vfs:<plugin>/<folder>` and per segment `/` and the escaped segment.
//!
//! Escaped are `%` (`%25`), `/` (`%2F`) and `\` (`%5C`); a segment that is empty, `.` or `..` is written as `%`,
//! `%2E` and `%2E%2E`, so no segment is ever empty or a dot name that path handling would fold away. The plugin
//! never sees this form: it gets the segments and builds paths through filemar.

use std::borrow::Cow;

use crate::virtual_folder::VFS_PREFIX;

/// The path of the level `segments` of `plugin`'s virtual folder `folder`.
pub fn path<S: AsRef<str>>(plugin: &str, folder: &str, segments: &[S]) -> String {
    let len = VFS_PREFIX.len() + plugin.len() + folder.len() + 1;
    let mut out = String::with_capacity(len + segments.iter().map(|s| s.as_ref().len() + 1).sum::<usize>());
    out.push_str(VFS_PREFIX);
    out.push_str(plugin);
    out.push('/');
    out.push_str(folder);
    for s in segments {
        push(&mut out, s.as_ref());
    }
    out
}

/// Appends `/` and the escaped `segment` to a level's path: the path of the entry `segment` in it.
pub fn push(path: &mut String, segment: &str) {
    path.push('/');
    match segment {
        "" => path.push('%'),
        "." => path.push_str("%2E"),
        ".." => path.push_str("%2E%2E"),
        _ => {
            for c in segment.chars() {
                match c {
                    '%' => path.push_str("%25"),
                    '/' => path.push_str("%2F"),
                    '\\' => path.push_str("%5C"),
                    c => path.push(c),
                }
            }
        }
    }
}

/// Whether `segment` is written into a path as it is.
pub fn is_plain(segment: &str) -> bool {
    !matches!(segment, "" | "." | "..") && !segment.contains(['%', '/', '\\'])
}

/// What follows the level `level` in the path `address` of an entry in or below it: the entry's escaped segments
/// joined by `/`. `None` when `address` is no entry of the level.
pub fn rest<'a>(level: &str, address: &'a str) -> Option<&'a str> {
    address.strip_prefix(level)?.strip_prefix('/').filter(|rest| !rest.is_empty())
}

/// The path of the entry `segment` in the level `path`.
pub fn child(path: &str, segment: &str) -> String {
    let mut out = String::with_capacity(path.len() + segment.len() + 1);
    out.push_str(path);
    push(&mut out, segment);
    out
}

/// The segments of a level, from the argument of its path ([`crate::virtual_folder::PluginFolder::argument`]).
pub fn segments(argument: &str) -> impl Iterator<Item = Cow<'_, str>> {
    let parts = if argument.is_empty() { None } else { Some(argument.split(['/', '\\'])) };
    parts.into_iter().flatten().map(decode)
}

/// The segments as owned strings.
pub fn segment_list(argument: &str) -> Vec<String> {
    segments(argument).map(Cow::into_owned).collect()
}

/// The last segment of a level; `None` at the folder's top.
pub fn last(argument: &str) -> Option<Cow<'_, str>> {
    (!argument.is_empty()).then(|| decode(argument.rsplit(['/', '\\']).next().unwrap_or(argument)))
}

/// The path of the level above `path` (its last segment dropped); `None` when `path` has no segments (`argument`
/// is the argument of `path`).
pub fn parent<'p>(path: &'p str, argument: &str) -> Option<&'p str> {
    if argument.is_empty() {
        return None;
    }
    path.rfind(['/', '\\']).map(|i| &path[..i])
}

fn decode(part: &str) -> Cow<'_, str> {
    if part == "%" {
        return Cow::Borrowed("");
    }
    if !part.contains('%') {
        return Cow::Borrowed(part);
    }
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| char::from(b).to_digit(16);
        match (bytes[i], bytes.get(i + 1).and_then(|&b| hex(b)), bytes.get(i + 2).and_then(|&b| hex(b))) {
            (b'%', Some(hi), Some(lo)) => {
                out.push((hi * 16 + lo) as u8);
                i += 3;
            }
            (b, _, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    Cow::Owned(String::from_utf8_lossy(&out).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::virtual_folder::plugin_folder;
    use std::path::Path;

    #[test]
    fn every_segment_comes_back_unchanged() {
        let chain = ["", ".", "..", "a/b", r"c\d", "100%", "%2F", "ü ö", "%", " "];
        let p = path("sftp", "remote", &chain);
        let parts = plugin_folder(Path::new(&p)).unwrap();
        assert_eq!((parts.plugin, parts.folder), ("sftp", "remote"));
        assert_eq!(segment_list(parts.argument), chain);
        assert_eq!(last(parts.argument).as_deref(), Some(" "));
    }

    #[test]
    fn an_entry_is_named_by_what_follows_its_level() {
        let level = path("sftp", "remote", &["a"]);
        let entry = path("sftp", "remote", &["a", "deep", "x.txt"]);
        assert_eq!(rest(&level, &entry), Some("deep/x.txt"));
        assert_eq!(rest(&level, &child(&level, "")), Some("%"));
        assert_eq!((rest(&level, &level), rest(&level, "/real/file")), (None, None));
        assert!(is_plain("x.txt") && !is_plain("") && !is_plain("..") && !is_plain("a/b") && !is_plain("100%"));
    }

    #[test]
    fn the_top_of_a_folder_has_no_segments_and_no_parent() {
        let p = path::<&str>("sftp", "remote", &[]);
        assert_eq!(p, "::Vfs:sftp/remote");
        let argument = plugin_folder(Path::new(&p)).unwrap().argument;
        assert_eq!((segment_list(argument).len(), last(argument)), (0, None));
        assert_eq!(parent(&p, argument), None);
    }

    #[test]
    fn the_parent_drops_the_last_segment_and_a_child_adds_one() {
        let p = path("sftp", "remote", &["home", "a/b"]);
        let argument = plugin_folder(Path::new(&p)).unwrap().argument;
        let up = parent(&p, argument).unwrap();
        assert_eq!(up, path("sftp", "remote", &["home"]));
        let top = path::<&str>("sftp", "remote", &[]);
        assert_eq!(crate::virtual_folder::parent(Path::new(up), true).as_deref(), Some(Path::new(&top)));
        assert_eq!(crate::virtual_folder::parent(Path::new(&top), true), None);
        assert_eq!(child(up, "a/b"), p);
    }

    #[test]
    fn no_segment_is_folded_by_path_handling() {
        let p = path("sftp", "remote", &["", ".", ".."]);
        assert_eq!(Path::new(&p).components().count(), 5);
    }
}
