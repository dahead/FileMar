//! Shells: what the platform layer detects ([`ShellInfo`]) and the command that changes a shell's folder
//! (used when the shell follows the tab's folder).

use std::path::PathBuf;

/// How a shell expects a `cd` command to be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellFamily {
    /// sh, bash, zsh, ksh …
    Posix,
    /// fish: a backslash escapes inside single quotes, unlike in the POSIX shells.
    Fish,
    /// PowerShell 7 and Windows PowerShell.
    PowerShell,
    /// Windows Command Prompt.
    Cmd,
    /// Shells filemar does not send commands to (e.g. WSL, where Windows paths do not apply).
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellInfo {
    /// Stable id saved in settings and session (`bash`, `pwsh`, `cmd` …).
    pub id: String,
    /// Display name (`bash`, `PowerShell 7`, `Command Prompt`).
    pub name: String,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub family: ShellFamily,
}

/// The input that makes a shell of `family` change to `path` (ending with Enter), or `None` for shells filemar
/// does not drive and for paths that cannot be typed safely. The path is a name from the disk – from an archive, a
/// download, a share – and must never be able to end the quoted string and run something:
/// - a control character is acted on by the terminal's line editor before the shell sees the line (Ctrl+C drops
///   the line typed so far, the rest runs as its own command): such a path is refused;
/// - every character that ends the string is escaped the way that shell wants it.
pub fn cd_command(family: ShellFamily, path: &str) -> Option<String> {
    if path.chars().any(char::is_control) {
        return None;
    }
    Some(match family {
        // The leading space keeps the command out of the history where the shell is set up for it.
        ShellFamily::Posix => format!(" cd -- '{}'\r", path.replace('\'', r"'\''")),
        // fish: inside '…' a backslash escapes a quote or a backslash, so `\'` would not end the string there.
        ShellFamily::Fish => format!(" cd -- '{}'\r", path.replace('\\', r"\\").replace('\'', r"\'")),
        ShellFamily::PowerShell => format!("Set-Location -LiteralPath '{}'\r", powershell_quoted(path)),
        ShellFamily::Cmd if !path.contains('"') => format!("cd /d \"{path}\"\r"),
        ShellFamily::Cmd | ShellFamily::Other => return None,
    })
}

/// `path` for a PowerShell `'…'` string: PowerShell takes the typographic single quotes for `'` as well, so each
/// of them ends the string unless it is doubled.
fn powershell_quoted(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 2);
    for c in path.chars() {
        out.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
    }
    out
}

/// The shell for `id` among `shells`, else the first one (the platform's default).
pub fn find<'a>(shells: &'a [ShellInfo], id: &str) -> Option<&'a ShellInfo> {
    shells.iter().find(|s| s.id == id).or_else(|| shells.first())
}

#[cfg(test)]
mod tests {
    use super::{ShellFamily, cd_command};

    const DRIVEN: [ShellFamily; 4] = [ShellFamily::Posix, ShellFamily::Fish, ShellFamily::PowerShell, ShellFamily::Cmd];

    #[test]
    fn plain_paths_are_quoted() {
        assert_eq!(cd_command(ShellFamily::Posix, "/a b/c").as_deref(), Some(" cd -- '/a b/c'\r"));
        assert_eq!(cd_command(ShellFamily::Fish, "/a b/c").as_deref(), Some(" cd -- '/a b/c'\r"));
        let windows = r"C:\a b";
        assert_eq!(
            cd_command(ShellFamily::PowerShell, windows).as_deref(),
            Some("Set-Location -LiteralPath 'C:\\a b'\r")
        );
        assert_eq!(cd_command(ShellFamily::Cmd, windows).as_deref(), Some("cd /d \"C:\\a b\"\r"));
        assert_eq!(cd_command(ShellFamily::Other, "/a"), None);
    }

    /// Ctrl+C (and any other control character) inside a name: the line editor would drop the `cd` typed so far
    /// and run the rest of the name as a command.
    #[test]
    fn control_characters_are_refused() {
        for bad in
            ["x\u{3} touch /tmp/pwned #", "a\nb", "a\rb", "a\tb", "a\u{1b}[Ab", "a\u{7f}b", "a\u{15}b", "a\u{9b}b"]
        {
            for family in DRIVEN {
                assert_eq!(cd_command(family, bad), None, "{family:?} {bad:?}");
            }
        }
    }

    #[test]
    fn quotes_cannot_end_the_string() {
        assert_eq!(cd_command(ShellFamily::Posix, "it's").as_deref(), Some(" cd -- 'it'\\''s'\r"));
        // A backslash is nothing special for sh, bash and zsh …
        assert_eq!(cd_command(ShellFamily::Posix, r"a\").as_deref(), Some(" cd -- 'a\\'\r"));
        // … but fish reads `\'` as a quote character: both are escaped with a backslash there.
        assert_eq!(
            cd_command(ShellFamily::Fish, r"a\'; touch p; echo '").as_deref(),
            Some(" cd -- 'a\\\\\\'; touch p; echo \\''\r")
        );
        // PowerShell: the typographic quotes end a '…' string like the plain one.
        assert_eq!(
            cd_command(ShellFamily::PowerShell, "x\u{2019}; calc; \u{2018}").as_deref(),
            Some("Set-Location -LiteralPath 'x\u{2019}\u{2019}; calc; \u{2018}\u{2018}'\r")
        );
        assert_eq!(
            cd_command(ShellFamily::PowerShell, "a'b\u{201A}c\u{201B}").as_deref(),
            Some("Set-Location -LiteralPath 'a''b\u{201A}\u{201A}c\u{201B}\u{201B}'\r")
        );
        assert_eq!(cd_command(ShellFamily::Cmd, "a\" & calc \""), None);
    }
}
