//! `Exec` values of freedesktop entries (applications and thumbnailers), split into arguments and their field codes
//! once, when the entry is read. An [`ExecLine`] holds [`ExecArg`]s made of text and codes; each code knows whether
//! it stood inside a quoted command string for another program (`sh -c "convert %f out.png"`), where what it expands
//! to must be quoted for a shell, so a file name cannot add commands. The code letters depend on the kind of file:
//! [`FieldCode`] for applications; thumbnailers have codes of their own. Expanding works on bytes, so a file name
//! that is no UTF-8 reaches the program unchanged.

use std::borrow::Cow;

/// The field codes of one kind of `Exec` value.
pub trait ExecCode: Copy + Eq {
    /// The code written `%letter`; `None` for deprecated and unknown ones, which expand to nothing.
    fn of(letter: char) -> Option<Self>;
}

/// The field codes of an application's `Exec` value (desktop entry specification).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldCode {
    /// `%f`: one file.
    File,
    /// `%F`: a list of files.
    Files,
    /// `%u`: one URL.
    Url,
    /// `%U`: a list of URLs.
    Urls,
    /// `%i`: `--icon` and the entry's icon, when it is an argument of its own.
    Icon,
    /// `%c`: the entry's name.
    Name,
}

impl FieldCode {
    /// The code stands for the file (or files) the program opens.
    pub fn is_file(self) -> bool {
        matches!(self, FieldCode::File | FieldCode::Files | FieldCode::Url | FieldCode::Urls)
    }
}

impl ExecCode for FieldCode {
    fn of(letter: char) -> Option<FieldCode> {
        Some(match letter {
            'f' => FieldCode::File,
            'F' => FieldCode::Files,
            'u' => FieldCode::Url,
            'U' => FieldCode::Urls,
            'i' => FieldCode::Icon,
            'c' => FieldCode::Name,
            _ => return None,
        })
    }
}

/// A part of an argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecPiece<C> {
    /// Text as written (`%%` is a `%` here).
    Text(String),
    /// A field code; `shell_quoted`: it stood inside a quoted command string, its value is quoted for a shell.
    Code { code: C, shell_quoted: bool },
}

/// One argument of an `Exec` value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecArg<C>(Vec<ExecPiece<C>>);

impl<C: ExecCode> ExecArg<C> {
    pub fn pieces(&self) -> &[ExecPiece<C>] {
        &self.0
    }

    /// The argument is exactly `code`, as an argument of its own (not inside a command string).
    pub fn is_only(&self, code: C) -> bool {
        matches!(self.0.as_slice(), [ExecPiece::Code { code: c, shell_quoted: false }] if *c == code)
    }

    /// The argument's text when it has no field code.
    pub fn text(&self) -> Option<Cow<'_, str>> {
        let mut text = Cow::Borrowed("");
        for piece in &self.0 {
            match piece {
                ExecPiece::Text(t) if text.is_empty() => text = Cow::Borrowed(t),
                ExecPiece::Text(t) => text.to_mut().push_str(t),
                ExecPiece::Code { .. } => return None,
            }
        }
        Some(text)
    }

    /// The argument with every code replaced by `value(code)` (`None`: nothing). `None` when the argument starts with
    /// a code and expands to nothing (`%c` of an entry without a name): then it is no argument at all.
    pub fn expand<'v>(&self, value: impl Fn(C) -> Option<Cow<'v, [u8]>>) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        for piece in &self.0 {
            match piece {
                ExecPiece::Text(text) => out.extend_from_slice(text.as_bytes()),
                ExecPiece::Code { code, shell_quoted } => {
                    let Some(v) = value(*code) else { continue };
                    if *shell_quoted {
                        shell_quote(&mut out, &v);
                    } else {
                        out.extend_from_slice(&v);
                    }
                }
            }
        }
        let starts_with_code = matches!(self.0.first(), Some(ExecPiece::Code { .. }));
        (!out.is_empty() || !starts_with_code).then_some(out)
    }
}

/// An `Exec` value: the program and its arguments, with the string escapes of the entry already undone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExecLine<C>(Vec<ExecArg<C>>);

impl<C: ExecCode> ExecLine<C> {
    /// Splits `exec` into arguments (double quotes with `\"`, `\\`, `` \` ``, `\$` escapes) and finds their codes.
    /// Deprecated and unknown codes are dropped, and an argument that held nothing else (`%k`) with them.
    pub fn parse(exec: &str) -> ExecLine<C> {
        ExecLine(split_marked(exec).into_iter().filter_map(|raw| pieces(&raw)).collect())
    }

    pub fn args(&self) -> &[ExecArg<C>] {
        &self.0
    }

    /// The program: the first argument, when it is plain text.
    pub fn program(&self) -> Option<Cow<'_, str>> {
        self.0.first()?.text().filter(|p| !p.is_empty())
    }

    /// The line without the arguments `dropped` accepts; the program (the first argument) always stays.
    pub fn without_args(&self, dropped: impl Fn(&ExecArg<C>) -> bool) -> ExecLine<C> {
        ExecLine(
            self.0.iter().enumerate().filter(|(i, arg)| *i == 0 || !dropped(arg)).map(|(_, a)| a.clone()).collect(),
        )
    }

    /// Some argument holds a code `wanted` accepts.
    pub fn uses(&self, wanted: impl Fn(C) -> bool) -> bool {
        self.0.iter().flat_map(|a| &a.0).any(|p| matches!(p, ExecPiece::Code { code, .. } if wanted(*code)))
    }
}

/// One argument as split, with the byte offsets of the `%` signs that stood inside a quoted string with more in it
/// than the field code: such a string is a command line for another program.
struct RawArg {
    text: String,
    quoted_codes: Vec<usize>,
}

/// The pieces of one argument; `None` when it held only codes that are dropped.
fn pieces<C: ExecCode>(raw: &RawArg) -> Option<ExecArg<C>> {
    let mut pieces = Vec::new();
    let mut text = String::new();
    let mut chars = raw.text.char_indices();
    while let Some((at, c)) = chars.next() {
        if c != '%' {
            text.push(c);
            continue;
        }
        match chars.next().map(|(_, letter)| letter) {
            Some('%') => text.push('%'),
            Some(letter) => {
                if let Some(code) = C::of(letter) {
                    if !text.is_empty() {
                        pieces.push(ExecPiece::Text(std::mem::take(&mut text)));
                    }
                    pieces.push(ExecPiece::Code { code, shell_quoted: raw.quoted_codes.contains(&at) });
                }
            }
            None => {}
        }
    }
    if !text.is_empty() {
        pieces.push(ExecPiece::Text(text));
    }
    (!pieces.is_empty() || !raw.text.starts_with('%')).then_some(ExecArg(pieces))
}

fn split_marked(exec: &str) -> Vec<RawArg> {
    let mut args = Vec::new();
    let mut current = RawArg { text: String::new(), quoted_codes: Vec::new() };
    let (mut quoted, mut has_arg) = (false, false);
    // Where the open quoted string starts in `current.text`, and how many marks it had before.
    let (mut segment_start, mut segment_marks) = (0, 0);
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if quoted {
                    // `"%f"`: the quotes only keep the code one argument, no other program parses it.
                    let segment = &current.text[segment_start..];
                    if segment.len() == 2 && segment.starts_with('%') {
                        current.quoted_codes.truncate(segment_marks);
                    }
                } else {
                    (segment_start, segment_marks) = (current.text.len(), current.quoted_codes.len());
                }
                quoted = !quoted;
                has_arg = true;
            }
            '\\' if quoted => current.text.extend(chars.next()),
            ' ' | '\t' if !quoted => {
                if has_arg {
                    args.push(std::mem::replace(
                        &mut current,
                        RawArg { text: String::new(), quoted_codes: Vec::new() },
                    ));
                    has_arg = false;
                }
            }
            _ => {
                if c == '%' && quoted {
                    current.quoted_codes.push(current.text.len());
                }
                current.text.push(c);
                has_arg = true;
            }
        }
    }
    if has_arg {
        args.push(current);
    }
    args
}

/// `value` as one word for a POSIX shell: in single quotes, a `'` as `'\''` (GLib's `g_shell_quote`).
pub(crate) fn shell_quote(out: &mut Vec<u8>, value: &[u8]) {
    out.push(b'\'');
    for &b in value {
        match b {
            b'\'' => out.extend_from_slice(br"'\''"),
            b => out.push(b),
        }
    }
    out.push(b'\'');
}
