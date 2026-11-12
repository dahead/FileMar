//! "Select duplicates …": which copies of every group get selected – all but the one to keep – so that Delete
//! removes the rest. Pure, the dialog and the selection call are in `lib.rs`.

use crate::scan::Group;
use std::path::Path;

/// Which file of a group stays unselected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Oldest,
    Newest,
    /// The shortest path (fewest characters).
    ShortestPath,
    /// The files inside the scanned folder with this index stay; groups without one are left alone.
    InRoot(usize),
}

/// The rules offered, in the dialog's order: the fixed three, then one per scanned folder when there are several.
pub fn rules(roots: usize) -> Vec<Keep> {
    let mut out = vec![Keep::Oldest, Keep::Newest, Keep::ShortestPath];
    if roots > 1 {
        out.extend((0..roots).map(Keep::InRoot));
    }
    out
}

/// The files to select under `rule`.
pub fn pick<'a>(groups: &'a [Group], roots: &[String], rule: Keep) -> Vec<&'a str> {
    let mut out: Vec<&str> = Vec::new();
    // Only what can be reached now: a file that is away is no copy to delete, and none to rely on as the one
    // that stays.
    for group in groups.iter().filter(|g| g.listed()) {
        let files: Vec<&crate::scan::Found> = group.present().collect();
        let keep = match rule {
            Keep::Oldest => files.iter().enumerate().min_by_key(|(_, f)| (f.modified, &f.path)).map(|(i, _)| i),
            Keep::Newest => {
                files.iter().enumerate().min_by_key(|(_, f)| (std::cmp::Reverse(f.modified), &f.path)).map(|(i, _)| i)
            }
            Keep::ShortestPath => {
                files.iter().enumerate().min_by_key(|(_, f)| (f.path.chars().count(), &f.path)).map(|(i, _)| i)
            }
            Keep::InRoot(r) => {
                let Some(root) = roots.get(r).map(Path::new) else { continue };
                let inside = |p: &str| Path::new(p).starts_with(root);
                if files.iter().any(|f| inside(&f.path)) {
                    out.extend(files.iter().filter(|f| !inside(&f.path)).map(|f| f.path.as_str()));
                }
                continue;
            }
        };
        out.extend(files.iter().enumerate().filter(|&(i, _)| Some(i) != keep).map(|(_, f)| f.path.as_str()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::Found;

    fn group(files: &[(&str, i64)]) -> Group {
        Group {
            size: 1,
            files: files.iter().map(|&(p, m)| Found { path: p.into(), modified: m, away: false }).collect(),
        }
    }

    #[test]
    fn every_rule_leaves_one_copy_or_the_folder_to_keep() {
        let groups =
            [group(&[("/b/one", 5), ("/a/long/one", 1), ("/a/x", 9)]), group(&[("/b/two", 3), ("/b/deeper/two", 3)])];
        assert_eq!(pick(&groups, &[], Keep::Oldest), ["/b/one", "/a/x", "/b/two"], "ties: the first path stays");
        assert_eq!(pick(&groups, &[], Keep::Newest), ["/b/one", "/a/long/one", "/b/two"]);
        assert_eq!(pick(&groups, &[], Keep::ShortestPath), ["/b/one", "/a/long/one", "/b/deeper/two"]);
        let roots = ["/a".to_owned(), "/b".to_owned()];
        assert_eq!(pick(&groups, &roots, Keep::InRoot(0)), ["/b/one"], "the second group has nothing in /a");
        assert_eq!(pick(&groups, &roots, Keep::InRoot(1)), ["/a/long/one", "/a/x"]);
        assert!(pick(&groups, &roots, Keep::InRoot(5)).is_empty());
        assert_eq!(rules(1).len(), 3);
        assert_eq!(rules(2)[3..], [Keep::InRoot(0), Keep::InRoot(1)]);
    }
}
