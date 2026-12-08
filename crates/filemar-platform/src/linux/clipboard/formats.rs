//! The clipboard formats of a file list GNOME, KDE and other file managers use: `text/uri-list`,
//! `x-special/gnome-copied-files` (copy/cut), `application/x-kde-cutselection` and plain text.

use crate::linux::xdg::{file_uri, uri_to_path};
use crate::types::{ClipboardFiles, ClipboardIntent};
use std::path::PathBuf;

pub(crate) const URI_LIST: &str = "text/uri-list";

pub(crate) const GNOME_FILES: &str = "x-special/gnome-copied-files";

pub(crate) const KDE_CUT: &str = "application/x-kde-cutselection";

pub(crate) const TEXT: &str = "text/plain;charset=utf-8";

/// The clipboard contents for a file list: (MIME type, data).
pub(crate) fn encode(paths: &[PathBuf], intent: ClipboardIntent) -> Vec<(&'static str, Vec<u8>)> {
    let uris: Vec<String> = paths.iter().map(|p| file_uri(p)).collect();
    let word = match intent {
        ClipboardIntent::Copy => "copy",
        ClipboardIntent::Cut => "cut",
    };
    let mut formats = vec![
        (GNOME_FILES, format!("{word}\n{}", uris.join("\n")).into_bytes()),
        (URI_LIST, uris.iter().map(|u| format!("{u}\r\n")).collect::<String>().into_bytes()),
        (TEXT, paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n").into_bytes()),
    ];
    if intent == ClipboardIntent::Cut {
        formats.push((KDE_CUT, b"1".to_vec()));
    }
    formats
}

fn parse_uris<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<PathBuf> {
    lines.map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(uri_to_path).collect()
}

/// Reads the file list from the offered formats; `read` fetches the data of one MIME type.
pub(super) fn decode(offered: &[String], read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Option<ClipboardFiles> {
    let has = |m: &str| offered.iter().any(|o| o == m);
    if has(GNOME_FILES)
        && let Some(data) = read(GNOME_FILES)
    {
        let text = String::from_utf8_lossy(&data);
        let mut lines = text.lines();
        let intent = intent_if(lines.next().map(str::trim) == Some("cut"));
        let paths = parse_uris(lines);
        if !paths.is_empty() {
            return Some(ClipboardFiles { paths, intent });
        }
    }
    if !has(URI_LIST) {
        return None;
    }
    let data = read(URI_LIST)?;
    let paths = parse_uris(String::from_utf8_lossy(&data).lines());
    let intent = intent_if(has(KDE_CUT) && read(KDE_CUT).is_some_and(|d| d.first() == Some(&b'1')));
    (!paths.is_empty()).then_some(ClipboardFiles { paths, intent })
}

fn intent_if(cut: bool) -> ClipboardIntent {
    if cut { ClipboardIntent::Cut } else { ClipboardIntent::Copy }
}
