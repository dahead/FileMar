//! Archives on Linux, where the platform's `Files` does what the core cannot: links come out of a tar as links,
//! executable files stay executable, and nothing is written through a link the archive brings along.

use super::files::LinuxFiles;
use filemar_core::archive::{ArchiveFormat, compress, extract};
use filemar_core::control::Control;
use filemar_core::file_ops::Progress;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::Path;

fn mode(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().mode() & 0o777
}

/// Executable bits were lost and symbolic links left out silently, both when compressing and when extracting.
#[test]
fn a_tar_keeps_links_and_executable_bits() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("tool");
    fs::create_dir_all(src.join("bin")).unwrap();
    fs::write(src.join("bin/run.sh"), "#!/bin/sh\n").unwrap();
    fs::set_permissions(src.join("bin/run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(src.join("notes.txt"), "n").unwrap();
    fs::set_permissions(src.join("notes.txt"), fs::Permissions::from_mode(0o644)).unwrap();
    symlink("bin/run.sh", src.join("run")).unwrap();
    symlink("/nowhere/at/all", src.join("broken")).unwrap();

    for format in [ArchiveFormat::Tar, ArchiveFormat::TarGz] {
        let archive = dir.path().join(format!("tool{}", format.extension()));
        let (control, progress) = (Control::new(), Progress::default());
        let sources = std::slice::from_ref(&src);
        let skipped = compress(sources, &archive, format, None, &control, &progress, &LinuxFiles).unwrap();
        assert_eq!(skipped, [], "{format:?}");

        let out = dir.path().join(format!("out-{format:?}"));
        let result = extract(&archive, &[], &out, false, &control, &LinuxFiles).unwrap();
        assert_eq!((result.errors.len(), result.skipped.len()), (0, 0), "{result:?}");
        assert_eq!(fs::read_link(out.join("tool/run")).unwrap(), Path::new("bin/run.sh"));
        assert_eq!(fs::read_link(out.join("tool/broken")).unwrap(), Path::new("/nowhere/at/all"));
        assert_eq!(fs::read_to_string(out.join("tool/run")).unwrap(), "#!/bin/sh\n");
        assert_ne!(mode(&out.join("tool/bin/run.sh")) & 0o100, 0, "{format:?}: executable");
        assert_eq!(mode(&out.join("tool/notes.txt")) & 0o111, 0, "{format:?}: not executable");
    }
}

/// A link of the archive must not become a way out of the target folder for the entries after it.
#[test]
fn nothing_is_written_through_a_link_of_the_archive() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("victim.txt"), "mine").unwrap();
    let archive = dir.path().join("evil.tar");
    let mut tar = tar::Builder::new(fs::File::create(&archive).unwrap());
    let mut link = |name: &str, target: &Path, kind: tar::EntryType| {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_size(0);
        tar.append_link(&mut header, name, target).unwrap();
    };
    link("way", &outside, tar::EntryType::Symlink);
    link("file", &outside.join("victim.txt"), tar::EntryType::Symlink);
    for (name, content) in [("way/planted.txt", "x"), ("file", "overwritten"), ("fine.txt", "f")] {
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o644);
        tar.append_data(&mut header, name, content.as_bytes()).unwrap();
    }
    tar.into_inner().unwrap();

    for overwrite in [false, true] {
        let out = dir.path().join(format!("out-{overwrite}"));
        let result = extract(&archive, &[], &out, overwrite, &Control::new(), &LinuxFiles).unwrap();
        assert!(!outside.join("planted.txt").exists(), "overwrite {overwrite}");
        assert_eq!(fs::read_to_string(outside.join("victim.txt")).unwrap(), "mine", "overwrite {overwrite}");
        assert_eq!(fs::read_to_string(out.join("fine.txt")).unwrap(), "f");
        assert_eq!(result.skipped, ["way/planted.txt", "file"], "{result:?}");
        assert_eq!(fs::read_link(out.join("way")).unwrap(), outside);
    }
}
