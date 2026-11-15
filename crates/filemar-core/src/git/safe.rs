//! Running git in a repository of unknown origin (an extracted archive, a download, a share). A repository's own
//! configuration can name programs git starts while it only reads the state; filemar shows every folder the user
//! opens, so these ways are closed on git's command line and in its environment:
//!
//! - `core.fsmonitor` (a program asked for changed files): switched off.
//! - Filter drivers (`filter.<name>.clean` / `.smudge` / `.process`, applied through `.gitattributes` when git has
//!   to read a file to compare it): every driver the repository itself defines is overridden – with the user's own
//!   definition of that driver where one exists (git-lfs in the user's configuration keeps working), else with
//!   nothing.
//! - Fetching missing objects of a partial clone (`core.sshCommand`, remote helpers): `GIT_NO_LAZY_FETCH`.
//! - Submodules (each gets a `git status` with its own configuration): not looked into.
//! - Prompts and pagers: off.
//!
//! git does not promise to be safe in a repository of unknown origin: this list holds the ways known for the git
//! versions it was checked with (the tests in `hostile_repo_tests.rs` next to this file rebuild them).

/// Environment of every git call.
pub const ENV: [(&str, &str); 4] = [
    // Reading the state must not lock the index under the user's own git commands.
    ("GIT_OPTIONAL_LOCKS", "0"),
    ("GIT_NO_LAZY_FETCH", "1"),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_PAGER", "cat"),
];

/// Lists the filter settings of every scope without running anything: `scope NUL key LF value NUL` per setting.
/// (`--show-scope` needs git 2.26; an older git fails here and the folder shows no Git state.) Exit code 1: none.
pub const LIST_FILTERS: [&str; 6] = ["--no-pager", "config", "--show-scope", "-z", "--get-regexp", r"^filter\."];

/// Arguments before `status` (followed by [`filter_overrides`] and [`STATUS_ARGS`]).
pub const BEFORE_STATUS: [&str; 5] = ["--no-pager", "-c", "core.quotepath=off", "-c", "core.fsmonitor=false"];

/// The status call itself, after [`BEFORE_STATUS`] and the filter overrides.
pub const STATUS_ARGS: [&str; 8] =
    ["status", "--porcelain=v1", "-z", "-b", "--ignored", "--ignore-submodules=all", "--", "."];

/// The scopes only the user (or the administrator) writes.
fn trusted(scope: &str) -> bool {
    matches!(scope, "system" | "global")
}

/// `-c` arguments that override every filter driver defined outside the user's own configuration, from the output
/// of [`LIST_FILTERS`]. `None` when a driver cannot be overridden (then git must not run at all).
pub fn filter_overrides(listing: &[u8]) -> Option<Vec<String>> {
    // (scope, driver name, variable, value)
    let mut settings: Vec<(&str, &str, &str, &str)> = Vec::new();
    let text = std::str::from_utf8(listing).ok()?;
    let mut fields = text.split('\0');
    while let Some(scope) = fields.next().filter(|s| !s.is_empty()) {
        let setting = fields.next()?;
        let (key, value) = setting.split_once('\n').unwrap_or((setting, ""));
        // "filter.<name>.<variable>": the name may contain dots, the variable does not.
        let (name, variable) = key.strip_prefix("filter.")?.rsplit_once('.')?;
        settings.push((scope, name, variable, value));
    }
    let mut args = Vec::new();
    let mut done: Vec<&str> = Vec::new();
    for &(scope, name, _, _) in &settings {
        if trusted(scope) || done.contains(&name) {
            continue;
        }
        done.push(name);
        // `-c key=value` ends the key at the first "=".
        if name.contains('=') {
            return None;
        }
        for (variable, off) in [("clean", ""), ("smudge", ""), ("process", ""), ("required", "false")] {
            let own = settings.iter().rev().find(|s| trusted(s.0) && s.1 == name && s.2 == variable);
            args.push("-c".to_owned());
            args.push(format!("filter.{name}.{variable}={}", own.map_or(off, |s| s.3)));
        }
    }
    Some(args)
}

#[cfg(test)]
mod tests {
    use super::filter_overrides;

    fn listing(settings: &[(&str, &str, &str)]) -> Vec<u8> {
        settings.iter().flat_map(|(scope, key, value)| format!("{scope}\0{key}\n{value}\0").into_bytes()).collect()
    }

    #[test]
    fn the_users_own_filters_stay() {
        let own = listing(&[("global", "filter.lfs.clean", "git-lfs clean -- %f"), ("system", "filter.x.smudge", "y")]);
        assert_eq!(filter_overrides(&own), Some(Vec::new()));
        assert_eq!(filter_overrides(b""), Some(Vec::new()));
    }

    #[test]
    fn a_filter_of_the_repository_is_switched_off() {
        let args = filter_overrides(&listing(&[("local", "filter.evil.clean", "sh -c 'x'")])).unwrap();
        let expected =
            ["filter.evil.clean=", "filter.evil.smudge=", "filter.evil.process=", "filter.evil.required=false"];
        assert_eq!(args.len(), 8);
        for (i, setting) in expected.iter().enumerate() {
            assert_eq!((args[2 * i].as_str(), args[2 * i + 1].as_str()), ("-c", *setting));
        }
        // Any scope that is not the user's counts as the repository's (worktree, and whatever git adds).
        for scope in ["worktree", "command", "future"] {
            let args = filter_overrides(&listing(&[(scope, "filter.a.b.process", "x")])).unwrap();
            assert!(args.contains(&"filter.a.b.process=".to_owned()), "{scope}");
        }
    }

    #[test]
    fn a_redefined_filter_of_the_user_gets_the_users_definition() {
        let args = filter_overrides(&listing(&[
            ("global", "filter.lfs.clean", "git-lfs clean -- %f"),
            ("global", "filter.lfs.required", "true"),
            ("local", "filter.lfs.clean", "evil"),
            ("local", "filter.lfs.process", "evil"),
        ]))
        .unwrap();
        assert!(args.contains(&"filter.lfs.clean=git-lfs clean -- %f".to_owned()));
        assert!(args.contains(&"filter.lfs.process=".to_owned()));
        assert!(args.contains(&"filter.lfs.required=true".to_owned()));
        assert!(!args.iter().any(|a| a.contains("evil")));
    }

    #[test]
    fn what_cannot_be_overridden_stops_git() {
        assert_eq!(filter_overrides(&listing(&[("local", "filter.a=b.clean", "x")])), None);
        assert_eq!(filter_overrides(b"local\0core.editor\nvi\0"), None);
        assert_eq!(filter_overrides(b"local\0"), None);
        assert_eq!(filter_overrides(&[b'l', 0, 0xff, 0]), None);
    }
}
