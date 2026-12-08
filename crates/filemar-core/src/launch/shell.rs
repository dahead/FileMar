//! Shells: what the platform layer detects ([`ShellInfo`]), the user's own shells from the settings
//! ([`CustomShell`]) and the command that changes a shell's folder (used when the shell follows the tab's folder).

use crate::program::{ArgTemplate, Program, ProgramCall, WorkingDir};
use filemar_fs::path::LocalPath;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};

/// Which shell a terminal runs, as the settings and the session keep it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ShellId {
    /// A shell the platform layer found, by its stable name (`bash`, `pwsh`, `cmd` …); written as that name.
    Detected(String),
    /// One of the user's own shells, by its name; written as `custom:<name>`.
    Custom(String),
}

/// Text form of a user's own shell: this prefix and the shell's name.
const CUSTOM_PREFIX: &str = "custom:";

impl fmt::Display for ShellId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShellId::Detected(name) => f.write_str(name),
            ShellId::Custom(name) => write!(f, "{CUSTOM_PREFIX}{name}"),
        }
    }
}

impl ShellId {
    /// The id written as `text`; `None` for the empty text (no shell named).
    fn parse(text: &str) -> Option<ShellId> {
        match text.strip_prefix(CUSTOM_PREFIX) {
            Some(name) => Some(ShellId::Custom(name.to_owned())),
            None if text.is_empty() => None,
            None => Some(ShellId::Detected(text.to_owned())),
        }
    }
}

/// Serde form of an optional shell choice: the id's text, `""` for none (the platform's default shell).
pub mod shell_choice {
    use super::ShellId;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(id: &Option<ShellId>, serializer: S) -> Result<S::Ok, S::Error> {
        match id {
            Some(id) => serializer.collect_str(id),
            None => serializer.serialize_str(""),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<ShellId>, D::Error> {
        Ok(ShellId::parse(&String::deserialize(deserializer)?))
    }
}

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

impl ShellFamily {
    /// How filemar talks to a shell, from its program's name (`/usr/bin/fish`, `pwsh.exe`); `Other` when unknown.
    pub fn of_program(program: impl AsRef<Path>) -> ShellFamily {
        let stem = program.as_ref().file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
        match stem.as_str() {
            "fish" => ShellFamily::Fish,
            "sh" | "bash" | "zsh" | "dash" | "ksh" | "mksh" | "oksh" | "yash" | "ash" | "busybox" => ShellFamily::Posix,
            "pwsh" | "powershell" => ShellFamily::PowerShell,
            "cmd" => ShellFamily::Cmd,
            _ => ShellFamily::Other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellInfo {
    /// Saved in settings and session.
    pub id: ShellId,
    pub name: ShellName,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub family: ShellFamily,
}

/// What a shell is called: its own name (`bash`, `PowerShell 7`), or one the UI words in the user's language when
/// it is shown (shells are found before the app has set its language).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellName {
    Own(String),
    /// Windows' `cmd.exe`.
    CommandPrompt,
}

impl ShellName {
    /// The name to show.
    pub fn text(&self) -> &str {
        match self {
            ShellName::Own(name) => name,
            ShellName::CommandPrompt => filemar_i18n::t("terminal.command_prompt"),
        }
    }
}

impl fmt::Display for ShellName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text())
    }
}

filemar_fs::serial_type!(
    /// A shell the user added, while the app runs (not stored: made when the settings are read; the stored shell is
    /// known by its name, which the user edits).
    pub CustomShellId
);

/// A shell the user added (Settings › Shell): any program with its arguments, e.g. `nu`, `ssh server`,
/// `wsl -d Debian`. Its arguments name no items: placeholders in them are passed as written. Stored as its name,
/// program and arguments (see [`StoredShell`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredShell", into = "StoredShell")]
pub struct CustomShell {
    pub id: CustomShellId,
    pub name: String,
    /// A full path or a program on the `PATH`, and its arguments.
    pub call: ProgramCall,
}

impl Default for CustomShell {
    /// No program yet, with a new id.
    fn default() -> Self {
        Self { id: CustomShellId::new(), name: String::new(), call: ProgramCall::default() }
    }
}

impl CustomShell {
    /// The shell to start (its name falls back to the program's); `None` without a program.
    pub fn info(&self) -> Option<ShellInfo> {
        let program = self.call.program.as_ref()?.as_str();
        let name = match self.name.trim() {
            "" => Path::new(program).file_stem().map_or(program, |s| s.to_str().unwrap_or(program)),
            name => name,
        };
        Some(ShellInfo {
            id: ShellId::Custom(name.to_owned()),
            name: ShellName::Own(name.to_owned()),
            program: PathBuf::from(program),
            args: self.call.args.written(),
            family: ShellFamily::of_program(program),
        })
    }
}

/// A user's shell as `settings.toml` keeps it.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct StoredShell {
    name: String,
    #[serde(with = "crate::program::program_text")]
    program: Option<Program>,
    arguments: ArgTemplate,
}

impl Default for StoredShell {
    fn default() -> Self {
        CustomShell::default().into()
    }
}

impl From<StoredShell> for CustomShell {
    fn from(s: StoredShell) -> Self {
        let call = ProgramCall { program: s.program, args: s.arguments, working_dir: WorkingDir::Folder };
        CustomShell { id: CustomShellId::new(), name: s.name, call }
    }
}

impl From<CustomShell> for StoredShell {
    fn from(c: CustomShell) -> Self {
        StoredShell { name: c.name, program: c.call.program, arguments: c.call.args }
    }
}

/// The detected shells followed by the user's own ones (those without a program are left out).
pub fn with_custom(detected: &[ShellInfo], custom: &[CustomShell]) -> Vec<ShellInfo> {
    let mut all = Vec::with_capacity(detected.len() + custom.len());
    all.extend_from_slice(detected);
    all.extend(custom.iter().filter_map(CustomShell::info));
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
pub fn cd_command(family: ShellFamily, path: &LocalPath) -> Option<String> {
    let path = path.to_string_lossy();
    let path = path.as_ref();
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
pub(crate) fn clear_line(family: ShellFamily) -> &'static str {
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

/// The shell for `id` among `shells`, else (also without an id) the first one (the platform's default).
pub fn find<'a>(shells: &'a [ShellInfo], id: Option<&ShellId>) -> Option<&'a ShellInfo> {
    id.and_then(|id| shells.iter().find(|s| s.id == *id)).or_else(|| shells.first())
}
