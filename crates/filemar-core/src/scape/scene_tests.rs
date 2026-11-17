use super::*;
use crate::control::Control;
use crate::dir_reader::StdDirReader;
use crate::scape::scan::{Limits, scan};

fn entries() -> Vec<RootEntry<'static>> {
    vec![
        RootEntry { name: "docs", size: 0, folder: true },
        RootEntry { name: "src", size: 0, folder: true },
        RootEntry { name: "big.mp4", size: 1 << 30, folder: false },
        RootEntry { name: "small.txt", size: 3, folder: false },
    ]
}

#[test]
fn root_platform_comes_first() {
    let s = Scene::build(&entries()[..], None);
    assert_eq!(s.blocks[0].owner, Owner::Root);
}

#[test]
fn every_item_gets_a_block() {
    let s = Scene::build(&entries()[..], None);
    assert!((0..4).all(|row| s.block_of(Owner::Row(row)).is_some()));
}

#[test]
fn larger_files_are_taller() {
    let s = Scene::build(&entries()[..], None);
    let h = |row| {
        let b = &s.blocks[s.block_of(Owner::Row(row)).unwrap() as usize];
        b.aabb.max.y - b.aabb.min.y
    };
    assert!(h(2) > h(3));
}

#[test]
fn files_stand_on_the_root_platform() {
    let s = Scene::build(&entries()[..], None);
    let root = s.blocks[0].aabb;
    let file = s.blocks[s.block_of(Owner::Row(3)).unwrap() as usize].aabb;
    assert!(file.min.x >= root.min.x && file.max.x <= root.max.x && file.min.z >= root.min.z);
}

#[test]
fn subfolders_stand_behind_the_root() {
    let s = Scene::build(&entries()[..], None);
    let root = s.blocks[0].aabb;
    let docs = s.blocks[s.block_of(Owner::Row(0)).unwrap() as usize].aabb;
    assert!(docs.max.z < root.min.z);
}

#[test]
fn unscanned_subfolder_is_not_read() {
    let s = Scene::build(&entries()[..], None);
    let docs = s.blocks[s.block_of(Owner::Row(0)).unwrap() as usize];
    assert_eq!(docs.look, Look::Platform { read: false });
}

#[test]
fn platforms_do_not_overlap() {
    let names: Vec<String> = (0..40).map(|i| format!("d{i}")).collect();
    let e: Vec<RootEntry> = names.iter().map(|n| RootEntry { name: n, size: 0, folder: true }).collect();
    let s = Scene::build(&e[..], None);
    let plats: Vec<Aabb> = s.blocks.iter().filter(|b| b.is_platform()).map(|b| b.aabb).collect();
    let overlap = |a: &Aabb, b: &Aabb| a.min.x < b.max.x && b.min.x < a.max.x && a.min.z < b.max.z && b.min.z < a.max.z;
    let any = (0..plats.len()).any(|i| (i + 1..plats.len()).any(|j| overlap(&plats[i], &plats[j])));
    assert!(!any);
}

#[test]
fn scanned_contents_appear_on_the_subfolder() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src/inner")).unwrap();
    std::fs::write(dir.path().join("src/main.rs"), b"fn main() {}").unwrap();
    let tree = scan(dir.path(), &["docs", "src"], &StdDirReader, Limits::default(), &Control::new()).unwrap();
    let s = Scene::build(&entries()[..], Some(&tree));
    let main = (0..tree.nodes.len() as u32).find(|&n| tree.name(n) == "main.rs").unwrap();
    assert!(s.block_of(Owner::Node(main)).is_some());
}

#[test]
fn pick_finds_the_block_under_the_ray() {
    let s = Scene::build(&entries()[..], None);
    let b = s.block_of(Owner::Row(2)).unwrap();
    let top = s.blocks[b as usize].aabb.center() + vec3(0.0, 50.0, 0.0);
    assert_eq!(s.pick(top, vec3(0.0, -1.0, 0.0)), Some(b));
}

#[test]
fn group_of_a_file_is_its_platform() {
    let s = Scene::build(&entries()[..], None);
    let b = s.block_of(Owner::Row(3)).unwrap();
    assert_eq!(s.group_of(b).map(|g| g.first), Some(0));
}

#[test]
fn root_reports_what_it_leaves_out() {
    let names: Vec<String> = (0..MAX_ROOT_FILES + 5).map(|i| format!("f{i}")).collect();
    let e: Vec<RootEntry> = names.iter().map(|n| RootEntry { name: n, size: 1, folder: false }).collect();
    assert_eq!(Scene::build(&e[..], None).groups[0].more, 5);
}
