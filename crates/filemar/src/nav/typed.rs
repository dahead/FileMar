//! Where a typed or pasted address leads, found out on a worker before the tab goes anywhere: a folder, a file
//! (its folder is shown with it selected) or nothing, in which case the address bar stays open and says why, so a
//! mistyped or mangled path never changes the tab.

use filemar_fs::path::Place;
use filemar_i18n::tf;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// What an address leads to.
#[derive(Clone, Debug)]
pub(crate) enum Target {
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
pub(crate) fn probe(path: PathBuf) -> Target {
    let kind = crate::archive::kind_of(&path);
    if kind.is_virtual() {
        return Target::Folder(path);
    }
    if let Some(remote) = kind.remote_path() {
        return probe_remote(remote, path);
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

fn probe_remote(remote: &filemar_fs::server::RemotePath, path: PathBuf) -> Target {
    use filemar_fs::server::RemoteHub as _;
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
pub(crate) fn missing_note(messages: &[String]) -> Vec<String> {
    let mut lines: Vec<String> = messages.iter().take(3).cloned().collect();
    if messages.len() > 3 {
        lines.push(filemar_i18n::tn!("nav.more_paths_not_found", messages.len() - 3));
    }
    lines
}

/// A typed path: `~` is the home folder, a relative path is relative to the shown folder, quotes are dropped.
/// "This PC" (also translated) is the virtual folder of the drives; virtual folder paths (`::Trash`) stay as typed.
pub(crate) fn expand(text: &str, folder: &Path) -> PathBuf {
    let text = text.trim().trim_matches('"');
    let this_pc = filemar_i18n::t("common.this_pc");
    if text.eq_ignore_ascii_case("This PC") || text.to_lowercase() == this_pc.to_lowercase() {
        return Place::this_pc().into_path();
    }
    if crate::archive::kind_of(Path::new(text)).is_virtual() {
        return PathBuf::from(text);
    }
    if let Some(remote) = filemar_fs::server::RemotePath::parse_str(text) {
        return remote.to_path();
    }
    let path = match text.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            let home = std::env::home_dir().unwrap_or_default();
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(text),
    };
    if path.is_absolute() { path } else { folder.join(path) }
}
