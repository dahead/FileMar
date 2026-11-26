//! Where a typed or pasted address leads, found out on a worker before the tab goes anywhere: a folder, a file
//! (its folder is shown with it selected) or nothing, in which case the address bar stays open and says why, so a
//! mistyped or mangled path never changes the tab.

use filemar_core::tf;
use std::io::ErrorKind;
use std::path::PathBuf;

/// What an address leads to.
#[derive(Clone, Debug)]
pub enum Target {
    Folder(PathBuf),
    File {
        folder: PathBuf,
        name: String,
        path: PathBuf,
    },
    /// Nothing there: the message for the address bar.
    Missing(String),
}

/// Where `path` leads. Blocking (the path may be on a slow drive or a server): call it from a worker.
pub fn probe(path: PathBuf) -> Target {
    use filemar_core::virtual_folder::is_virtual;
    if is_virtual(&path) {
        return Target::Folder(path);
    }
    if let Some(remote) = filemar_core::remote::RemotePath::parse(&path) {
        return probe_remote(&remote, path);
    }
    match std::fs::metadata(&path) {
        Ok(meta) => local(path, meta.is_dir()),
        // The folder itself says what is wrong when the list reads it.
        Err(e) if e.kind() == ErrorKind::PermissionDenied => Target::Folder(path),
        // A folder inside an archive (`backup.zip/docs`) is not on the disk; the list reads it from the archive.
        Err(_) if crate::archive::looks_archived(&path) => Target::Folder(path),
        Err(e) => {
            let text = path.to_string_lossy();
            // `src/main.rs:42:7` from a compiler or grep: the file without the position.
            let short = filemar_core::address::strip_position(&text).map(PathBuf::from);
            if let Some(short) = short
                && let Ok(meta) = std::fs::metadata(&short)
            {
                return local(short, meta.is_dir());
            }
            Target::Missing(describe(&text, &e))
        }
    }
}

fn local(path: PathBuf, is_dir: bool) -> Target {
    let parts =
        (!is_dir).then(|| Some((path.parent()?.to_path_buf(), path.file_name()?.to_string_lossy().into_owned())));
    match parts.flatten() {
        Some((folder, name)) => Target::File { folder, name, path },
        None => Target::Folder(path),
    }
}

fn probe_remote(remote: &filemar_core::remote::RemotePath, path: PathBuf) -> Target {
    use filemar_core::remote::RemoteHub as _;
    // Not connected (a password is missing): the list asks for the login when it reads the folder.
    let Ok(fs) = filemar_remote::hub().connect(&remote.server) else { return Target::Folder(path) };
    match fs.stat(&remote.path) {
        Ok(meta) if !meta.is_dir() => match remote.parent() {
            Some(parent) => Target::File { folder: parent.to_path(), name: remote.name().to_owned(), path },
            None => Target::Folder(path),
        },
        Err(e) if e.kind() == ErrorKind::NotFound => Target::Missing(describe(&path.to_string_lossy(), &e)),
        _ => Target::Folder(path),
    }
}

fn describe(path: &str, e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => tf!("nav.path_not_found", path),
        ErrorKind::InvalidFilename | ErrorKind::InvalidInput => tf!("nav.path_invalid", path),
        _ => tf!("nav.path_unusable", path, e),
    }
}

/// The lines under the address bar for addresses that lead nowhere: up to three messages, then how many more.
pub fn missing_note(messages: &[String]) -> Vec<String> {
    let mut lines: Vec<String> = messages.iter().take(3).cloned().collect();
    if messages.len() > 3 {
        lines.push(filemar_core::tn!("nav.more_paths_not_found", messages.len() - 3));
    }
    lines
}
