use super::*;
use crate::dir_reader::StdDirReader;
use std::fs;
use std::sync::Mutex;

fn tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    fs::create_dir_all(d.join("sub/deep")).unwrap();
    fs::create_dir_all(d.join(".hidden")).unwrap();
    fs::write(d.join("notes.txt"), "first line\nThe Needle is here\nneedle again\n").unwrap();
    fs::write(d.join("sub/deep/report.TXT"), "nothing to see").unwrap();
    fs::write(d.join("sub/data.log"), b"needle\0\0binary").unwrap();
    fs::write(d.join("sub/image.png"), "needle").unwrap();
    fs::write(d.join(".hidden/secret.txt"), "needle").unwrap();
    let utf16: Vec<u8> =
        [0xFF, 0xFE].into_iter().chain("x\r\nUTF needle\r\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    fs::write(d.join("sub/wide.txt"), utf16).unwrap();
    dir
}

fn names_found(root: &Path, text: &str, options: SearchOptions) -> Vec<String> {
    let filter = TextFilter::new(text).unwrap();
    let mut found = Vec::new();
    name_search(root, &filter, &StdDirReader, &options, &Control::new(), &mut |hit| {
        found.push(hit.path.file_name().unwrap().to_string_lossy().into_owned())
    });
    found.sort();
    found
}

#[test]
fn name_search_rules() {
    let dir = tree();
    let all = SearchOptions::default();
    assert_eq!(names_found(dir.path(), "*.txt", all), ["notes.txt", "report.TXT", "wide.txt"]);
    let flat = SearchOptions { recursive: false, ..all };
    assert_eq!(names_found(dir.path(), "*.txt", flat), ["notes.txt"]);
    let hidden = SearchOptions { include_hidden: true, ..all };
    assert_eq!(names_found(dir.path(), "secret", hidden), ["secret.txt"]);
    let limited = SearchOptions { max_results: 1, ..all };
    assert_eq!(names_found(dir.path(), "*", limited).len(), 1);
}

#[test]
fn content_search_rules() {
    let dir = tree();
    let hits = Mutex::new(Vec::new());
    let n = content_search(dir.path(), "NEEDLE", &StdDirReader, &SearchOptions::default(), &Control::new(), &|h| {
        hits.lock().unwrap().push(h)
    });
    let mut hits = hits.into_inner().unwrap();
    hits.sort_by(|a, b| a.path.cmp(&b.path));
    let summary: Vec<(String, usize, String)> = hits
        .iter()
        .map(|h| (h.path.file_name().unwrap().to_string_lossy().into_owned(), h.line, h.snippet.clone()))
        .collect();
    assert_eq!(n, 2);
    assert_eq!(
        summary,
        [
            ("notes.txt".to_owned(), 2, "The Needle is here".to_owned()),
            ("wide.txt".to_owned(), 2, "UTF needle".to_owned()),
        ]
    );
}

#[test]
fn cancelled_search_stops() {
    let dir = tree();
    let control = Control::new();
    control.cancel();
    let n = content_search(dir.path(), "needle", &StdDirReader, &SearchOptions::default(), &control, &|_| {});
    assert_eq!(n, 0);
}

#[test]
fn long_lines_are_shortened_around_the_match() {
    let line = format!("{}needle{}", "a".repeat(300), "b".repeat(300));
    let s = content::snippet(&line, "needle");
    assert!(s.starts_with('…') && s.ends_with('…'));
    assert_eq!(s.chars().count(), 202);
    assert!(s.contains("needle"));
    assert_eq!(content::snippet("short", "x"), "short");
}

#[test]
fn non_ascii_terms_match_in_any_case_including_a_final_sigma() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    fs::write(&file, "erste Zeile\nDER WEG: ΟΔΟΣ ÜBER\n").unwrap();
    let hit = |term: &str| find_in_file(&file, &term.to_lowercase()).unwrap().map(|(n, _)| n);
    assert_eq!(hit("οδος"), Some(2));
    assert_eq!(hit("ΟΔΟΣ"), Some(2));
    assert_eq!(hit("über"), Some(2));
    assert_eq!(hit("ÖDE"), None);
}

fn scan(bytes: &[u8], term: &str) -> (Option<(usize, String)>, usize) {
    let mut scanner = scan::Scanner::default();
    let found = scanner.find(&mut &bytes[..], &scan::Needle::new(&term.to_lowercase())).unwrap();
    (found, scanner.capacity())
}

#[test]
fn a_long_line_is_searched_in_pieces() {
    let mut text = b"first\n".to_vec();
    text.extend(std::iter::repeat_n(b'x', 4 << 20));
    text.extend(b"Needle\n");
    let (found, held) = scan(&text, "needle");
    let (line, snippet) = found.unwrap();
    assert_eq!(line, 2);
    assert!(snippet.starts_with('…') && snippet.ends_with("Needle"), "{snippet}");
    assert!(held < 3 * scan::PIECE, "{held} bytes held for a 4 MB line");
}

#[test]
fn a_match_across_the_cut_between_pieces_is_found() {
    for start in scan::PIECE - 5..=scan::PIECE {
        let mut text = vec![b'x'; start];
        text.extend(b"needle");
        text.extend(vec![b'y'; scan::PIECE]);
        assert_eq!(scan(&text, "NEEDLE").0.map(|(n, _)| n), Some(1), "match at {start}");
        assert!(scan(&text, "needles").0.is_none());
    }
    // Non-ASCII: two-byte characters, so some cuts fall inside a character.
    for start in 0..4 {
        let mut text = "ä".repeat(scan::PIECE / 2 - 4).into_bytes();
        text.extend(vec![b'x'; start]);
        text.extend("ÖDE".as_bytes());
        text.extend("ä".repeat(scan::PIECE).into_bytes());
        assert_eq!(scan(&text, "öde").0.map(|(n, _)| n), Some(1), "match at {start}");
    }
}

#[test]
fn utf16_files_are_read_in_pieces() {
    let dir = tempfile::tempdir().unwrap();
    // A surrogate pair (😀) lands on the edge of a 64 KB block for one of the paddings.
    for pad in [0usize, 1] {
        let text = format!("eins\n{}😀\nzwei {} Nadel\n", "a".repeat(32 * 1024 - 1 + pad), "b".repeat(100_000));
        for big_endian in [false, true] {
            let mut bytes = if big_endian { vec![0xFE, 0xFF] } else { vec![0xFF, 0xFE] };
            for unit in text.encode_utf16() {
                bytes.extend(if big_endian { unit.to_be_bytes() } else { unit.to_le_bytes() });
            }
            let file = dir.path().join("wide.txt");
            fs::write(&file, &bytes).unwrap();
            assert_eq!(find_in_file(&file, "nadel").unwrap().map(|(n, _)| n), Some(3));
            assert_eq!(find_in_file(&file, "a😀").unwrap().map(|(n, _)| n), Some(2), "pad {pad}");
        }
    }
}
