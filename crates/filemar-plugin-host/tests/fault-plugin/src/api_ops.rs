//! The self-test's file operations through the fault plugin (`api` call `op`):
//! `op <kind> <conflict ask|skip|replace|keep-both> <select 0|1> <args…>` with these kinds and arguments:
//! - `copy` / `move` / `link` / `symlink`: `<target folder> <source…>`;
//! - `copy-as` / `rename-many`: `<source> <target>` pairs; `rename`: `<source> <name>`;
//! - `trash` / `delete`: `<source…>`; `restore`: `<trash id…>`; `empty-trash`;
//! - `compress`: `<archive> <zip|tar|tar.gz|tar.xz|tar.zst> <level|-> <source…>`; `extract`: `<target> <archive…>`;
//! - `new-folder` / `new-file`: `<path>`;
//! - `attributes`: `<readonly 0|1|-> <modified seconds|-> <source…>`.

use crate::api::Answer;
use filemar_plugin_api::{ArchiveFormat, Attributes, Conflict, FileOperation, Host, OperationOptions, TrashId};

fn pairs<'a>(f: &[&'a str]) -> Vec<(&'a str, &'a str)> {
    f.as_chunks::<2>().0.iter().map(|[a, b]| (*a, *b)).collect()
}

fn format(text: &str) -> ArchiveFormat {
    match text {
        "tar" => ArchiveFormat::Tar,
        "tar.gz" => ArchiveFormat::TarGz,
        "tar.xz" => ArchiveFormat::TarXz,
        "tar.zst" => ArchiveFormat::TarZst,
        _ => ArchiveFormat::Zip,
    }
}

/// `f`: the fields after `op`.
pub fn operation(host: Host, f: &[&str]) -> Answer {
    if f.len() < 3 {
        return Err("op needs a kind, a conflict policy and the select flag".into());
    }
    let conflict = match f[1] {
        "skip" => Conflict::Skip,
        "replace" => Conflict::Replace,
        "keep-both" => Conflict::KeepBoth,
        _ => Conflict::Ask,
    };
    let options = OperationOptions { conflict, select: f[2] == "1", ..OperationOptions::default() };
    let a = &f[3..];
    let first = a.first().copied().unwrap_or("");
    let after = |n: usize| a.get(n..).unwrap_or(&[]);
    let pairs = pairs(a);
    let ids: Vec<TrashId> = a.iter().map(|i| TrashId((*i).to_owned())).collect();
    let level = a.get(2).and_then(|l| l.parse().ok());
    let flag = |t: &str| match t {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    };
    let attributes =
        Attributes { readonly: flag(first), modified: a.get(1).and_then(|m| m.parse().ok()), ..Attributes::default() };
    let op = match f[0] {
        "copy" => FileOperation::Copy { sources: after(1), target: first },
        "move" => FileOperation::Move { sources: after(1), target: first },
        "link" => FileOperation::Link { sources: after(1), target: first, names: &[] },
        "symlink" => FileOperation::Symlink { sources: after(1), target: first, names: &[] },
        "copy-as" => FileOperation::CopyAs { pairs: &pairs },
        "rename-many" => FileOperation::RenameMany { pairs: &pairs },
        "rename" => FileOperation::Rename { source: first, name: a.get(1).copied().unwrap_or("") },
        "trash" => FileOperation::Trash { sources: a },
        "delete" => FileOperation::Delete { sources: a },
        "restore" => FileOperation::Restore { items: &ids },
        "empty-trash" => FileOperation::EmptyTrash,
        "compress" => FileOperation::Compress {
            sources: after(3),
            archive: first,
            format: format(a.get(1).copied().unwrap_or("")),
            level,
        },
        "extract" => FileOperation::Extract { archives: after(1), target: first },
        "new-folder" => FileOperation::NewFolder { path: first },
        "new-file" => FileOperation::NewFile { path: first },
        "attributes" => FileOperation::SetAttributes { sources: after(2), attributes },
        other => return Err(format!("unknown operation {other}")),
    };
    let id = host.file_operation(&op, &options).map_err(|e| e.to_string())?;
    Ok((id.0.to_string(), Vec::new()))
}
