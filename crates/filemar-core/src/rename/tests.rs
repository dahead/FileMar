use super::*;

fn src(name: &str) -> RenameSource {
    RenameSource { name: name.into(), is_dir: false, modified: 0 }
}

fn run(sources: &[RenameSource], options: &RenameOptions, existing: &[&str]) -> Vec<RenamePreview> {
    let exists = |n: &str| existing.iter().any(|e| e.eq_ignore_ascii_case(n));
    let date = |_t: i64| "2026-01-02".to_owned();
    let ctx = FolderContext {
        rules: NameRules::WINDOWS,
        case: PathCase::Insensitive,
        exists: &exists,
        date: &date,
        today: "2026-11-06".into(),
    };
    preview(sources, options, &ctx)
}

fn new_names(p: &[RenamePreview]) -> Vec<&str> {
    p.iter().map(|p| p.new.as_str()).collect()
}

#[test]
fn literal_search_replace_on_the_stem() {
    let o = RenameOptions { search: "a.".into(), replace: "$1".into(), ..Default::default() };
    let p = run(&[src("a.a.txt"), src("Xa.txt")], &o, &[]);
    assert_eq!(new_names(&p), ["$1a.txt", "Xa.txt"], "literal mode: dot and $ are not special");
}

#[test]
fn regex_groups_case_and_first_match_only() {
    let o = RenameOptions {
        search: r"(\d+)".into(),
        replace: "#$1".into(),
        use_regex: true,
        replace_all: false,
        ..Default::default()
    };
    assert_eq!(new_names(&run(&[src("a1b2.txt")], &o, &[])), ["a#1b2.txt"]);
    let bad = RenameOptions { search: "(".into(), use_regex: true, ..Default::default() };
    assert_eq!(run(&[src("a")], &bad, &[])[0].problem, Some(RenameProblem::InvalidRegex));
}

#[test]
fn match_case() {
    let o = RenameOptions { search: "A".into(), replace: "x".into(), match_case: true, ..Default::default() };
    assert_eq!(new_names(&run(&[src("aA.txt")], &o, &[])), ["ax.txt"]);
}

#[test]
fn scopes() {
    let ext = RenameOptions {
        search: "jpeg".into(),
        replace: "jpg".into(),
        scope: Scope::ExtensionOnly,
        ..Default::default()
    };
    assert_eq!(new_names(&run(&[src("jpeg.jpeg")], &ext, &[])), ["jpeg.jpg"]);
    let all =
        RenameOptions { search: ".".into(), replace: "_".into(), scope: Scope::NameAndExtension, ..Default::default() };
    assert_eq!(new_names(&run(&[src("a.b.c")], &all, &[])), ["a_b_c"]);
}

#[test]
fn patterns_and_counter() {
    let o = RenameOptions { pattern: "Trip {n} {name} {date}".into(), start: 9, digits: 2, ..Default::default() };
    let mut s = src("img.JPG");
    s.modified = 1;
    let p = run(&[s, src("b.jpg")], &o, &[]);
    assert_eq!(new_names(&p), ["Trip 09 img 2026-01-02.JPG", "Trip 10 b.jpg"]);
    let folder = RenameSource { name: "my.folder".into(), is_dir: true, modified: 0 };
    let o = RenameOptions { pattern: "{name}-{today}".into(), ..Default::default() };
    assert_eq!(new_names(&run(&[folder], &o, &[])), ["my.folder-2026-11-06"]);
}

#[test]
fn case_changes() {
    assert_eq!(change_case("hello wORLD-foo_bar don't", CaseChange::Title), "Hello World-Foo_Bar Don't");
    let o = RenameOptions { case: CaseChange::Upper, ..Default::default() };
    assert_eq!(new_names(&run(&[src("a.txt")], &o, &[])), ["A.txt"], "NameOnly keeps the extension");
    let o = RenameOptions { case: CaseChange::Lower, scope: Scope::NameAndExtension, ..Default::default() };
    assert_eq!(new_names(&run(&[src("A.TXT")], &o, &[])), ["a.txt"]);
}

#[test]
fn problems() {
    let o = RenameOptions { pattern: "same".into(), ..Default::default() };
    let p = run(&[src("a.txt"), src("b.txt")], &o, &[]);
    assert!(p.iter().all(|p| p.problem == Some(RenameProblem::Duplicate)));

    let o = RenameOptions { search: "a".into(), replace: "taken".into(), ..Default::default() };
    assert_eq!(run(&[src("a.txt")], &o, &["TAKEN.txt"])[0].problem, Some(RenameProblem::AlreadyExists));

    let o = RenameOptions { search: "a".into(), replace: "x?".into(), ..Default::default() };
    assert_eq!(run(&[src("a.txt")], &o, &[])[0].problem, Some(RenameProblem::InvalidCharacters));

    let o = RenameOptions { search: "a".into(), replace: "".into(), ..Default::default() };
    let p = run(&[src("a")], &o, &[]);
    assert_eq!(p[0].problem, Some(RenameProblem::EmptyName));

    // A case-only change is not a conflict: the "existing" file is the source itself.
    let o = RenameOptions { case: CaseChange::Lower, ..Default::default() };
    assert_eq!(run(&[src("PHOTO.jpg")], &o, &["PHOTO.jpg"])[0].problem, None);
}

#[test]
fn cleanup_trims_spaces_and_trailing_dots() {
    let o = RenameOptions { pattern: " {name}. ".into(), ..Default::default() };
    assert_eq!(new_names(&run(&[src("x")], &o, &[])), ["x"]);
}

#[test]
fn a_skipped_item_keeps_its_name_and_stops_the_items_renamed_to_it() {
    // 2 -> 1 is taken by another file, so 2 stays; then 3 -> 2 cannot work, so 3 stays; then 9 -> 3 cannot either.
    let o = RenameOptions { pattern: "{n}".into(), ..Default::default() };
    let p = run(&[src("2.txt"), src("3.txt"), src("9.txt")], &o, &["1.txt"]);
    assert!(p.iter().all(|p| p.problem == Some(RenameProblem::AlreadyExists)), "{p:?}");
}
