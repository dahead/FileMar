//! Icons from the freedesktop icon theme (PNG or SVG), looked up by MIME type.

use super::desktop_entry::DesktopEntry;
use super::mime::{DIRECTORY, MimeDb};
use crate::image_util::from_dynamic;
use crate::{CloudProvider, Image, PlaceIcon};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn theme() -> &'static str {
    static THEME: OnceLock<String> = OnceLock::new();
    THEME.get_or_init(|| {
        let configured = freedesktop_icons::default_theme_gtk();
        configured
            .as_deref()
            .and_then(theme_dir_name)
            .or_else(|| theme_dir_name("Adwaita"))
            .unwrap_or_else(|| "hicolor".into())
    })
}

/// Folders holding icon themes, most specific first.
fn icon_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::home_dir() {
        dirs.push(home.join(".local/share/icons"));
        dirs.push(home.join(".icons"));
    }
    let data = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    dirs.extend(data.split(':').filter(|d| !d.is_empty()).map(|d| Path::new(d).join("icons")));
    dirs
}

/// The folder name of an icon theme. GTK may report the display name ("Breeze Dark") instead of the folder
/// name ("breeze-dark") that the lookup needs; the display name is matched against `Name=` in `index.theme`.
fn theme_dir_name(name: &str) -> Option<String> {
    let dirs = icon_dirs();
    if dirs.iter().any(|d| d.join(name).join("index.theme").is_file()) {
        return Some(name.to_owned());
    }
    for dir in &dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let Ok(index) = std::fs::read_to_string(entry.path().join("index.theme")) else { continue };
            let display = index.lines().find_map(|l| l.strip_prefix("Name=")).map(str::trim);
            if display.is_some_and(|d| d.eq_ignore_ascii_case(name)) {
                return entry.file_name().into_string().ok();
            }
        }
    }
    None
}

/// Finds an icon file by name in the user's theme, then in the hicolor fallback theme.
pub fn find_icon(name: &str, size: u32) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|p| p.is_file());
    }
    let size = size.min(u16::MAX as u32) as u16;
    freedesktop_icons::lookup(name).with_size(size).with_theme(theme()).with_cache().find()
}

/// Largest icon file read (an SVG of a theme is far below it).
const ICON_FILE_LIMIT: u64 = 4 * 1024 * 1024;
/// Largest side of a raster icon decoded; an `Icon=` line may name any picture.
const ICON_SIDE_LIMIT: u32 = 2048;

/// At most `limit` bytes of the regular file `path`, opened without blocking: a named pipe or a device in an icon's
/// or a desktop entry's place (a link to `/dev/zero`) must neither stop the icon workers nor fill the memory.
pub(crate) fn read_regular(path: &Path, limit: u64) -> Option<Vec<u8>> {
    use std::io::Read as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
        .open(path)
        .ok()?;
    let len = file.metadata().ok().filter(std::fs::Metadata::is_file)?.len();
    if len > limit {
        return None;
    }
    let mut data = Vec::with_capacity(len as usize);
    file.take(limit).read_to_end(&mut data).ok()?;
    Some(data)
}

/// Loads a PNG/SVG/XPM-free icon file at about `size` px.
pub fn load_icon(path: &Path, size: u32) -> Option<Image> {
    let data = read_regular(path, ICON_FILE_LIMIT)?;
    let is_svg = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg") || e.eq_ignore_ascii_case("svgz"));
    if is_svg { render_svg(&data, size) } else { decode_icon(&data, size) }
}

/// Decodes a raster icon of at most [`ICON_SIDE_LIMIT`] px a side.
fn decode_icon(data: &[u8], size: u32) -> Option<Image> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(ICON_SIDE_LIMIT);
    limits.max_image_height = Some(ICON_SIDE_LIMIT);
    reader.limits(limits);
    reader.decode().ok().map(|img| from_dynamic(img, size))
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

/// Icon theme names of a place, the most specific first; the plain folder ends every chain of a folder-shaped place.
pub(super) fn place_icon_names(place: PlaceIcon) -> &'static [&'static str] {
    match place {
        PlaceIcon::ThisPc => &["computer", "user-desktop"],
        PlaceIcon::Trash => &["user-trash", "user-trash-full"],
        PlaceIcon::Home => &["user-home", "folder"],
        PlaceIcon::Desktop => &["user-desktop", "folder"],
        PlaceIcon::Documents => &["folder-documents", "folder"],
        PlaceIcon::Downloads => &["folder-download", "folder-downloads", "folder"],
        PlaceIcon::Pictures => &["folder-pictures", "folder-images", "folder"],
        PlaceIcon::Music => &["folder-music", "folder-sound", "folder"],
        PlaceIcon::Videos => &["folder-videos", "folder-video", "folder"],
        PlaceIcon::Cloud(provider) => cloud_icon_names(provider),
        PlaceIcon::FixedDrive => &["drive-harddisk", "drive-harddisk-system"],
        PlaceIcon::RemovableDrive => &["drive-removable-media-usb", "drive-removable-media", "drive-harddisk"],
        PlaceIcon::OpticalDrive => &["drive-optical", "media-optical", "drive-removable-media"],
        PlaceIcon::NetworkDrive | PlaceIcon::NetworkDriveOff => {
            &["folder-remote", "network-server", "network-workgroup"]
        }
    }
}

/// Icon theme names of a cloud folder: the provider's own folder (Papirus, Breeze and others ship them), then the
/// generic cloud folder. An rsync pair has none (filemar draws its own).
fn cloud_icon_names(provider: CloudProvider) -> &'static [&'static str] {
    match provider {
        CloudProvider::OneDrive => &["folder-onedrive", "folder-cloud", "folder-remote", "folder"],
        CloudProvider::GoogleDrive => &["folder-gdrive", "folder-google-drive", "folder-cloud", "folder"],
        CloudProvider::Nextcloud => &["folder-nextcloud", "folder-cloud", "folder-remote", "folder"],
        CloudProvider::OwnCloud => &["folder-owncloud", "folder-cloud", "folder-remote", "folder"],
        CloudProvider::Dropbox => &["folder-dropbox", "folder-cloud", "folder-remote", "folder"],
        CloudProvider::ICloud => &["folder-icloud", "folder-cloud", "folder-remote", "folder"],
        CloudProvider::Box => &["folder-box", "folder-cloud", "folder-remote", "folder"],
        CloudProvider::Rsync => &[],
        CloudProvider::Other => &["folder-cloud", "folder-remote", "folder"],
    }
}

/// The theme's icon of a place (the kind decides; Linux icons do not depend on the path).
pub fn place_icon(place: PlaceIcon, size: u32) -> Option<Image> {
    first_icon(place_icon_names(place).iter().copied(), size)
}

/// Desktop entries show the icon of the application they start.
pub fn needs_item_icon(ext: &str) -> bool {
    ext == "desktop"
}

pub fn item_icon(path: &Path, size: u32) -> Option<Image> {
    let entry = DesktopEntry::load(path)?;
    first_icon([entry.icon.as_deref()?, "application-x-executable"], size)
}

/// A custom command's program: a desktop entry shows its application's icon; an executable has none of its own,
/// so the icon theme's icon of its name (`gimp`, `code`, …) stands in, else the generic executable icon.
pub fn program_icon(program: &str, size: u32) -> Option<Image> {
    let path = Path::new(program);
    if path.extension().is_some_and(|e| e == "desktop") {
        return item_icon(path, size);
    }
    let name = path.file_stem()?.to_str()?;
    first_icon([name, &name.to_lowercase(), "application-x-executable"], size)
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
    fn every_place_has_names_and_folders_end_in_the_folder() {
        use PlaceIcon::*;
        let all = [
            ThisPc,
            Trash,
            Home,
            Desktop,
            Documents,
            Downloads,
            Pictures,
            Music,
            Videos,
            FixedDrive,
            RemovableDrive,
            OpticalDrive,
            NetworkDrive,
            NetworkDriveOff,
        ];
        let clouds = CloudProvider::ALL.into_iter().filter(|p| *p != CloudProvider::Rsync).map(Cloud);
        for place in all.into_iter().chain(clouds) {
            let names = place_icon_names(place);
            assert!(!names.is_empty(), "{place:?}");
            assert_eq!(place.is_folder(), names.last() == Some(&"folder"), "{place:?}");
        }
        assert!(place_icon_names(Cloud(CloudProvider::Rsync)).is_empty(), "filemar draws the rsync folder");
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
