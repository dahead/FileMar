//! FTP listing lines (`MLSD` / `MLST` facts, Unix `ls -l` and DOS `LIST` lines) to filemar's item data.

use filemar_fs::listing::{Attrs, ItemKind, ItemMeta, Owner, Right, UnixMode, Who};
use filemar_fs::server::RemoteMeta;
use filemar_fs::time::Timestamp;
use suppaftp::list::{File, ListParser, PosixPexQuery};

fn meta(file: &File) -> ItemMeta {
    let target = if file.is_directory() { ItemKind::Folder } else { ItemKind::File };
    let kind = if file.is_symlink() { ItemKind::link_to(target) } else { target };
    let attrs = Attrs::NONE.with_unix_name(file.name().as_bytes());
    let modified = Timestamp::from_system(file.modified());
    let size = if file.is_directory() { 0 } else { file.size() as u64 };
    ItemMeta { kind, attrs, size, modified, ..Default::default() }
}

fn mode(file: &File) -> UnixMode {
    UnixMode::from_rights(|who, right| {
        let query = match who {
            Who::Owner => PosixPexQuery::Owner,
            Who::Group => PosixPexQuery::Group,
            Who::Others => PosixPexQuery::Others,
        };
        match right {
            Right::Read => file.can_read(query),
            Right::Write => file.can_write(query),
            Right::Execute => file.can_execute(query),
        }
    })
}

/// The command a server lists folders with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ListCommand {
    /// `MLSD` (and `MLST` for one item): facts with exact sizes and times.
    Mlsd,
    /// `LIST`: Unix `ls -l` or DOS lines.
    List,
}

/// One item of a folder listing.
pub(crate) struct Listed {
    pub(crate) name: String,
    pub(crate) meta: ItemMeta,
}

impl ListCommand {
    /// One line of this command's answer as an item; `None` for `.`, `..`, the folder itself and lines that are no
    /// item.
    pub(crate) fn parse(self, line: &str) -> Option<Listed> {
        let file = match self {
            ListCommand::Mlsd => {
                // `type=cdir` / `type=pdir` are the folder and its parent.
                let facts = line.split_once(' ').map_or("", |(f, _)| f).to_ascii_lowercase();
                if facts.contains("type=cdir") || facts.contains("type=pdir") {
                    return None;
                }
                ListParser::parse_mlsd(line).ok()?
            }
            ListCommand::List => ListParser::parse_posix(line).or_else(|_| ListParser::parse_dos(line)).ok()?,
        };
        let name = file.name();
        if name.is_empty() || name == "." || name == ".." {
            return None;
        }
        Some(Listed { name: name.to_owned(), meta: meta(&file) })
    }
}

/// The answer of `MLST` for one item.
pub(crate) fn parse_mlst(line: &str) -> Option<RemoteMeta> {
    let file = ListParser::parse_mlst(line).ok()?;
    Some(RemoteMeta {
        meta: meta(&file),
        mode: Some(mode(&file)),
        owner: file.uid().map(Owner::Id),
        group: file.gid().map(Owner::Id),
    })
}

/// The server's root, which servers do not describe.
pub(crate) fn root() -> RemoteMeta {
    RemoteMeta { meta: ItemMeta { kind: ItemKind::Folder, ..Default::default() }, ..Default::default() }
}
