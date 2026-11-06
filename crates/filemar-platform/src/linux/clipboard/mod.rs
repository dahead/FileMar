//! File lists on the clipboard in the formats GNOME, KDE and other file managers use: `text/uri-list`,
//! `x-special/gnome-copied-files` (copy/cut), `application/x-kde-cutselection` and plain text.
//! Wayland via the data-control protocol when the compositor offers it, otherwise X11 (also through XWayland).

mod wayland;
mod x11;

use super::xdg::{file_uri, uri_to_path};
use crate::ClipboardFiles;
use std::io;
use std::path::PathBuf;

pub const URI_LIST: &str = "text/uri-list";
pub const GNOME_FILES: &str = "x-special/gnome-copied-files";
pub const KDE_CUT: &str = "application/x-kde-cutselection";
pub const TEXT: &str = "text/plain;charset=utf-8";

/// The clipboard contents for a file list: (MIME type, data).
pub fn encode(paths: &[PathBuf], cut: bool) -> Vec<(&'static str, Vec<u8>)> {
    let uris: Vec<String> = paths.iter().map(|p| file_uri(p)).collect();
    let mut formats = vec![
        (GNOME_FILES, format!("{}\n{}", if cut { "cut" } else { "copy" }, uris.join("\n")).into_bytes()),
        (URI_LIST, uris.iter().map(|u| format!("{u}\r\n")).collect::<String>().into_bytes()),
        (TEXT, paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n").into_bytes()),
    ];
    if cut {
        formats.push((KDE_CUT, b"1".to_vec()));
    }
    formats
}

fn parse_uris<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<PathBuf> {
    lines.map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(uri_to_path).collect()
}

/// Reads the file list from the offered formats; `read` fetches the data of one MIME type.
pub fn decode(offered: &[String], read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Option<ClipboardFiles> {
    let has = |m: &str| offered.iter().any(|o| o == m);
    if has(GNOME_FILES)
        && let Some(data) = read(GNOME_FILES)
    {
        let text = String::from_utf8_lossy(&data);
        let mut lines = text.lines();
        let cut = lines.next().map(str::trim) == Some("cut");
        let paths = parse_uris(lines);
        if !paths.is_empty() {
            return Some(ClipboardFiles { paths, cut });
        }
    }
    if !has(URI_LIST) {
        return None;
    }
    let data = read(URI_LIST)?;
    let paths = parse_uris(String::from_utf8_lossy(&data).lines());
    let cut = has(KDE_CUT) && read(KDE_CUT).is_some_and(|d| d.first() == Some(&b'1'));
    (!paths.is_empty()).then_some(ClipboardFiles { paths, cut })
}

fn on_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

pub fn set_files(paths: &[PathBuf], cut: bool) -> io::Result<()> {
    let formats = encode(paths, cut);
    if on_wayland() && wayland::set(&formats).is_ok() {
        return Ok(());
    }
    x11::set(formats)
}

pub fn files() -> io::Result<Option<ClipboardFiles>> {
    if on_wayland()
        && let Ok(result) = wayland::get()
    {
        return Ok(result);
    }
    x11::get()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn encode_decode_round_trip() {
        let paths = vec![PathBuf::from("/home/u/a b.txt"), PathBuf::from("/tmp/Ärger")];
        for cut in [false, true] {
            let formats: HashMap<&str, Vec<u8>> = encode(&paths, cut).into_iter().collect();
            let offered: Vec<String> = formats.keys().map(|k| k.to_string()).collect();
            let got = decode(&offered, &mut |m| formats.get(m).cloned()).unwrap();
            assert_eq!(got, ClipboardFiles { paths: paths.clone(), cut });
        }
    }

    #[test]
    fn uri_list_only_with_kde_cut() {
        let offered = vec![URI_LIST.to_owned(), KDE_CUT.to_owned()];
        let got = decode(&offered, &mut |m| match m {
            URI_LIST => Some(b"# comment\r\nfile:///x/y\r\nhttp://example.org/\r\n".to_vec()),
            KDE_CUT => Some(b"1".to_vec()),
            _ => None,
        })
        .unwrap();
        assert_eq!(got, ClipboardFiles { paths: vec![PathBuf::from("/x/y")], cut: true });
        assert_eq!(decode(&[TEXT.to_owned()], &mut |_| None), None);
    }
}
