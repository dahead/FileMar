//! The parts of OpenSSH's `~/.ssh/config` an SFTP login uses: `HostName`, `User`, `Port`, `IdentityFile` and
//! `IdentitiesOnly` of the `Host` blocks matching the name the user typed (patterns with `*`, `?` and `!`). As in
//! `ssh`, the first value found for a key wins; `IdentityFile` adds up. `Match` blocks are skipped, `Include`
//! reads the named files (relative to `~/.ssh`, with `*` patterns not expanded).

use std::path::{Path, PathBuf};

/// The settings for one host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostConfig {
    pub host_name: Option<String>,
    pub user: Option<String>,
    pub port: Option<u16>,
    /// Key files, `~` expanded.
    pub identity_files: Vec<PathBuf>,
    /// Only the named key files (not the agent's other keys).
    pub identities_only: bool,
}

/// Reads `<ssh_dir>/config` for `host`; nothing when there is no file.
pub fn for_host(ssh_dir: &Path, home: &Path, host: &str) -> HostConfig {
    let mut config = HostConfig::default();
    let mut seen = Seen::default();
    read_file(&ssh_dir.join("config"), ssh_dir, home, host, &mut config, &mut seen, 0);
    config
}

#[derive(Default)]
struct Seen {
    identities_only: bool,
}

fn read_file(
    file: &Path,
    ssh_dir: &Path,
    home: &Path,
    host: &str,
    config: &mut HostConfig,
    seen: &mut Seen,
    depth: u8,
) {
    if depth > 8 {
        return;
    }
    let Ok(text) = std::fs::read_to_string(file) else { return };
    apply(&text, ssh_dir, home, host, config, seen, depth);
}

fn apply(text: &str, ssh_dir: &Path, home: &Path, host: &str, config: &mut HostConfig, seen: &mut Seen, depth: u8) {
    // Lines before the first `Host` apply to every host.
    let mut active = true;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = split_line(line);
        let value = value.trim_matches('"');
        match key.to_ascii_lowercase().as_str() {
            "host" => active = matches(host, value),
            "match" => active = false,
            _ if !active => {}
            "include" => {
                for name in value.split_whitespace() {
                    let path = expand(name, home);
                    let path = if path.is_absolute() { path } else { ssh_dir.join(path) };
                    read_file(&path, ssh_dir, home, host, config, seen, depth + 1);
                }
            }
            "hostname" if config.host_name.is_none() => config.host_name = Some(value.replace("%h", host)),
            "user" if config.user.is_none() => config.user = Some(value.to_owned()),
            "port" if config.port.is_none() => config.port = value.parse().ok(),
            "identityfile" => config.identity_files.push(expand(value, home)),
            "identitiesonly" if !seen.identities_only => {
                seen.identities_only = true;
                config.identities_only = value.eq_ignore_ascii_case("yes");
            }
            _ => {}
        }
    }
}

/// `Key value`, `Key=value` or `Key = value`.
fn split_line(line: &str) -> (&str, &str) {
    let end = line.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(line.len());
    let rest = line[end..].trim_start();
    let rest = rest.strip_prefix('=').unwrap_or(rest).trim();
    (&line[..end], rest)
}

/// Whether `host` matches the pattern list of a `Host` line: some pattern matches and no negated one does.
fn matches(host: &str, patterns: &str) -> bool {
    let mut any = false;
    for pattern in patterns.split_whitespace() {
        if let Some(negated) = pattern.strip_prefix('!') {
            if glob(negated, host) {
                return false;
            }
        } else if glob(pattern, host) {
            any = true;
        }
    }
    any
}

/// `*` and `?` wildcards, ASCII case-insensitive.
fn glob(pattern: &str, text: &str) -> bool {
    let (p, t) = (pattern.as_bytes(), text.as_bytes());
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi].eq_ignore_ascii_case(&t[ti])) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&b| b == b'*')
}

/// `~/x` → `<home>/x`.
fn expand(path: &str, home: &Path) -> PathBuf {
    match path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        Some(rest) => home.join(rest),
        None => PathBuf::from(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str, host: &str) -> HostConfig {
        let mut config = HostConfig::default();
        apply(text, Path::new("/h/.ssh"), Path::new("/h"), host, &mut config, &mut Seen::default(), 0);
        config
    }

    const CONFIG: &str = "
IdentityFile ~/.ssh/global
Host nas backup-*
    HostName 10.0.0.5
    User admin
    Port=2222
    IdentityFile ~/.ssh/nas_key
    IdentitiesOnly yes
Host !backup-old *
    User fallback
Match host x
    User never
";

    #[test]
    fn the_first_value_wins_and_keys_add_up() {
        let c = parse(CONFIG, "nas");
        assert_eq!(c.host_name.as_deref(), Some("10.0.0.5"));
        assert_eq!((c.user.as_deref(), c.port, c.identities_only), (Some("admin"), Some(2222), true));
        assert_eq!(c.identity_files, [PathBuf::from("/h/.ssh/global"), PathBuf::from("/h/.ssh/nas_key")]);
    }

    #[test]
    fn patterns_and_negation() {
        assert_eq!(parse(CONFIG, "backup-1").user.as_deref(), Some("admin"));
        assert_eq!(parse(CONFIG, "other").user.as_deref(), Some("fallback"));
        let old = parse(CONFIG, "backup-old");
        assert_eq!(old.user.as_deref(), Some("admin"));
        assert!(glob("*.example.com", "a.EXAMPLE.com"));
        assert!(!glob("a?c", "abbc"));
        assert!(!matches("x", "!x *"));
    }
}
