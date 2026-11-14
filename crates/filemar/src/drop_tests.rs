//! Effects of drops: files and nodes into folders and containers.

use super::*;

fn drag(paths: &[&str], external: bool) -> Drag {
    let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let volumes = Arc::new(vec![PathBuf::from("/")]);
    let (dirs, case) = (Vec::new(), PathCase::Sensitive);
    Drag { paths: paths.into(), dirs, prepared: None, fetched: None, volumes, case, external, nodes: None }
}

#[test]
fn nodes_move_inside_their_root_copy_with_ctrl_and_go_out_as_copies() {
    let node = |ids: &[&str]| PathBuf::from(filemar_core::chain::path("p", "db", ids));
    let mut d = drag(&[], false);
    d.paths = vec![node(&["t", "a"])].into();
    d.nodes = Some(NodeDrag { can_copy: true, can_move: true, copy_out: false, move_out: false });
    let ctrl = DragKeys { ctrl: true, ..DragKeys::default() };
    let shift = DragKeys { shift: true, ..DragKeys::default() };
    assert_eq!(d.effect_into(&node(&["u"]), DragKeys::default()), DropEffect::Move);
    assert_eq!(d.effect_into(&node(&["u"]), ctrl), DropEffect::Copy);
    assert_eq!(d.effect_into(&node(&["t"]), DragKeys::default()), DropEffect::None, "where it is");
    assert_eq!(d.effect_into(&node(&["t"]), ctrl), DropEffect::Copy);
    assert_eq!(d.effect_into(&node(&["t", "a"]), DragKeys::default()), DropEffect::None, "into itself");
    assert_eq!(d.effect_into(Path::new("/data"), DragKeys::default()), DropEffect::None, "nothing it holds is read");
    d.nodes = Some(NodeDrag { can_copy: true, can_move: false, copy_out: true, move_out: false });
    assert_eq!(d.effect_into(&node(&["u"]), DragKeys::default()), DropEffect::Copy);
    assert_eq!(d.effect_into(&node(&["u"]), shift), DropEffect::None, "it cannot be moved");
    assert_eq!(d.effect_into(Path::new("/data"), DragKeys::default()), DropEffect::Copy, "out of its root");
    assert_eq!(d.effect_into(Path::new("/data"), shift), DropEffect::Copy, "it cannot be deleted");
    d.nodes = Some(NodeDrag { can_copy: false, can_move: false, copy_out: true, move_out: true });
    assert_eq!(d.effect_into(Path::new("/data"), shift), DropEffect::Move);
}

#[test]
fn files_go_into_a_container_that_takes_copies() {
    use crate::plugins::vfs::{kinds, types};
    use filemar_plugin_api::abi::{CAN_WRITE, NODE_TYPE_CONTAINER};
    use filemar_plugin_host::client::NodeType;
    let creates = vec!["blob".to_owned()];
    types::set("drop-test", NodeType { id: "box".into(), flags: NODE_TYPE_CONTAINER, creates, ..NodeType::default() });
    types::set("drop-test", NodeType { id: "blob".into(), capabilities: CAN_WRITE, ..NodeType::default() });
    let (takes, other) =
        (filemar_core::chain::path("drop-test", "db", &["in"]), filemar_core::chain::path("drop-test", "db", &["x"]));
    kinds::note(&takes, "box");
    let files = drag(&["/home/a.txt"], false);
    let shift = DragKeys { shift: true, ..DragKeys::default() };
    assert_eq!(files.effect_into(Path::new(&takes), DragKeys::default()), DropEffect::Copy);
    assert_eq!(files.effect_into(Path::new(&takes), shift), DropEffect::Move);
    assert_eq!(files.effect_into(Path::new(&other), DragKeys::default()), DropEffect::None, "a type not known");
    types::remove("drop-test", None);
    kinds::forget("drop-test");
}

#[test]
fn a_drag_inside_filemar_moves_within_one_drive() {
    let effect = drag(&["/home/a.txt"], false).effect_into(Path::new("/data"), DragKeys::default());
    assert_eq!(effect, DropEffect::Move);
}

#[test]
fn files_from_other_programs_are_copied_within_one_drive() {
    let d = drag(&["/tmp/attachment.pdf"], true);
    assert_eq!(d.effect_into(Path::new("/data"), DragKeys::default()), DropEffect::Copy);
    let shift = DragKeys { shift: true, ..DragKeys::default() };
    assert_eq!(d.effect_into(Path::new("/data"), shift), DropEffect::Move);
}
