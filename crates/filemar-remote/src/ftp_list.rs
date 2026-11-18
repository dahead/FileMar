//! FTP listing lines (`MLSD` / `MLST` facts, Unix `ls -l` and DOS `LIST` lines) to filemar's item data.

use filemar_core::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_LINK, ItemMeta};
use filemar_core::remote::RemoteMeta;
use suppaftp::list::{File, ListParser, PosixPexQuery};

fn meta(file: &File) -> ItemMeta {
    let mut attrs = 0;
    if file.is_directory() {
        attrs |= ATTR_DIRECTORY;
    }
    if file.is_symlink() {
        attrs |= ATTR_LINK;
    }
    if file.name().starts_with('.') {
        attrs |= ATTR_HIDDEN;
    }
    let modified = file.modified().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    ItemMeta { attrs, size: if file.is_directory() { 0 } else { file.size() as u64 }, modified, ..Default::default() }
}

fn mode(file: &File) -> u32 {
    let mut mode = 0;
    for (shift, who) in [(6, PosixPexQuery::Owner), (3, PosixPexQuery::Group), (0, PosixPexQuery::Others)] {
        let bits =
            u32::from(file.can_read(who)) << 2 | u32::from(file.can_write(who)) << 1 | u32::from(file.can_execute(who));
        mode |= bits << shift;
    }
    mode
}

/// One item of a folder listing; `None` for `.`, `..`, the folder itself and lines that are no item.
pub fn parse(line: &str, mlsd: bool) -> Option<(String, ItemMeta)> {
    let file = if mlsd {
        // `type=cdir` / `type=pdir` are the folder and its parent.
        let facts = line.split_once(' ').map_or("", |(f, _)| f).to_ascii_lowercase();
        if facts.contains("type=cdir") || facts.contains("type=pdir") {
            return None;
        }
        ListParser::parse_mlsd(line).ok()?
    } else {
        ListParser::parse_posix(line).or_else(|_| ListParser::parse_dos(line)).ok()?
    };
    let name = file.name();
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    Some((name.to_owned(), meta(&file)))
}

/// The answer of `MLST` for one item.
pub fn parse_mlst(line: &str) -> Option<RemoteMeta> {
    let file = ListParser::parse_mlst(line).ok()?;
    Some(RemoteMeta {
        meta: meta(&file),
        mode: Some(mode(&file)),
        owner: file.uid().map(|u| u.to_string()),
        group: file.gid().map(|g| g.to_string()),
    })
}

/// The server's root, which servers do not describe.
pub fn root() -> RemoteMeta {
    RemoteMeta { meta: ItemMeta { attrs: ATTR_DIRECTORY, ..Default::default() }, ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unix_dos_and_mlsd_lines() {
        let (name, m) = parse("-rw-r--r-- 1 ftp ftp 1234 Jan 02 2024 notes.txt", false).unwrap();
        assert_eq!((name.as_str(), m.size, m.attrs), ("notes.txt", 1234, 0));
        let (name, m) = parse("drwxr-xr-x 2 ftp ftp 4096 Jan 02 2024 my dir", false).unwrap();
        assert_eq!((name.as_str(), m.attrs), ("my dir", ATTR_DIRECTORY));
        let (name, m) = parse("01-16-24  10:21AM       <DIR>          Docs", false).unwrap();
        assert_eq!((name.as_str(), m.attrs), ("Docs", ATTR_DIRECTORY));
        let (name, m) = parse("type=file;size=10;modify=20240102030405; .hidden", true).unwrap();
        assert_eq!((name.as_str(), m.size, m.attrs), (".hidden", 10, ATTR_HIDDEN));
        assert!(m.modified > 1_700_000_000);
        assert!(parse("type=cdir;modify=20240102030405; .", true).is_none());
        assert!(parse("total 12", false).is_none());
    }
}
