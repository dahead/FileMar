//! Files that belong together, shown as one stack: the same name with different extensions (`photo.raw`,
//! `photo.jpg`, `photo.xmp`; a video with its subtitles `film.mkv`, `film.en.srt`) and versions of one name
//! (`report_v1.odt`, `report_final.odt`, `report_final2.odt`, `offer (1).pdf`, `plan - Copy.txt`). Two files
//! belong together when their [`key`]s are equal: the name in lower case without its extension (and a short inner
//! one such as a language code) and without version marks at its end. Numbers alone are no version mark, so a
//! series such as `IMG_0001.jpg`, `IMG_0002.jpg` stays apart.

use crate::path::FOREIGN_COPY_WORDS;

/// Words that mark a version when they end a name (optionally followed by a number), besides the words other
/// programs use to name copies.
const MARKS: [&str; 9] = ["final", "draft", "old", "new", "backup", "bak", "orig", "edit", "edited"];
/// Characters that separate a version mark from the name.
const SEPARATORS: [char; 4] = [' ', '_', '-', '.'];

/// The stack key of file name `name`, written into `out` (cleared first).
pub fn key(name: &str, out: &mut String) {
    out.clear();
    out.extend(name.chars().flat_map(char::to_lowercase));
    if out.starts_with('.') {
        return;
    }
    strip_extension(out, usize::MAX);
    strip_extension(out, 4);
    for _ in 0..3 {
        if !strip_mark(out) {
            break;
        }
    }
}

/// Removes the last extension of `s` when it is at most `longest` characters (letters or digits) and a name stays.
fn strip_extension(s: &mut String, longest: usize) {
    let Some(dot) = s.rfind('.') else { return };
    let ext = &s[dot + 1..];
    if dot > 0 && !ext.is_empty() && ext.chars().count() <= longest && ext.chars().all(char::is_alphanumeric) {
        s.truncate(dot);
    }
}

/// Removes one version mark from the end of `s`: a counter in parentheses, or a separator followed by a version
/// or a mark word; returns whether it did.
fn strip_mark(s: &mut String) -> bool {
    let trimmed = s.trim_end().len();
    s.truncate(trimmed);
    if s.ends_with(')')
        && let Some(open) = s.rfind('(')
        && open > 0
        && s[open + 1..s.len() - 1].chars().all(|c| c.is_ascii_digit())
    {
        s.truncate(open);
        let kept = s.trim_end().len();
        s.truncate(kept);
        return true;
    }
    let Some(sep) = s.rfind(SEPARATORS) else { return false };
    let token = &s[sep + 1..];
    if sep == 0 || !is_mark(token) {
        return false;
    }
    s.truncate(sep);
    let kept = s.trim_end_matches(SEPARATORS).len();
    s.truncate(kept);
    !s.is_empty()
}

/// Whether `token` is a version (`v2`, `ver2`, `rev4`) or a mark word with an optional number (`final2`).
fn is_mark(token: &str) -> bool {
    let numbered = |prefix: &str| {
        token.strip_prefix(prefix).is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
    };
    if numbered("v") || numbered("ver") || numbered("rev") {
        return true;
    }
    let word = token.trim_end_matches(|c: char| c.is_ascii_digit());
    MARKS.contains(&word) || FOREIGN_COPY_WORDS.contains(&word)
}

/// Names that belong together: their positions in the names given to [`stacks`], in that order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack {
    pub members: Vec<usize>,
}

/// The stacks of `names`, in the order of their first members; a name that stands alone is in none.
pub fn stacks<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<Stack> {
    let mut of_key: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut k = String::new();
    let mut all: Vec<Stack> = Vec::new();
    for (i, name) in names.into_iter().enumerate() {
        key(name, &mut k);
        match of_key.get(k.as_str()) {
            Some(&s) => all[s].members.push(i),
            None => {
                of_key.insert(k.clone(), all.len());
                all.push(Stack { members: vec![i] });
            }
        }
    }
    all.retain(|s| s.members.len() > 1);
    all
}
