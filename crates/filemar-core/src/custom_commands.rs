//! Custom commands (Settings → Custom commands): the user's own programs and scripts for the selection or the
//! current folder, e.g. "Open in VS Code" = `code {paths}`. Placeholders are filled per argument, so paths with
//! spaces never need quotes: `{paths}` alone becomes one argument per selected item.
//!
//! Placeholders: `{path}` first selected item (the folder if nothing is selected), `{paths}` all selected items,
//! `{name}`, `{nameNoExt}`, `{ext}` of `{path}`, `{folder}` the current folder. Environment variables are expanded
//! the platform's way (`%VAR%` on Windows, `$VAR` / `${VAR}` and a leading `~` elsewhere).

use crate::copy_path::PathStyle;
use filemar_fs::listing::{Ext, FileType};
use filemar_fs::path::{Item, NameParts};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Which items a command applies to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandTarget {
    #[default]
    FilesAndFolders,
    Files,
    Folders,
}

filemar_fs::serial_type!(
    /// A custom command while the app runs (not stored: made when the settings are read).
    pub CustomCommandId
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomCommand {
    #[serde(skip, default = "CustomCommandId::new")]
    pub id: CustomCommandId,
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
    /// A new command (with a new id) for the selected items.
    fn default() -> Self {
        Self {
            id: CustomCommandId::new(),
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

impl CustomCommand {
    /// The extensions the command is limited to (empty: all).
    fn extension_list(&self) -> Vec<Ext> {
        self.extensions.split([';', ',', ' ']).filter_map(Ext::parse).collect()
    }

    /// Whether the command applies to items of `types` (an empty selection means the current folder, a folder).
    pub fn applies_to(&self, types: &[FileType]) -> bool {
        if self.program.trim().is_empty() {
            return false;
        }
        if types.is_empty() {
            return self.target != CommandTarget::Files;
        }
        let exts = self.extension_list();
        types.iter().all(|ty| match (ty, self.target) {
            (FileType::Folder, CommandTarget::Files) | (FileType::File(_), CommandTarget::Folders) => false,
            (FileType::Folder, CommandTarget::FilesAndFolders | CommandTarget::Folders) => true,
            (FileType::File(ext), CommandTarget::FilesAndFolders | CommandTarget::Files) => {
                exts.is_empty() || ext.as_ref().is_some_and(|ext| exts.contains(ext))
            }
        })
    }

    /// The programs to start for `items` in `folder` (one per item with [`Self::per_item`]).
    pub fn launches(
        &self,
        items: &[Item],
        folder: &Path,
        style: PathStyle,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Vec<Launch> {
        let folder_item = [Item::folder(folder)];
        let items = if items.is_empty() { &folder_item[..] } else { items };
        let groups: Vec<&[Item]> = if self.per_item { items.chunks(1).collect() } else { vec![items] };
        let program = expand_env(self.program.trim(), style, env);
        let templates = split_args(&self.arguments, style);
        let folder_text = folder.to_string_lossy();
        groups
            .into_iter()
            .map(|group| {
                let mut args = Vec::new();
                for template in &templates {
                    let template = expand_env(template, style, env);
                    if template == "{paths}" {
                        args.extend(group.iter().map(|i| i.path.to_string_lossy().into_owned()));
                    } else {
                        args.push(fill(&template, group, &folder_item[0]));
                    }
                }
                let dir = self.working_dir.trim();
                let working_dir = if dir.is_empty() {
                    folder_text.to_string()
                } else {
                    fill(&expand_env(dir, style, env), group, &folder_item[0])
                };
                Launch { program: program.clone(), args, working_dir }
            })
            .collect()
    }
}

/// Replaces the placeholders in one argument; `folder` is the current folder.
fn fill(template: &str, items: &[Item], folder: &Item) -> String {
    let first = items.first().unwrap_or(folder);
    let path = first.path.to_string_lossy();
    let name = first.name();
    let NameParts { stem, ext } = first.name_shape().split(&name);
    let mut out = String::with_capacity(template.len() + path.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let Some(end) = tail.find('}') else { break };
        let key = &tail[1..end];
        match key {
            "path" => out.push_str(&path),
            "paths" => {
                let joined: Vec<_> = items.iter().map(|i| i.path.to_string_lossy()).collect();
                out.push_str(&joined.join(" "));
            }
            "name" => out.push_str(&name),
            "nameNoExt" => out.push_str(stem),
            "ext" => out.push_str(ext),
            "folder" => out.push_str(&folder.path.to_string_lossy()),
            _ => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Splits an argument line into arguments: whitespace separates, double quotes (and on Unix single quotes)
/// group; the quotes themselves are removed.
pub(crate) fn split_args(line: &str, style: PathStyle) -> Vec<String> {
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
