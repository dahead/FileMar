use super::*;
use crate::control::Control;
use crate::file_ops::{PortableFiles, Progress};
use std::fs;

/// project/{empty/, src/main.rs, data.bin (compressible)}
fn project(dir: &Path) -> PathBuf {
    let src = dir.join("project");
    fs::create_dir_all(src.join("empty")).unwrap();
    fs::create_dir_all(src.join("src")).unwrap();
    fs::write(src.join("src/main.rs"), "fn main() {}").unwrap();
    fs::write(src.join("data.bin"), vec![b'x'; 200_000]).unwrap();
    src
}

const FORMATS: [ArchiveFormat; 5] =
    [ArchiveFormat::Zip, ArchiveFormat::Tar, ArchiveFormat::TarGz, ArchiveFormat::TarXz, ArchiveFormat::TarZst];

#[test]
fn every_writable_format_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let src = project(dir.path());
    for format in FORMATS {
        for level in [Some(0), None, Some(9)] {
            let name = archive_name(dir.path(), std::slice::from_ref(&src), format);
            assert!(name.to_string_lossy().ends_with(format.extension()));
            let progress = Progress::default();
            compress(std::slice::from_ref(&src), &name, format, level, &Control::new(), &progress, &PortableFiles)
                .unwrap();
            let snap = progress.snapshot();
            assert_eq!((snap.done_bytes, snap.total_bytes), (200_012, 200_012), "{format:?}");
            assert_eq!(snap.done_items, snap.total_items, "{format:?}");
            if level == Some(9) && format != ArchiveFormat::Tar {
                assert!(fs::metadata(&name).unwrap().len() < 100_000, "{format:?} compresses");
            }
            let index = ArchiveIndex::open(&name, &|| false).unwrap();
            let paths: Vec<&str> = index.entries.iter().map(|e| e.path.as_str()).collect();
            assert!(paths.contains(&"project/empty"), "{format:?} {paths:?}");
            let out = dir.path().join(format!("out {format:?} {level:?}"));
            let progress = Progress::default();
            extract_with(&name, &[], &out, false, &Control::new(), &progress, &PortableFiles).unwrap();
            assert_eq!(fs::read_to_string(out.join("project/src/main.rs")).unwrap(), "fn main() {}", "{format:?}");
            assert_eq!(fs::metadata(out.join("project/data.bin")).unwrap().len(), 200_000);
            assert_eq!(progress.snapshot().done_bytes, 200_012, "{format:?}");
        }
    }
}

#[test]
fn seven_zip_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let src = project(dir.path());
    let target = dir.path().join("a.7z");
    let r =
        compress(&[src], &target, ArchiveFormat::SevenZ, None, &Control::new(), &Progress::default(), &PortableFiles);
    assert_eq!(r.unwrap_err().kind(), io::ErrorKind::Unsupported);
    assert!(!target.exists());
}

#[test]
fn cancelled_tar_zst_leaves_no_partial_archive() {
    let dir = tempfile::tempdir().unwrap();
    let src = project(dir.path());
    let control = Control::new();
    control.cancel();
    let target = dir.path().join("a.tar.zst");
    let result =
        compress_job(&[src], &target, ArchiveFormat::TarZst, None, &control, &Progress::default(), &PortableFiles);
    assert!(result.outcome.cancelled && result.undo.is_none());
    assert!(!target.exists());
}

#[test]
fn the_compress_and_extract_jobs_can_be_undone() {
    let dir = tempfile::tempdir().unwrap();
    let src = project(dir.path());
    let target = dir.path().join("p.tar.gz");
    let progress = Progress::default();
    let made = compress_job(&[src], &target, ArchiveFormat::TarGz, None, &Control::new(), &progress, &PortableFiles);
    assert_eq!(made.undo, Some(crate::undo::UndoEntry::Created { paths: vec![target.clone()] }));
    let progress = Progress::default();
    let here = extract_job(std::slice::from_ref(&target), None, &Control::new(), &progress, &PortableFiles);
    assert!(here.outcome.errors.is_empty(), "{}", here.outcome.errors_text());
    assert_eq!(here.outcome.created, [dir.path().join("p")]);
    let snap = progress.snapshot();
    assert_eq!((snap.done_bytes, snap.total_bytes), (200_012, 200_012));
    let into = dir.path().join("into");
    let again =
        extract_job(&[target.clone(), target], Some(&into), &Control::new(), &Progress::default(), &PortableFiles);
    assert_eq!(again.outcome.created, [into.join("project")]);
    assert_eq!(again.outcome.errors.len(), 2, "the second run keeps the existing files");
}

#[test]
fn xz_dictionary_is_no_larger_than_the_input() {
    let dict = |level, input| super::write_tar::xz_options(level, input).lzma_options.dict_size;
    assert_eq!(dict(6, 300), lzma_rust2::DICT_SIZE_MIN);
    assert_eq!(dict(6, 300_000), 512 * 1024);
    assert_eq!(dict(6, 1 << 40), 8 << 20, "the level's own dictionary for large inputs");
    assert_eq!(dict(0, 1 << 40), lzma_rust2::XzOptions::with_preset(0).lzma_options.dict_size);
}

/// A drive or share root has no file name: its entries got absolute paths (`/Windows/...`).
#[test]
fn a_root_is_stored_under_a_name() {
    use super::compress::source_name;
    assert_eq!(source_name(Path::new("/")), "root");
    assert_eq!(source_name(Path::new("/home/x")), "x");
    if cfg!(windows) {
        assert_eq!(source_name(Path::new(r"C:\")), "C");
        assert_eq!(source_name(Path::new(r"\\?\D:\")), "D");
        assert_eq!(source_name(Path::new(r"\\server\share\")), "share");
    }
}
