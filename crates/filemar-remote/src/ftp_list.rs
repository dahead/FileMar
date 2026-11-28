//! FTP listing lines (`MLSD` / `MLST` facts, Unix `ls -l` and DOS `LIST` lines) to filemar's item data.

use filemar_fs::listing::{ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_LINK, ItemMeta};
use filemar_fs::server::RemoteMeta;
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
pub(crate) fn parse(line: &str, mlsd: bool) -> Option<(String, ItemMeta)> {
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
pub(crate) fn parse_mlst(line: &str) -> Option<RemoteMeta> {
    let file = ListParser::parse_mlst(line).ok()?;
    Some(RemoteMeta {
        meta: meta(&file),
        mode: Some(mode(&file)),
        owner: file.uid().map(|u| u.to_string()),
        group: file.gid().map(|g| g.to_string()),
    })
}

/// The server's root, which servers do not describe.
pub(crate) fn root() -> RemoteMeta {
    RemoteMeta { meta: ItemMeta { attrs: ATTR_DIRECTORY, ..Default::default() }, ..Default::default() }
}
