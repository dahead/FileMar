use super::extract::safe_join;
use super::*;
use crate::control::Control;
use crate::file_ops::PortableFiles;
use std::fs;
use std::io::Write;

/// A ZIP of stored (uncompressed) files, so a test can find and change their bytes.
fn make_stored_zip(path: &Path, entries: &[(&str, &str)]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, content) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

/// Windows drops a trailing dot or space of a name: `d./x` would be written into the folder `d`.
#[test]
fn a_trailing_dot_or_space_is_refused_on_windows() {
    let root = Path::new("root");
    let windows = std::path::MAIN_SEPARATOR == '\\';
    for name in ["d./x", "d /x", "x.", "..."] {
        assert_eq!(safe_join(root, name).is_none(), windows, "{name}");
    }
    assert!(safe_join(root, "d.x/y").is_some());
}

/// With overwrite, the old file was truncated in place and deleted when the new data could not be read.
#[test]
fn a_failed_overwrite_keeps_the_old_file() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.zip");
    make_stored_zip(&a, &[("data.txt", "new content"), ("other.txt", "fine")]);
    // A changed byte fails the CRC check at the end of the entry.
    let mut bytes = fs::read(&a).unwrap();
    let at = bytes.windows(11).position(|w| w == b"new content").unwrap();
    bytes[at] = b'N';
    fs::write(&a, bytes).unwrap();
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    fs::write(out.join("data.txt"), "old").unwrap();
    let r = extract(&a, &[], &out, true, &Control::new(), &PortableFiles).unwrap();
    assert_eq!(fs::read_to_string(out.join("data.txt")).unwrap(), "old", "{r:?}");
    assert_eq!(r.errors.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(), ["data.txt"]);
    assert_eq!(fs::read_to_string(out.join("other.txt")).unwrap(), "fine");
    let names: Vec<_> = fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names.len(), 2, "no temporary file is left: {names:?}");
}

#[test]
fn an_overwrite_replaces_the_old_file() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.zip");
    make_stored_zip(&a, &[("data.txt", "new")]);
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    fs::write(out.join("data.txt"), "old content").unwrap();
    let r = extract(&a, &[], &out, true, &Control::new(), &PortableFiles).unwrap();
    assert_eq!(fs::read_to_string(out.join("data.txt")).unwrap(), "new", "{r:?}");
    assert_eq!(r.files, 1);
}

/// An item typed in another case than the archive spells it (`ß` is two bytes, `ẞ` three) landed under a wrong
/// name: the part to cut off was measured on the typed path.
#[test]
fn an_item_typed_in_another_case_keeps_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.zip");
    make_stored_zip(&a, &[("STRAẞE/sub/a.txt", "a")]);
    let out = dir.path().join("out");
    let r = extract(&a, &["straße/sub".to_owned()], &out, false, &Control::new(), &PortableFiles).unwrap();
    assert_eq!(fs::read_to_string(out.join("sub").join("a.txt")).unwrap(), "a", "{r:?}");
    assert_eq!(r.created, [std::path::absolute(&out).unwrap().join("sub")]);
}

/// Real symbolic links (the platform's job; plain `std` here).
#[cfg(unix)]
struct LinkFiles;

#[cfg(unix)]
impl crate::file_ops::Files for LinkFiles {
    fn make_link(&self, target: &Path, dst: &Path) -> std::io::Result<()> {
        std::os::unix::fs::symlink(target, dst)
    }
}

/// An overwrite opened the file through a link at its place and wrote where the link leads.
#[cfg(unix)]
#[test]
fn an_overwrite_replaces_a_link_instead_of_writing_through_it() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.zip");
    make_stored_zip(&a, &[("config", "from the archive")]);
    let outside = dir.path().join("bashrc");
    fs::write(&outside, "mine").unwrap();
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    std::os::unix::fs::symlink(&outside, out.join("config")).unwrap();
    let r = extract(&a, &[], &out, true, &Control::new(), &PortableFiles).unwrap();
    assert_eq!(fs::read_to_string(&outside).unwrap(), "mine", "{r:?}");
    assert!(out.join("config").symlink_metadata().unwrap().is_file());
    assert_eq!(fs::read_to_string(out.join("config")).unwrap(), "from the archive");
}

/// The links of an archive are made after its files, so a file never lands where one of them leads, and a link is
/// not made below a link.
#[cfg(unix)]
#[test]
fn nothing_is_written_through_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let a = dir.path().join("a.tar");
    let mut tar = ::tar::Builder::new(File::create(&a).unwrap());
    fn add_link(tar: &mut ::tar::Builder<File>, name: &str, target: &Path) {
        let mut header = ::tar::Header::new_gnu();
        header.set_entry_type(::tar::EntryType::Symlink);
        header.set_size(0);
        tar.append_link(&mut header, name, target).unwrap();
    }
    add_link(&mut tar, "d", &outside);
    // Later in the archive: a link below the link `d`, and one below a link that was there before.
    add_link(&mut tar, "d/l", Path::new("/etc/passwd"));
    add_link(&mut tar, "pre/l", Path::new("/etc/passwd"));
    let mut header = ::tar::Header::new_gnu();
    header.set_size(1);
    header.set_mode(0o644);
    header.set_cksum();
    tar.append_data(&mut header, "e/x.txt", &b"x"[..]).unwrap();
    tar.into_inner().unwrap();
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    std::os::unix::fs::symlink(&outside, out.join("pre")).unwrap();
    let r = extract(&a, &[], &out, true, &Control::new(), &LinkFiles).unwrap();
    assert!(out.join("d").symlink_metadata().unwrap().file_type().is_symlink(), "{r:?}");
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0, "{r:?}");
    assert_eq!(fs::read_to_string(out.join("e/x.txt")).unwrap(), "x");
    let mut skipped = r.skipped.clone();
    skipped.sort_unstable();
    assert_eq!(skipped, ["d/l", "pre/l"]);
}

/// A link already on disk (`pre -> outside`, say from an earlier archive) was followed by files, folders and hard
/// links of the next archive: only links were checked against it.
#[cfg(unix)]
#[test]
fn nothing_is_written_below_a_link_that_was_there_before() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("secret"), "s").unwrap();
    let a = dir.path().join("a.tar");
    let mut tar = ::tar::Builder::new(File::create(&a).unwrap());
    let mut header = ::tar::Header::new_gnu();
    header.set_entry_type(::tar::EntryType::Directory);
    header.set_size(0);
    header.set_mode(0o755);
    header.set_cksum();
    tar.append_data(&mut header, "pre/made/", std::io::empty()).unwrap();
    for name in ["pre/autostart/x.desktop", "ok/y.txt"] {
        let mut header = ::tar::Header::new_gnu();
        header.set_size(1);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(&mut header, name, &b"x"[..]).unwrap();
    }
    let mut header = ::tar::Header::new_gnu();
    header.set_entry_type(::tar::EntryType::Link);
    header.set_size(0);
    tar.append_link(&mut header, "ok/hard", "pre/secret").unwrap();
    tar.into_inner().unwrap();
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    std::os::unix::fs::symlink(&outside, out.join("pre")).unwrap();
    let r = extract(&a, &[], &out, true, &Control::new(), &LinkFiles).unwrap();
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 1, "{r:?}");
    assert_eq!(fs::read_to_string(out.join("ok/y.txt")).unwrap(), "x");
    assert!(!out.join("ok/hard").exists());
    let mut skipped = r.skipped.clone();
    skipped.sort_unstable();
    assert_eq!(skipped, ["ok/hard", "pre/autostart", "pre/autostart/x.desktop", "pre/made"]);
}
