//! Shells: what the platform layer detects ([`ShellInfo`]), the user's own shells from the settings
//! ([`CustomShell`]) and the command that changes a shell's folder (used when the shell follows the tab's folder).

use crate::copy_path::PathStyle;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Id prefix of the user's own shells (settings and session): `custom:` and the shell's name.
pub const CUSTOM_ID: &str = "custom:";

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

/// A shell the user added (Settings › Shell): any program with its arguments, e.g. `nu`, `ssh server`,
/// `wsl -d Debian`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomShell {
    pub name: String,
    /// A full path or a program on the `PATH`.
    pub program: String,
    pub arguments: String,
}

impl CustomShell {
    /// The shell to start (its name falls back to the program's); `None` without a program.
    pub fn info(&self, style: PathStyle) -> Option<ShellInfo> {
        let program = self.program.trim();
        if program.is_empty() {
            return None;
        }
        let name = match self.name.trim() {
            "" => Path::new(program).file_stem().map_or(program, |s| s.to_str().unwrap_or(program)),
            name => name,
        };
        Some(ShellInfo {
            id: format!("{CUSTOM_ID}{name}"),
            name: name.to_owned(),
            program: PathBuf::from(program),
            args: crate::custom_commands::split_args(&self.arguments, style),
            family: family_of(program),
        })
    }
}

/// How filemar talks to a shell, from its program's name (`/usr/bin/fish`, `pwsh.exe`); `Other` when unknown.
pub fn family_of(program: &str) -> ShellFamily {
    let stem = Path::new(program).file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
    match stem.as_str() {
        "fish" => ShellFamily::Fish,
        "sh" | "bash" | "zsh" | "dash" | "ksh" | "mksh" | "oksh" | "yash" | "ash" | "busybox" => ShellFamily::Posix,
        "pwsh" | "powershell" => ShellFamily::PowerShell,
        "cmd" => ShellFamily::Cmd,
        _ => ShellFamily::Other,
    }
}

/// The detected shells followed by the user's own ones (those without a program are left out).
pub fn with_custom(detected: &[ShellInfo], custom: &[CustomShell], style: PathStyle) -> Vec<ShellInfo> {
    let mut all = Vec::with_capacity(detected.len() + custom.len());
    all.extend_from_slice(detected);
    all.extend(custom.iter().filter_map(|c| c.info(style)));
    all
}

/// The input that makes a shell of `family` change to `path` (ending with Enter), or `None` for shells filemar
/// does not drive and for paths that cannot be typed safely. The path is a name from the disk – from an archive, a
/// download, a share – and must never be able to end the quoted string and run something:
/// - a control character is acted on by the terminal's line editor before the shell sees the line (Ctrl+C drops
///   the line typed so far, the rest runs as its own command): such a path is refused;
/// - every character that ends the string is escaped the way that shell wants it;
/// - cmd expands `%VAR%` (and `!VAR!` where delayed expansion is on) even inside quotes and has no escape there: a
///   path with `%` or `!` would lead elsewhere (a folder named `%TEMP%`), so cmd gets no command for it.
///
/// The command starts with the keys that empty the input line ([`clear_line`]): text the user typed but did not run
/// must never become part of it (`rm -r ` followed by ` cd -- '…'` would delete the folder).
pub fn cd_command(family: ShellFamily, path: &str) -> Option<String> {
    if path.chars().any(char::is_control) {
        return None;
    }
    let clear = clear_line(family);
    Some(match family {
        // The leading space keeps the command out of the history where the shell is set up for it.
        ShellFamily::Posix => format!("{clear} cd -- '{}'\r", path.replace('\'', r"'\''")),
        // fish: inside '…' a backslash escapes a quote or a backslash, so `\'` would not end the string there.
        ShellFamily::Fish => format!("{clear} cd -- '{}'\r", path.replace('\\', r"\\").replace('\'', r"\'")),
        ShellFamily::PowerShell => format!("{clear}Set-Location -LiteralPath '{}'\r", powershell_quoted(path)),
        ShellFamily::Cmd if !path.contains(['"', '%', '!']) => format!("{clear}cd /d \"{path}\"\r"),
        ShellFamily::Cmd | ShellFamily::Other => return None,
    })
}

/// The keys that empty the input line of a shell at its prompt:
/// - readline (bash), zle (zsh), fish: Ctrl+E goes to the end of the line, Ctrl+U deletes everything before it;
/// - PSReadLine (in its default Windows edit mode) and cmd's line editor: Escape clears the line.
pub fn clear_line(family: ShellFamily) -> &'static str {
    match family {
        ShellFamily::Posix | ShellFamily::Fish => "\u{5}\u{15}",
        ShellFamily::PowerShell | ShellFamily::Cmd => "\u{1b}",
        ShellFamily::Other => "",
    }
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
    use super::{CustomShell, PathStyle, ShellFamily, cd_command};

    #[test]
    fn a_custom_shell_gets_its_arguments_and_family() {
        let custom = CustomShell { name: "".into(), program: "/usr/bin/fish".into(), arguments: "-l \"a b\"".into() };
        let info = custom.info(PathStyle::Unix).unwrap();
        assert_eq!(
            (info.id.as_str(), info.name.as_str(), info.args, info.family),
            ("custom:fish", "fish", vec!["-l".to_owned(), "a b".to_owned()], ShellFamily::Fish)
        );
    }

    #[test]
    fn a_custom_shell_without_program_is_left_out() {
        let custom = CustomShell { name: "x".into(), program: " ".into(), arguments: String::new() };
        assert!(super::with_custom(&[], &[custom], PathStyle::Unix).is_empty());
    }

    const DRIVEN: [ShellFamily; 4] = [ShellFamily::Posix, ShellFamily::Fish, ShellFamily::PowerShell, ShellFamily::Cmd];

    #[test]
    fn plain_paths_are_quoted() {
        assert_eq!(cd_command(ShellFamily::Posix, "/a b/c").as_deref(), Some("\u{5}\u{15} cd -- '/a b/c'\r"));
        assert_eq!(cd_command(ShellFamily::Fish, "/a b/c").as_deref(), Some("\u{5}\u{15} cd -- '/a b/c'\r"));
        let windows = r"C:\a b";
        assert_eq!(
            cd_command(ShellFamily::PowerShell, windows).as_deref(),
            Some("\u{1b}Set-Location -LiteralPath 'C:\\a b'\r")
        );
        assert_eq!(cd_command(ShellFamily::Cmd, windows).as_deref(), Some("\u{1b}cd /d \"C:\\a b\"\r"));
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

    /// Text typed at the prompt but not run must not become part of the command (`rm -r ` + `cd -- '…'`).
    #[test]
    fn the_input_line_is_cleared_first() {
        for family in DRIVEN {
            let clear = super::clear_line(family);
            assert!(!clear.is_empty() && cd_command(family, "/a").unwrap().starts_with(clear), "{family:?}");
        }
    }

    #[test]
    fn quotes_cannot_end_the_string() {
        assert_eq!(cd_command(ShellFamily::Posix, "it's").as_deref(), Some("\u{5}\u{15} cd -- 'it'\\''s'\r"));
        // A backslash is nothing special for sh, bash and zsh …
        assert_eq!(cd_command(ShellFamily::Posix, r"a\").as_deref(), Some("\u{5}\u{15} cd -- 'a\\'\r"));
        // … but fish reads `\'` as a quote character: both are escaped with a backslash there.
        assert_eq!(
            cd_command(ShellFamily::Fish, r"a\'; touch p; echo '").as_deref(),
            Some("\u{5}\u{15} cd -- 'a\\\\\\'; touch p; echo \\''\r")
        );
        // PowerShell: the typographic quotes end a '…' string like the plain one.
        assert_eq!(
            cd_command(ShellFamily::PowerShell, "x\u{2019}; calc; \u{2018}").as_deref(),
            Some("\u{1b}Set-Location -LiteralPath 'x\u{2019}\u{2019}; calc; \u{2018}\u{2018}'\r")
        );
        assert_eq!(
            cd_command(ShellFamily::PowerShell, "a'b\u{201A}c\u{201B}").as_deref(),
            Some("\u{1b}Set-Location -LiteralPath 'a''b\u{201A}\u{201A}c\u{201B}\u{201B}'\r")
        );
        assert_eq!(cd_command(ShellFamily::Cmd, "a\" & calc \""), None);
        assert_eq!(cd_command(ShellFamily::Cmd, "C:\\%TEMP%"), None);
        assert_eq!(cd_command(ShellFamily::Cmd, "C:\\!x!"), None);
    }
}
