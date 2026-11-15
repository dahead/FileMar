//! Custom commands (Settings → Custom commands): the user's own programs and scripts for the selection or the
//! current folder, e.g. "Open in VS Code" = `code {paths}`. Placeholders are filled per argument, so paths with
//! spaces never need quotes: `{paths}` alone becomes one argument per selected item.
//!
//! Placeholders: `{path}` first selected item (the folder if nothing is selected), `{paths}` all selected items,
//! `{name}`, `{nameNoExt}`, `{ext}` of `{path}`, `{folder}` the current folder. Environment variables are expanded
//! the platform's way (`%VAR%` on Windows, `$VAR` / `${VAR}` and a leading `~` elsewhere).

use crate::copy_path::PathStyle;
use serde::{Deserialize, Serialize};

/// Which items a command applies to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandTarget {
    #[default]
    FilesAndFolders,
    Files,
    Folders,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomCommand {
    pub name: String,
    /// A full path, a program on the `PATH`, or a document / URL to open.
    pub program: String,
    pub arguments: String,
    /// Empty: the current folder.
    pub working_dir: String,
    pub target: CommandTarget,
    /// Only for these extensions (`.ps1; .psm1` or `jpg png`), empty = all. Folders are not affected.
    pub extensions: String,
    pub in_context_menu: bool,
    /// Shown as a button in the command bar.
    pub on_toolbar: bool,
    pub run_as_admin: bool,
    /// Start the program once per selected item instead of once for the whole selection.
    pub per_item: bool,
}

impl Default for CustomCommand {
    fn default() -> Self {
        Self {
            name: String::new(),
            program: String::new(),
            arguments: "{paths}".into(),
            working_dir: String::new(),
            target: CommandTarget::FilesAndFolders,
            extensions: String::new(),
            in_context_menu: true,
            on_toolbar: false,
            run_as_admin: false,
            per_item: false,
        }
    }
}

/// One program start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub program: String,
    pub args: Vec<String>,
    pub working_dir: String,
}

/// Item of the selection: path and whether it is a folder.
pub type Target<'a> = (&'a str, bool);

impl CustomCommand {
    fn extension_list(&self) -> impl Iterator<Item = String> + '_ {
        self.extensions
            .split([';', ',', ' '])
            .filter(|e| !e.is_empty())
            .map(|e| e.trim_start_matches('.').to_lowercase())
    }

    /// Whether the command applies to `items` (an empty selection means the current folder, a folder).
    pub fn applies_to(&self, items: &[Target], style: PathStyle) -> bool {
        if self.program.trim().is_empty() {
            return false;
        }
        let exts: Vec<String> = self.extension_list().collect();
        let check = |&(path, dir): &Target| match (dir, self.target) {
            (true, CommandTarget::Files) | (false, CommandTarget::Folders) => false,
            (true, _) => true,
            (false, _) => {
                // Compared lowercased character by character: no string per item.
                let ext = extension(path, style);
                exts.is_empty() || exts.iter().any(|e| ext.chars().flat_map(char::to_lowercase).eq(e.chars()))
            }
        };
        if items.is_empty() {
            return self.target != CommandTarget::Files;
        }
        items.iter().all(check)
    }

    /// The programs to start for `items` in `folder` (one per item with [`Self::per_item`]).
    pub fn launches(
        &self,
        items: &[Target],
        folder: &str,
        style: PathStyle,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Vec<Launch> {
        let folder_item = [(folder, true)];
        let items = if items.is_empty() { &folder_item[..] } else { items };
        let groups: Vec<&[Target]> = if self.per_item { items.chunks(1).collect() } else { vec![items] };
        let program = expand_env(self.program.trim(), style, env);
        let templates = split_args(&self.arguments, style);
        groups
            .into_iter()
            .map(|group| {
                let mut args = Vec::new();
                for template in &templates {
                    let template = expand_env(template, style, env);
                    if template == "{paths}" {
                        args.extend(group.iter().map(|(p, _)| (*p).to_owned()));
                    } else {
                        args.push(fill(&template, group, folder, style));
                    }
                }
                let dir = self.working_dir.trim();
                let working_dir = if dir.is_empty() {
                    folder.to_owned()
                } else {
                    fill(&expand_env(dir, style, env), group, folder, style)
                };
                Launch { program: program.clone(), args, working_dir }
            })
            .collect()
    }
}

fn name(path: &str, style: PathStyle) -> &str {
    let sep = |c: char| c == '/' || (style == PathStyle::Windows && c == '\\');
    let t = path.trim_end_matches(sep);
    match t.rfind(sep) {
        Some(i) => &t[i + 1..],
        None => t,
    }
}

fn extension(path: &str, style: PathStyle) -> &str {
    let n = name(path, style);
    match n.rfind('.') {
        Some(i) if i > 0 => &n[i + 1..],
        _ => "",
    }
}

/// Replaces the placeholders in one argument.
fn fill(template: &str, items: &[Target], folder: &str, style: PathStyle) -> String {
    let (first, dir) = items.first().copied().unwrap_or((folder, true));
    let file_name = name(first, style);
    let ext = if dir { "" } else { extension(first, style) };
    let stem = if ext.is_empty() { file_name } else { &file_name[..file_name.len() - ext.len() - 1] };
    let mut out = String::with_capacity(template.len() + first.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let Some(end) = tail.find('}') else { break };
        let key = &tail[1..end];
        let mut value = |v: &str| out.push_str(v);
        match key {
            "path" => value(first),
            "paths" => {
                let joined: Vec<&str> = items.iter().map(|(p, _)| *p).collect();
                value(&joined.join(" "));
            }
            "name" => value(file_name),
            "nameNoExt" => value(stem),
            "ext" => value(if ext.is_empty() { "" } else { &first[first.len() - ext.len() - 1..] }),
            "folder" => value(folder),
            _ => value(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Splits an argument line into arguments: whitespace separates, double quotes (and on Unix single quotes)
/// group; the quotes themselves are removed.
pub fn split_args(line: &str, style: PathStyle) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in line.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => current.push(c),
            None if c == '"' || (c == '\'' && style == PathStyle::Unix) => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started || !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            None => current.push(c),
        }
    }
    if started || !current.is_empty() {
        args.push(current);
    }
    args
}

/// Expands environment variables the platform's way; unknown variables stay as written.
fn expand_env(text: &str, style: PathStyle, env: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    match style {
        PathStyle::Windows => {
            let mut rest = text;
            while let Some(start) = rest.find('%') {
                out.push_str(&rest[..start]);
                let tail = &rest[start + 1..];
                match tail.find('%').map(|end| (&tail[..end], end)) {
                    Some((var, end)) if !var.is_empty() && env(var).is_some() => {
                        out.push_str(&env(var).unwrap_or_default());
                        rest = &tail[end + 1..];
                    }
                    _ => {
                        out.push('%');
                        rest = tail;
                    }
                }
            }
            out.push_str(rest);
        }
        PathStyle::Unix => {
            let text = match text.strip_prefix('~') {
                Some(rest) if rest.is_empty() || rest.starts_with('/') => match env("HOME") {
                    Some(home) => {
                        out.push_str(&home);
                        rest
                    }
                    None => text,
                },
                _ => text,
            };
            let mut i = 0;
            while let Some(c) = text[i..].chars().next() {
                if c != '$' {
                    out.push(c);
                    i += c.len_utf8();
                    continue;
                }
                let braced = text[i + 1..].starts_with('{');
                let start = i + 1 + braced as usize;
                let len = text[start..]
                    .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
                    .unwrap_or(text.len() - start);
                let var = &text[start..start + len];
                let closed = !braced || text[start + len..].starts_with('}');
                match env(var).filter(|_| !var.is_empty() && closed) {
                    Some(value) => {
                        out.push_str(&value);
                        i = start + len + braced as usize;
                    }
                    None => {
                        out.push('$');
                        i += 1;
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use PathStyle::*;

    fn env(var: &str) -> Option<String> {
        match var {
            "HOME" => Some("/home/u".into()),
            "EDITOR" => Some("vim".into()),
            "ProgramFiles" => Some("C:\\Program Files".into()),
            _ => None,
        }
    }

    fn cmd(program: &str, arguments: &str) -> CustomCommand {
        CustomCommand { name: "x".into(), program: program.into(), arguments: arguments.into(), ..Default::default() }
    }

    #[test]
    fn paths_alone_become_one_argument_each() {
        let l = cmd("code", "-n {paths}").launches(&[("/a b", false), ("/c", false)], "/", Unix, &env);
        assert_eq!(l[0].args, ["-n", "/a b", "/c"]);
        assert_eq!(l[0].working_dir, "/");
    }

    #[test]
    fn per_item_starts_once_per_item() {
        let mut c = cmd("convert", "{path} {nameNoExt}.png");
        c.per_item = true;
        let l = c.launches(&[("/x/a.jpg", false), ("/x/b.tar.gz", false)], "/x", Unix, &env);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].args, ["/x/a.jpg", "a.png"]);
        assert_eq!(l[1].args, ["/x/b.tar.gz", "b.tar.png"]);
    }

    #[test]
    fn empty_selection_uses_the_folder() {
        let l = cmd("tool", "\"{folder}\" {name} {ext}").launches(&[], "C:\\work dir", Windows, &env);
        assert_eq!(l[0].args, ["C:\\work dir", "work dir", ""]);
    }

    #[test]
    fn environment_variables_expand_per_platform() {
        let l = cmd("$EDITOR", "~/notes ${HOME}/x $NOPE").launches(&[], "/", Unix, &env);
        assert_eq!(l[0].program, "vim");
        assert_eq!(l[0].args, ["/home/u/notes", "/home/u/x", "$NOPE"]);
        let w = cmd("%ProgramFiles%\\app.exe", "%NOPE% 100%").launches(&[], "C:\\", Windows, &env);
        assert_eq!(w[0].program, "C:\\Program Files\\app.exe");
        assert_eq!(w[0].args, ["%NOPE%", "100%"]);
    }

    #[test]
    fn quotes_group_and_are_removed() {
        assert_eq!(split_args(r#"a "b c" 'd e' """#, Unix), ["a", "b c", "d e", ""]);
        assert_eq!(split_args("it's", Windows), ["it's"]);
    }

    #[test]
    fn applies_to_checks_target_and_extensions() {
        let mut c = cmd("pwsh", "{path}");
        c.target = CommandTarget::Files;
        c.extensions = ".ps1; PSM1".into();
        assert!(c.applies_to(&[("C:\\a.PS1", false), ("C:\\b.psm1", false)], Windows));
        assert!(!c.applies_to(&[("C:\\a.txt", false)], Windows));
        assert!(!c.applies_to(&[("C:\\dir", true)], Windows));
        assert!(!c.applies_to(&[], Windows), "the folder is not a file");
        assert!(!cmd(" ", "").applies_to(&[("/a", false)], Unix), "no program");
    }
}
