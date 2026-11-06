//! Desktop entries (`*.desktop`): applications for a MIME type ("Open with") and starting them with a file.
//! Sources: `mimeapps.list` (defaults, added and removed associations) and `applications/mimeinfo.cache`.

use super::mime::MimeDb;
use super::xdg;
use crate::AppInfo;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesktopEntry {
    pub name: String,
    pub exec: Option<String>,
    pub icon: Option<String>,
    pub hidden: bool,
}

impl DesktopEntry {
    pub fn load(path: &Path) -> Option<DesktopEntry> {
        Some(parse(&std::fs::read_to_string(path).ok()?, &xdg::languages()))
    }
}

/// Parses the `[Desktop Entry]` group, preferring `Name[<lang>]` over `Name`.
pub fn parse(text: &str, langs: &[String]) -> DesktopEntry {
    let mut entry = DesktopEntry::default();
    let mut in_group = false;
    let mut name_rank = usize::MAX;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| in_group) else { continue };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "Exec" => entry.exec = Some(value.to_owned()),
            "Icon" => entry.icon = Some(value.to_owned()).filter(|v| !v.is_empty()),
            "Hidden" | "NoDisplay" if value == "true" => entry.hidden = true,
            "Name" if name_rank == usize::MAX => {
                entry.name = value.to_owned();
                name_rank = langs.len();
            }
            _ => {
                let lang = key.strip_prefix("Name[").and_then(|k| k.strip_suffix(']'));
                if let Some(rank) = lang.and_then(|l| langs.iter().position(|want| want == l))
                    && rank < name_rank
                {
                    entry.name = value.to_owned();
                    name_rank = rank;
                }
            }
        }
    }
    entry
}

/// Entries of one group of a `mimeapps.list` / `mimeinfo.cache` file for `mime`.
pub fn list_entries(text: &str, group: &str, mime: &str) -> Vec<String> {
    let mut in_group = false;
    let mut result = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_group = line == group;
        } else if in_group
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == mime
        {
            result.extend(value.split(';').map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned));
        }
    }
    result
}

fn find_desktop_file(id: &str) -> Option<PathBuf> {
    xdg::data_dirs().into_iter().map(|d| d.join("applications").join(id)).find(|p| p.is_file())
}

/// Applications for `path`: the default first, then the other associations of its type and parent types.
pub fn apps_for(path: &Path) -> Vec<AppInfo> {
    let db = MimeDb::get();
    // The type and its parent types, breadth first.
    let mut types = vec![db.type_for_path(path).to_owned()];
    let mut next = 0;
    while next < types.len() && types.len() < 16 {
        let parents: Vec<String> = db.parents(&types[next]).into_iter().map(str::to_owned).collect();
        for parent in parents {
            if !types.contains(&parent) {
                types.push(parent);
            }
        }
        next += 1;
    }
    let mime_lists: Vec<String> = xdg::config_dirs()
        .into_iter()
        .chain(xdg::data_dirs().into_iter().map(|d| d.join("applications")))
        .filter_map(|d| std::fs::read_to_string(d.join("mimeapps.list")).ok())
        .collect();
    let caches: Vec<String> = xdg::data_dirs()
        .into_iter()
        .filter_map(|d| std::fs::read_to_string(d.join("applications/mimeinfo.cache")).ok())
        .collect();
    let mut ids: Vec<String> = Vec::new();
    let mut removed = HashSet::new();
    for mime in &types {
        for list in &mime_lists {
            ids.extend(list_entries(list, "[Default Applications]", mime));
            removed.extend(list_entries(list, "[Removed Associations]", mime));
        }
        for list in &mime_lists {
            ids.extend(list_entries(list, "[Added Associations]", mime));
        }
        for cache in &caches {
            ids.extend(list_entries(cache, "[MIME Cache]", mime));
        }
    }
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for id in ids {
        if removed.contains(&id) || !seen.insert(id.clone()) {
            continue;
        }
        let Some(entry) = find_desktop_file(&id).and_then(|p| DesktopEntry::load(&p)) else { continue };
        let (Some(exec), false) = (entry.exec, entry.hidden) else { continue };
        let is_default = apps.is_empty();
        apps.push(AppInfo { id, name: entry.name, exec, icon: entry.icon, is_default });
    }
    apps
}

/// Splits an `Exec` value into arguments (double quotes with `\"`, `\\`, `` \` ``, `\$` escapes).
pub fn split_exec(exec: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let (mut quoted, mut has_arg) = (false, false);
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                has_arg = true;
            }
            '\\' if quoted => current.extend(chars.next()),
            ' ' | '\t' if !quoted => {
                if has_arg {
                    args.push(std::mem::take(&mut current));
                    has_arg = false;
                }
            }
            _ => {
                current.push(c);
                has_arg = true;
            }
        }
    }
    if has_arg {
        args.push(current);
    }
    args
}

/// Command line for starting `app` with `file`: field codes expanded, the file appended if the entry has none.
pub fn command_line(app: &AppInfo, file: &Path) -> Vec<String> {
    let path = file.to_string_lossy().into_owned();
    let uri = xdg::file_uri(file);
    let mut used_file = false;
    let mut result = Vec::new();
    for arg in split_exec(&app.exec) {
        match arg.as_str() {
            "%f" | "%F" => {
                result.push(path.clone());
                used_file = true;
            }
            "%u" | "%U" => {
                result.push(uri.clone());
                used_file = true;
            }
            "%i" => {
                if let Some(icon) = &app.icon {
                    result.extend(["--icon".to_owned(), icon.clone()]);
                }
            }
            "%d" | "%D" | "%n" | "%N" | "%v" | "%m" | "%k" => {}
            _ => result.push(arg.replace("%c", &app.name).replace("%%", "%")),
        }
    }
    if !used_file {
        result.push(path);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_entry() {
        let text = "[Desktop Entry]\nName=Text Editor\nName[de]=Texteditor\nExec=gnome-text-editor %U\nIcon=org.gnome.TextEditor\n[Desktop Action new]\nName=New\nExec=other\n";
        let entry = parse(text, &["de_DE".into(), "de".into()]);
        assert_eq!(entry.name, "Texteditor");
        assert_eq!(entry.exec.as_deref(), Some("gnome-text-editor %U"));
        assert_eq!(parse(text, &[]).name, "Text Editor");
        assert!(parse("[Desktop Entry]\nNoDisplay=true\n", &[]).hidden);
    }

    #[test]
    fn mime_lists() {
        let text =
            "[Default Applications]\ntext/plain=a.desktop;b.desktop;\n[Added Associations]\ntext/plain=c.desktop\n";
        assert_eq!(list_entries(text, "[Default Applications]", "text/plain"), ["a.desktop", "b.desktop"]);
        assert_eq!(list_entries(text, "[Added Associations]", "text/plain"), ["c.desktop"]);
        assert!(list_entries(text, "[Added Associations]", "image/png").is_empty());
    }

    #[test]
    fn exec_expansion() {
        assert_eq!(split_exec(r#"sh -c "echo \"a b\"" x"#), ["sh", "-c", "echo \"a b\"", "x"]);
        assert_eq!(split_exec(r#"app "" end"#), ["app", "", "end"]);
        let app = AppInfo {
            id: "e.desktop".into(),
            name: "Ed".into(),
            exec: "ed --title=%c %i %U".into(),
            icon: Some("ed".into()),
            is_default: true,
        };
        let file = Path::new("/tmp/a b.txt");
        assert_eq!(command_line(&app, file), ["ed", "--title=Ed", "--icon", "ed", "file:///tmp/a%20b.txt"]);
        let plain = AppInfo { exec: "viewer".into(), ..app };
        assert_eq!(command_line(&plain, file), ["viewer", "/tmp/a b.txt"]);
    }
}
