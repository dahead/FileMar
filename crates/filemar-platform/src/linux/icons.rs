//! Icons from the freedesktop icon theme (PNG or SVG), looked up by MIME type.

use super::desktop_entry::DesktopEntry;
use super::mime::{DIRECTORY, MimeDb};
use crate::Image;
use crate::image_util::decode;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn theme() -> &'static str {
    static THEME: OnceLock<String> = OnceLock::new();
    THEME.get_or_init(|| freedesktop_icons::default_theme_gtk().unwrap_or_else(|| "Adwaita".into()))
}

/// Finds an icon file by name in the user's theme, then in the hicolor fallback theme.
pub fn find_icon(name: &str, size: u32) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|p| p.is_file());
    }
    let size = size.min(u16::MAX as u32) as u16;
    freedesktop_icons::lookup(name).with_size(size).with_theme(theme()).with_cache().find()
}

/// Loads a PNG/SVG/XPM-free icon file at about `size` px.
pub fn load_icon(path: &Path, size: u32) -> Option<Image> {
    let data = std::fs::read(path).ok()?;
    let is_svg = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg") || e.eq_ignore_ascii_case("svgz"));
    if is_svg { render_svg(&data, size) } else { decode(&data, size) }
}

fn render_svg(data: &[u8], size: u32) -> Option<Image> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(data, &usvg::Options::default()).ok()?;
    let tree_size = tree.size();
    let scale = size as f32 / tree_size.width().max(tree_size.height());
    let (w, h) = ((tree_size.width() * scale).ceil() as u32, (tree_size.height() * scale).ceil() as u32);
    let mut pixmap = tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Some(Image { width: pixmap.width(), height: pixmap.height(), rgba })
}

fn first_icon<'a>(names: impl IntoIterator<Item = &'a str>, size: u32) -> Option<Image> {
    names.into_iter().find_map(|name| find_icon(name, size)).and_then(|path| load_icon(&path, size))
}

pub fn type_icon(ext: &str, is_dir: bool, size: u32) -> Option<Image> {
    let db = MimeDb::get();
    let mime = if is_dir { DIRECTORY } else { db.type_for_ext(ext) };
    let names = db.icon_names(mime);
    first_icon(names.iter().map(String::as_str), size)
}

/// Desktop entries show the icon of the application they start.
pub fn needs_item_icon(ext: &str) -> bool {
    ext == "desktop"
}

pub fn item_icon(path: &Path, size: u32) -> Option<Image> {
    let entry = DesktopEntry::load(path)?;
    first_icon([entry.icon.as_deref()?, "application-x-executable"], size)
}

pub fn type_name(ext: &str, is_dir: bool) -> Option<String> {
    let db = MimeDb::get();
    db.comment(if is_dir { DIRECTORY } else { db.type_for_ext(ext) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_rendering() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#ff0000"/></svg>"##;
        let img = render_svg(svg, 32).unwrap();
        assert_eq!((img.width, img.height), (32, 32));
        assert_eq!(&img.rgba[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn folder_icon_from_theme() {
        // Needs an installed icon theme (any desktop system has one); skipped on bare build machines.
        match type_icon("", true, 32) {
            Some(icon) => assert!(icon.is_visible()),
            None => eprintln!("no icon theme installed"),
        }
    }
}
