use super::*;
use crate::control::Control;
use crate::hash::{Sha256, to_hex};
use std::fs;
use std::io::Write;

fn sha(data: &[u8]) -> String {
    let mut h = Sha256::default();
    h.update(data);
    to_hex(&h.finish())
}

#[test]
fn version_parses_and_orders() {
    assert_eq!(Version::parse("v0.9"), Some(Version([0, 9, 0])));
    assert_eq!(Version::parse("1.2.3+abc"), Some(Version([1, 2, 3])));
    assert_eq!(Version::parse("1"), None);
    assert_eq!(Version::parse("1.2.3.4"), None);
    assert_eq!(Version::parse("1.x"), None);
    assert!(Version::parse("0.10.0") > Version::parse("0.9.9"));
    assert_eq!(Version([0, 2, 0]).to_string(), "0.2.0");
}

#[test]
fn manifest_location_appends_the_name_to_folders() {
    let name = manifest_name("linux-x86_64");
    assert_eq!(manifest_location("https://example.org/up/", "linux-x86_64"), format!("https://example.org/up/{name}"));
    assert_eq!(manifest_location(" https://x.org/a.JSON ", "linux-x86_64"), "https://x.org/a.JSON");
    let share = manifest_location("/srv/updates", "linux-x86_64");
    assert_eq!(Path::new(&share), Path::new("/srv/updates").join(&name));
}

#[test]
fn package_urls_resolve_against_the_manifest() {
    let web = "https://codeberg.org/o/r/releases/download/v1.0.0/filemar-update-linux-x86_64.json?x=1";
    assert_eq!(resolve(web, "a.tar.gz"), "https://codeberg.org/o/r/releases/download/v1.0.0/a.tar.gz");
    assert_eq!(resolve(web, "https://other.org/b.zip"), "https://other.org/b.zip");
    assert_eq!(Path::new(&resolve("/srv/u/m.json", "p.zip")), Path::new("/srv/u/p.zip"));
    assert_eq!(resolve("/srv/u/m.json", "/abs/p.zip"), "/abs/p.zip");
}

#[test]
fn sources_are_split_without_duplicates() {
    assert_eq!(split_sources(" \\\\srv\\up ; https://a.org\n\\\\SRV\\UP;;"), vec!["\\\\srv\\up", "https://a.org"]);
}

fn manifest_json(version: &str) -> String {
    format!(
        r#"{{"version":"{version}","date":"2026-11-06","notes":"New","packages":{{
            "tarball":{{"url":"f.tar.gz","size":3,"sha256":"AB","exe":"f/filemar","exe_sha256":"cd"}}}}}}"#
    )
}

#[test]
fn newer_manifest_gives_a_release_with_resolved_url() {
    let current = Version([0, 2, 0]);
    let release = parse_manifest(&manifest_json("0.3"), "https://h/d/m.json", PackageKind::Tarball, current)
        .expect("valid")
        .expect("newer");
    assert_eq!(release.version, Version([0, 3, 0]));
    assert_eq!(release.package.url, "https://h/d/f.tar.gz");
    assert_eq!(release.notes, "New");
}

#[test]
fn a_web_manifest_may_not_name_local_or_unencrypted_packages() {
    let current = Version([0, 2, 0]);
    for url in [
        "http://h/f.tar.gz",
        "/etc/f.tar.gz",
        "\\\\\\\\server\\\\share\\\\f.tar.gz",
        "file:///tmp/f.tar.gz",
        "ftp://h/f.tar.gz",
    ] {
        let text = manifest_json("0.3").replace("f.tar.gz", url);
        assert!(parse_manifest(&text, "https://h/d/m.json", PackageKind::Tarball, current).is_err(), "{url}");
    }
    // A manifest on a share names the package next to it; one at an unencrypted address is not read at all.
    let share =
        parse_manifest(&manifest_json("0.3"), "/srv/up/m.json", PackageKind::Tarball, current).unwrap().unwrap();
    assert_eq!(Path::new(&share.package.url), Path::new("/srv/up/f.tar.gz"));
    assert!(check_address("http://h/d/m.json").is_err());
    assert!(check_address("HTTPS://h/d/m.json").is_ok() && check_address("/srv/up/m.json").is_ok());
    assert_eq!((size_limit(0), size_limit(42)), (MAX_PACKAGE_BYTES, 42));
}

#[test]
fn same_or_older_manifest_gives_none() {
    let current = Version([0, 3, 0]);
    let got = parse_manifest(&manifest_json("0.3.0"), "m.json", PackageKind::Tarball, current);
    assert_eq!(got, Ok(None));
}

#[test]
fn manifest_without_the_package_kind_is_an_error() {
    let got = parse_manifest(&manifest_json("9.0"), "m.json", PackageKind::AppImage, Version([0, 1, 0]));
    assert!(got.is_err());
}

#[test]
fn newest_release_wins() {
    let r = |v: [u32; 3]| Release {
        version: Version(v),
        date: String::new(),
        notes: String::new(),
        package: Package::default(),
    };
    assert_eq!(newest([r([0, 3, 0]), r([0, 4, 1]), r([0, 4, 0])]).map(|r| r.version), Some(Version([0, 4, 1])));
}

#[test]
fn release_asset_finds_the_download_address() {
    let json = r#"{"tag_name":"v1","assets":[{"name":"a","browser_download_url":"https://x/a"},
        {"name":"filemar-update-linux-x86_64.json","browser_download_url":"https://x/m.json","size":3}]}"#;
    assert_eq!(release_asset(json, "filemar-update-linux-x86_64.json"), Ok(Some("https://x/m.json".into())));
    assert_eq!(release_asset(json, "nope"), Ok(None));
}

/// A tar header for a regular file (ustar, name split into prefix + name when `prefix` is given).
fn tar_entry(out: &mut Vec<u8>, kind: u8, prefix: &str, name: &str, data: &[u8]) {
    let mut h = [0u8; 512];
    h[..name.len()].copy_from_slice(name.as_bytes());
    let size = format!("{:011o}\0", data.len());
    h[124..136].copy_from_slice(size.as_bytes());
    h[156] = kind;
    h[257..263].copy_from_slice(b"ustar\0");
    h[345..345 + prefix.len()].copy_from_slice(prefix.as_bytes());
    out.extend_from_slice(&h);
    out.extend_from_slice(data);
    out.resize(out.len().div_ceil(512) * 512, 0);
}

fn tarball(exe: &[u8]) -> Vec<u8> {
    let mut tar = Vec::new();
    tar_entry(&mut tar, b'0', "", "filemar-1.0.0/README.md", b"readme");
    let long = format!("{}/filemar", "x".repeat(120));
    tar_entry(&mut tar, b'L', "", "././@LongLink", format!("{long}\0").as_bytes());
    tar_entry(&mut tar, b'0', "", "ignored-short-name", b"long");
    tar_entry(&mut tar, b'0', "filemar-1.0.0", "filemar", exe);
    tar.extend_from_slice(&[0u8; 1024]);
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&tar).expect("gzip");
    gz.finish().expect("gzip")
}

#[test]
fn tar_reader_finds_prefixed_and_long_names() {
    let mut tar = Vec::new();
    let long = format!("{}/filemar", "x".repeat(120));
    tar_entry(&mut tar, b'L', "", "././@LongLink", format!("{long}\0").as_bytes());
    tar_entry(&mut tar, b'0', "", "short", b"long");
    tar_entry(&mut tar, b'0', "dir", "filemar", b"prefixed");
    let mut out = Vec::new();
    assert!(tar::extract_one(&mut tar.as_slice(), &long, &mut out).expect("read"));
    assert_eq!(out, b"long");
    out.clear();
    assert!(tar::extract_one(&mut tar.as_slice(), "./dir/filemar", &mut out).expect("read"));
    assert_eq!(out, b"prefixed");
    assert!(!tar::extract_one(&mut tar.as_slice(), "short", &mut Vec::new()).expect("read"));
}

#[test]
fn prepare_takes_the_program_out_of_a_tarball() {
    let dir = tempfile::tempdir().expect("tempdir");
    let exe = b"new program".to_vec();
    let pkg = tarball(&exe);
    let download = dir.path().join("filemar.download");
    fs::write(&download, &pkg).expect("write");
    let package = Package {
        url: String::new(),
        size: pkg.len() as u64,
        sha256: sha(&pkg).to_uppercase(),
        exe: "filemar-1.0.0/filemar".into(),
        exe_sha256: sha(&exe),
        companions: Vec::new(),
        plugin_files: Vec::new(),
    };
    let new_exe = dir.path().join("filemar.new");
    prepare(&download, PackageKind::Tarball, &package, &new_exe, &Control::new()).expect("prepared");
    assert_eq!(fs::read(&new_exe).expect("read"), exe);
}

#[test]
fn prepare_rejects_a_package_with_a_wrong_checksum() {
    let dir = tempfile::tempdir().expect("tempdir");
    let download = dir.path().join("p");
    fs::write(&download, b"data").expect("write");
    let package = Package { sha256: sha(b"other"), exe_sha256: sha(b"data"), ..Default::default() };
    let new_exe = dir.path().join("n");
    assert!(prepare(&download, PackageKind::AppImage, &package, &new_exe, &Control::new()).is_err());
    assert!(!new_exe.exists());
}

#[test]
fn prepare_takes_the_program_out_of_a_zip() {
    let dir = tempfile::tempdir().expect("tempdir");
    let download = dir.path().join("p.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&download).expect("create"));
    zip.start_file("filemar.exe", zip::write::SimpleFileOptions::default()).expect("entry");
    zip.write_all(b"exe bytes").expect("write");
    zip.finish().expect("finish");
    let bytes = fs::read(&download).expect("read");
    let package =
        Package { sha256: sha(&bytes), exe: "filemar.exe".into(), exe_sha256: sha(b"exe bytes"), ..Default::default() };
    let new_exe = dir.path().join("filemar.exe.new");
    prepare(&download, PackageKind::Zip, &package, &new_exe, &Control::new()).expect("prepared");
    assert_eq!(fs::read(&new_exe).expect("read"), b"exe bytes");
}

#[test]
fn swap_rollback_and_cleanup() {
    let dir = tempfile::tempdir().expect("tempdir");
    let target = dir.path().join("filemar");
    let new_exe = sibling(&target, ".new");
    fs::write(&target, b"old").expect("write");
    fs::write(&new_exe, b"new").expect("write");
    swap(&target, &new_exe, &[]).expect("swap");
    assert_eq!(fs::read(&target).expect("read"), b"new");
    assert_eq!(fs::read(sibling(&target, ".old")).expect("read"), b"old");
    rollback(&target, &new_exe, &[]).expect("rollback");
    assert_eq!(fs::read(&target).expect("read"), b"old");
    swap(&target, &new_exe, &[]).expect("swap");
    assert!(cleanup(&target));
    assert!(!sibling(&target, ".old").exists());
    assert_eq!(fs::read(&target).expect("read"), b"new");
}

#[test]
fn prepare_takes_companions_out_of_a_zip() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("filemar.exe", b"exe".as_slice()), ("filemar-plugin-host.exe", b"host")] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).expect("entry");
        zip.write_all(bytes).expect("write");
    }
    let bytes = zip.finish().expect("zip").into_inner();
    let download = dir.path().join("f.zip");
    fs::write(&download, &bytes).expect("write");
    let host = PackageFile { path: "filemar-plugin-host.exe".into(), sha256: sha(b"host") };
    let mut package = Package {
        sha256: sha(&bytes),
        exe: "filemar.exe".into(),
        exe_sha256: sha(b"exe"),
        companions: vec![host],
        ..Default::default()
    };
    let new_exe = dir.path().join("filemar.exe.new");
    prepare(&download, PackageKind::Zip, &package, &new_exe, &Control::new()).expect("prepared");
    assert_eq!(fs::read(dir.path().join("filemar-plugin-host.exe.new")).expect("read"), b"host");
    package.companions[0].sha256 = sha(b"other");
    assert!(prepare(&download, PackageKind::Zip, &package, &new_exe, &Control::new()).is_err());
    assert!(!new_exe.exists() && !dir.path().join("filemar-plugin-host.exe.new").exists());
}

#[test]
fn swap_installs_a_new_companion_and_rollback_removes_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (target, host) = (dir.path().join("filemar"), dir.path().join("filemar-plugin-host"));
    let new_exe = sibling(&target, ".new");
    fs::write(&target, b"old").expect("write");
    fs::write(&new_exe, b"new").expect("write");
    fs::write(sibling(&host, ".new"), b"host").expect("write");
    let companions = [host.clone()];
    swap(&target, &new_exe, &companions).expect("swap");
    assert_eq!(fs::read(&host).expect("read"), b"host");
    rollback(&target, &new_exe, &companions).expect("rollback");
    assert!(!host.exists() && sibling(&host, ".new").exists());
    assert_eq!(fs::read(&target).expect("read"), b"old");
}

#[test]
fn companion_names_must_be_plain_file_names() {
    let exe = Path::new("/opt/filemar/filemar");
    let file = |path: &str| PackageFile { path: path.into(), sha256: "ab".into() };
    assert_eq!(
        companion_path(exe, &file("filemar-1.0/filemar-plugin-host")),
        Some(exe.with_file_name("filemar-plugin-host"))
    );
    assert_eq!(companion_path(exe, &file("filemar-1.0/..")), None);
    assert_eq!(companion_path(exe, &file("x/filemar")), None);
}

#[test]
fn bundled_plugins_live_in_lib_for_a_program_in_bin() {
    let plugins = |exe: &str| bundled_plugins_dir(Path::new(exe));
    assert_eq!(plugins("/usr/local/bin/filemar"), Path::new("/usr/local/lib/filemar/plugins"));
    assert_eq!(plugins("/opt/filemar/filemar"), Path::new("/opt/filemar/plugins"));
    assert_eq!(plugins("filemar"), Path::new("plugins"));
}

#[test]
fn plugin_files_stay_below_the_plugin_folder() {
    let exe = Path::new("/home/u/.local/bin/filemar");
    let file = |path: &str| PackageFile { path: path.into(), sha256: "ab".into() };
    let lib = Path::new("/home/u/.local/lib/filemar/plugins");
    assert_eq!(
        plugin_file_path(exe, &file("filemar-1.0/plugins/git/i18n/de.toml")),
        Some(lib.join("git/i18n/de.toml"))
    );
    assert_eq!(plugin_file_path(exe, &file("plugins/git/plugin.toml")), Some(lib.join("git/plugin.toml")));
    for bad in ["plugins/git", "filemar-1.0/plugins/../x/y", "a/b/plugins/git/x", "filemar-1.0/git/x", "plugins/c:/x"] {
        assert_eq!(plugin_file_path(exe, &file(bad)), None, "{bad}");
    }
}

#[test]
fn prepare_and_swap_put_plugin_files_into_their_folders() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("filemar.exe", b"exe".as_slice()), ("plugins/git/plugin.toml", b"git")] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).expect("entry");
        zip.write_all(bytes).expect("write");
    }
    let bytes = zip.finish().expect("zip").into_inner();
    let download = dir.path().join("f.zip");
    fs::write(&download, &bytes).expect("write");
    let package = Package {
        sha256: sha(&bytes),
        exe: "filemar.exe".into(),
        exe_sha256: sha(b"exe"),
        plugin_files: vec![PackageFile { path: "plugins/git/plugin.toml".into(), sha256: sha(b"git") }],
        ..Default::default()
    };
    let (target, new_exe) = (dir.path().join("filemar.exe"), dir.path().join("filemar.exe.new"));
    fs::write(&target, b"old").expect("write");
    prepare(&download, PackageKind::Zip, &package, &new_exe, &Control::new()).expect("prepared");
    let manifest = dir.path().join("plugins/git/plugin.toml");
    let files: Vec<_> = install_targets(&target, &package).into_iter().filter_map(|(t, _)| t).collect();
    assert_eq!(files, std::slice::from_ref(&manifest));
    swap(&target, &new_exe, &files).expect("swap");
    assert_eq!(fs::read(&manifest).expect("read"), b"git");
    fs::write(sibling(&manifest, ".old"), b"left over").expect("write");
    assert!(cleanup_tree(&dir.path().join("plugins")));
    assert!(!sibling(&manifest, ".old").exists() && manifest.exists());
}

#[test]
fn prepare_takes_every_file_out_of_a_tarball_in_one_pass() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut tar = Vec::new();
    tar_entry(&mut tar, b'0', "filemar-1.0.0", "filemar", b"exe");
    tar_entry(&mut tar, b'0', "filemar-1.0.0", "filemar-plugin-host", b"host");
    tar_entry(&mut tar, b'0', "filemar-1.0.0/plugins/git", "plugin.toml", b"git");
    tar.extend_from_slice(&[0u8; 1024]);
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&tar).expect("gzip");
    let bytes = gz.finish().expect("gzip");
    let download = dir.path().join("f.tar.gz");
    fs::write(&download, &bytes).expect("write");
    let file = |path: &str, data: &[u8]| PackageFile { path: path.into(), sha256: sha(data) };
    let mut package = Package {
        sha256: sha(&bytes),
        exe: "filemar-1.0.0/filemar".into(),
        exe_sha256: sha(b"exe"),
        companions: vec![file("filemar-1.0.0/filemar-plugin-host", b"host")],
        plugin_files: vec![file("filemar-1.0.0/plugins/git/plugin.toml", b"git")],
        ..Default::default()
    };
    let new_exe = dir.path().join("filemar.new");
    prepare(&download, PackageKind::Tarball, &package, &new_exe, &Control::new()).expect("prepared");
    assert_eq!(fs::read(dir.path().join("filemar-plugin-host.new")).expect("read"), b"host");
    assert_eq!(fs::read(dir.path().join("plugins/git/plugin.toml.new")).expect("read"), b"git");
    package.plugin_files.push(file("filemar-1.0.0/plugins/tags/plugin.toml", b"tags"));
    let error = prepare(&download, PackageKind::Tarball, &package, &new_exe, &Control::new()).expect_err("missing");
    assert!(error.contains("plugins/tags/plugin.toml"), "{error}");
    assert!(!dir.path().join("plugins/git/plugin.toml.new").exists());
}
