use super::*;

fn raw(s: &str) -> Args {
    parse(from_raw(s))
}

fn argv(args: &[&str]) -> Args {
    parse(from_argv(args.iter().map(|a| a.to_string())))
}

fn lookup_with(is_file: bool) -> (impl Fn(&str) -> Option<PathBuf>, impl Fn(&Path) -> bool) {
    let shell = |name: &str| name.eq_ignore_ascii_case("shell:Downloads").then(|| std::env::temp_dir().join("dl"));
    (shell, move |_: &Path| is_file)
}

fn resolve_with(args: &Args, is_file: bool) -> Target {
    let (shell, file) = lookup_with(is_file);
    resolve(args, &Lookup { style: PathStyle::native(), shell_folder: &shell, is_file: &file })
}

#[test]
fn raw_select_with_comma_and_quotes() {
    let args = raw(r#"/select,"C:\a b\c,d.txt""#);
    assert_eq!(args.select.as_deref(), Some(r"C:\a b\c,d.txt"));
}

#[test]
fn raw_select_with_space() {
    assert_eq!(raw(r"/select C:\x.txt").select.as_deref(), Some(r"C:\x.txt"));
}

#[test]
fn raw_switches_are_ignored() {
    let args = raw(r"/e,/root,C:\data,/n,/separate");
    assert_eq!(args.path.as_deref(), Some(r"C:\data"));
    assert!(args.select.is_none());
}

#[test]
fn raw_unquoted_path_keeps_spaces() {
    assert_eq!(raw(r"C:\Program Files").path.as_deref(), Some(r"C:\Program Files"));
}

#[test]
fn idlist_handle_is_skipped() {
    assert_eq!(raw(r"/idlist,:1234:5678,C:\x").path.as_deref(), Some(r"C:\x"));
}

#[test]
fn filemar_switches_are_collected() {
    let args = argv(&["--autostart", "--new-window"]);
    assert!(args.has_switch("--autostart") && args.new_window && args.path.is_none());
}

#[test]
fn a_restart_names_the_process_it_replaces() {
    assert_eq!(argv(&["--wait-instance", "--from-pid=4711"]).from_pid(), Some(4711));
    assert_eq!(argv(&["--from-pid"]).from_pid(), None);
    assert_eq!(argv(&["--from-pidx=1"]).from_pid(), None);
}

#[test]
fn argv_splits_glued_switch_only() {
    let args = argv(&["/select,/home/me/a,b.txt"]);
    assert_eq!(args.select.as_deref(), Some("/home/me/a,b.txt"));
    assert_eq!(argv(&["/home/me/a,b"]).path.as_deref(), Some("/home/me/a,b"));
}

#[test]
fn argv_separate_select_value() {
    assert_eq!(argv(&["/select", "/tmp/x"]).select.as_deref(), Some("/tmp/x"));
}

#[test]
fn this_pc_clsid_opens_this_pc() {
    let target = resolve_with(&raw(THIS_PC_CLSID), false);
    assert_eq!(target, Target::Folder { folder: THIS_PC.into(), select: None });
}

#[test]
fn unknown_clsid_is_handed_off() {
    assert_eq!(resolve_with(&raw("::{21EC2020-3AEA-1069-A2DD-08002B30309D}"), false), Target::HandOff);
}

#[test]
fn shell_folder_resolves() {
    let target = resolve_with(&raw("shell:downloads"), false);
    assert_eq!(target, Target::Folder { folder: std::env::temp_dir().join("dl"), select: None });
}

#[test]
fn file_is_opened() {
    let file = std::env::temp_dir().join("a.txt");
    let target = resolve_with(&argv(&[file.to_str().unwrap()]), true);
    assert_eq!(target, Target::File(file));
}

#[test]
fn select_shows_folder_with_item() {
    let dir = std::env::temp_dir();
    let item = dir.join("report.pdf");
    let target = resolve_with(&argv(&["/select", item.to_str().unwrap()]), true);
    assert_eq!(target, Target::Folder { folder: dir, select: Some("report.pdf".into()) });
}

#[test]
fn select_of_root_selects_it_in_this_pc() {
    let temp = std::env::temp_dir();
    let root = temp.ancestors().last().unwrap();
    let target = resolve_with(&argv(&["/select", root.to_str().unwrap()]), false);
    assert!(matches!(target, Target::Folder { folder, .. } if virtual_folder::is_this_pc(&folder)));
}

#[test]
fn file_urls_are_decoded() {
    assert_eq!(file_url_to_path("file:///C:/a%20b/c", PathStyle::Windows).as_deref(), Some(r"C:\a b\c"));
    assert_eq!(file_url_to_path("file://srv/share/x", PathStyle::Windows).as_deref(), Some(r"\\srv\share\x"));
    assert_eq!(file_url_to_path("FILE://localhost/home/%C3%A4", PathStyle::Unix).as_deref(), Some("/home/ä"));
    assert_eq!(file_url_to_path("https://x", PathStyle::Unix), None);
}

#[test]
fn forward_round_trip() {
    let folder = Target::Folder { folder: "/tmp".into(), select: Some("a b".into()) };
    assert_eq!(Target::from_forward(&folder.to_forward()), folder);
    let plain = Target::Folder { folder: "/tmp".into(), select: None };
    assert_eq!(Target::from_forward(&plain.to_forward()), plain);
    let file = Target::File("/tmp/x".into());
    let mut args = vec!["--autostart".to_owned()];
    args.extend(file.to_forward());
    assert_eq!(Target::from_forward(&args), file);
}
