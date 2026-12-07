//! Argument templates: a program's arguments as typed, split into arguments and their [`Placeholder`]s once when the
//! setting is read, and filled with the selected items when the program starts. Placeholders are filled per
//! argument, so paths with spaces never need quotes: `{paths}` alone becomes one argument per item.

use super::env::{self, Tilde};
use crate::copy_path::PathStyle;
use filemar_fs::path::{Item, NameParts};
use filemar_i18n::tr_mark;
use std::fmt;

/// A placeholder in a program's arguments or working folder, written `{name}`; each stands for a path or a part of
/// one when the program starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placeholder {
    /// The first selected item (the folder if nothing is selected).
    Path,
    /// All selected items: one argument per item when it stands alone, else joined by spaces.
    Paths,
    /// The name of [`Placeholder::Path`].
    Name,
    /// That name without its extension.
    NameNoExt,
    /// Its extension.
    Ext,
    /// The current folder.
    Folder,
}

impl Placeholder {
    pub const ALL: [Placeholder; 6] = [
        Placeholder::Path,
        Placeholder::Paths,
        Placeholder::Name,
        Placeholder::NameNoExt,
        Placeholder::Ext,
        Placeholder::Folder,
    ];

    /// The name between the braces.
    fn name(self) -> &'static str {
        match self {
            Placeholder::Path => "path",
            Placeholder::Paths => "paths",
            Placeholder::Name => "name",
            Placeholder::NameNoExt => "nameNoExt",
            Placeholder::Ext => "ext",
            Placeholder::Folder => "folder",
        }
    }

    /// The placeholder as written, `{path}`.
    pub fn token(self) -> &'static str {
        match self {
            Placeholder::Path => "{path}",
            Placeholder::Paths => "{paths}",
            Placeholder::Name => "{name}",
            Placeholder::NameNoExt => "{nameNoExt}",
            Placeholder::Ext => "{ext}",
            Placeholder::Folder => "{folder}",
        }
    }

    /// What it stands for (message id).
    pub fn meaning(self) -> &'static str {
        match self {
            Placeholder::Path => tr_mark!("prefs.first_selected_item_folder"),
            Placeholder::Paths => tr_mark!("prefs.all_selected_items"),
            Placeholder::Name => tr_mark!("prefs.name_first_selected_item"),
            Placeholder::NameNoExt => tr_mark!("prefs.name_without_extension"),
            Placeholder::Ext => tr_mark!("common.extension"),
            Placeholder::Folder => tr_mark!("prefs.current_folder"),
        }
    }

    /// The placeholder named `name` (the text between the braces).
    fn of_name(name: &str) -> Option<Placeholder> {
        Placeholder::ALL.into_iter().find(|p| p.name() == name)
    }
}

/// A part of an argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// Text as typed (environment variables are expanded when the program starts); `{…}` with an unknown name is text.
    Text(String),
    Placeholder(Placeholder),
}

/// One argument (or the working folder): text and placeholders.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arg(Vec<Piece>);

impl Arg {
    /// The argument written `text` (not split, quotes are text).
    pub fn parse(text: &str) -> Arg {
        let mut pieces = Vec::new();
        let mut plain = String::new();
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            plain.push_str(&rest[..start]);
            rest = &rest[start..];
            let Some(end) = rest.find('}') else { break };
            match Placeholder::of_name(&rest[1..end]) {
                Some(p) => {
                    if !plain.is_empty() {
                        pieces.push(Piece::Text(std::mem::take(&mut plain)));
                    }
                    pieces.push(Piece::Placeholder(p));
                }
                None => plain.push_str(&rest[..=end]),
            }
            rest = &rest[end + 1..];
        }
        plain.push_str(rest);
        if !plain.is_empty() {
            pieces.push(Piece::Text(plain));
        }
        Arg(pieces)
    }

    pub fn pieces(&self) -> &[Piece] {
        &self.0
    }

    /// Nothing written.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The argument is exactly `{paths}`: one argument per item.
    fn is_all_paths(&self) -> bool {
        self.0 == [Piece::Placeholder(Placeholder::Paths)]
    }

    /// The argument for `items` (the first one is `{path}`; none: `folder`); `folder` is the current folder.
    pub fn fill(
        &self,
        items: &[Item],
        folder: &Item,
        style: PathStyle,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> String {
        let first = items.first().unwrap_or(folder);
        let name = first.name();
        let NameParts { stem, ext } = first.name_shape().split(&name);
        let mut out = String::new();
        for (i, piece) in self.0.iter().enumerate() {
            match piece {
                Piece::Text(text) => {
                    // `~{name}` is no home folder: a placeholder after the `~` is no `/`.
                    let alone = i + 1 == self.0.len() || text != "~";
                    let tilde = if i == 0 && alone { Tilde::Home } else { Tilde::Text };
                    out.push_str(&env::expand(text, tilde, style, env));
                }
                Piece::Placeholder(Placeholder::Path) => out.push_str(&first.path.to_string_lossy()),
                Piece::Placeholder(Placeholder::Paths) => {
                    let joined: Vec<_> = items.iter().map(|i| i.path.to_string_lossy()).collect();
                    out.push_str(&joined.join(" "));
                }
                Piece::Placeholder(Placeholder::Name) => out.push_str(&name),
                Piece::Placeholder(Placeholder::NameNoExt) => out.push_str(stem),
                Piece::Placeholder(Placeholder::Ext) => out.push_str(ext),
                Piece::Placeholder(Placeholder::Folder) => out.push_str(&folder.path.to_string_lossy()),
            }
        }
        out
    }
}

/// As typed, unquoted: placeholders as their tokens.
impl fmt::Display for Arg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for piece in &self.0 {
            match piece {
                Piece::Text(text) => f.write_str(text)?,
                Piece::Placeholder(p) => f.write_str(p.token())?,
            }
        }
        Ok(())
    }
}

/// An argument made of `pieces`, adjacent text joined (as [`Arg::parse`] makes it).
impl FromIterator<Piece> for Arg {
    fn from_iter<I: IntoIterator<Item = Piece>>(pieces: I) -> Arg {
        let mut out: Vec<Piece> = Vec::new();
        for piece in pieces {
            match piece {
                Piece::Text(text) if text.is_empty() => {}
                Piece::Text(text) => match out.last_mut() {
                    Some(Piece::Text(last)) => last.push_str(&text),
                    _ => out.push(Piece::Text(text)),
                },
                piece => out.push(piece),
            }
        }
        Arg(out)
    }
}

/// The argument that is just `placeholder`.
impl From<Placeholder> for Arg {
    fn from(placeholder: Placeholder) -> Arg {
        Arg(vec![Piece::Placeholder(placeholder)])
    }
}

/// A program's arguments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArgTemplate(Vec<Arg>);

impl FromIterator<Arg> for ArgTemplate {
    fn from_iter<I: IntoIterator<Item = Arg>>(args: I) -> ArgTemplate {
        ArgTemplate(args.into_iter().collect())
    }
}

impl ArgTemplate {
    /// The arguments of a typed line: white space separates, double quotes (and with [`PathStyle::Unix`] single
    /// quotes) group; the quotes themselves are removed.
    pub fn parse(line: &str, style: PathStyle) -> ArgTemplate {
        ArgTemplate(split(line, style).iter().map(|arg| Arg::parse(arg)).collect())
    }

    /// The one argument `placeholder`.
    pub fn of(placeholder: Placeholder) -> ArgTemplate {
        ArgTemplate(vec![placeholder.into()])
    }

    pub fn args(&self) -> &[Arg] {
        &self.0
    }

    /// The arguments for `items` in `folder` (see [`Arg::fill`]); `{paths}` alone is one argument per item.
    pub fn fill(
        &self,
        items: &[Item],
        folder: &Item,
        style: PathStyle,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Vec<String> {
        let mut out = Vec::with_capacity(self.0.len());
        for arg in &self.0 {
            if arg.is_all_paths() {
                out.extend(items.iter().map(|i| i.path.to_string_lossy().into_owned()));
            } else {
                out.push(arg.fill(items, folder, style, env));
            }
        }
        out
    }

    /// The arguments as written, placeholders left as their tokens (a shell's arguments, which name no items).
    pub fn written(&self) -> Vec<String> {
        self.0.iter().map(Arg::to_string).collect()
    }
}

/// The canonical spelling: arguments separated by one space, quoted with `"` where they are empty or hold white
/// space or a quote; a `"` itself is written `'"'` (only [`PathStyle::Unix`] arguments can hold one).
impl fmt::Display for ArgTemplate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, arg) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(" ")?;
            }
            let text = arg.to_string();
            if !text.is_empty() && !text.contains(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
                f.write_str(&text)?;
                continue;
            }
            f.write_str("\"")?;
            for c in text.chars() {
                match c {
                    '"' => f.write_str("\"'\"'\"")?,
                    c => write!(f, "{c}")?,
                }
            }
            f.write_str("\"")?;
        }
        Ok(())
    }
}

/// Read in the running platform's [`PathStyle`]; never fails.
impl std::str::FromStr for ArgTemplate {
    type Err = std::convert::Infallible;

    fn from_str(line: &str) -> Result<ArgTemplate, Self::Err> {
        Ok(ArgTemplate::parse(line, PathStyle::native()))
    }
}

/// Stored in its canonical spelling.
impl serde::Serialize for ArgTemplate {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for ArgTemplate {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<ArgTemplate, D::Error> {
        let line = <String as serde::Deserialize>::deserialize(d)?;
        Ok(ArgTemplate::parse(&line, PathStyle::native()))
    }
}

/// Splits a typed line into arguments (see [`ArgTemplate::parse`]).
fn split(line: &str, style: PathStyle) -> Vec<String> {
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
