//! Environment variables in a program's path and arguments, expanded the platform's way when it starts: `%VAR%` on
//! Windows, `$VAR` / `${VAR}` and a leading `~` elsewhere. Unknown variables stay as written.

use crate::copy_path::PathStyle;

/// Whether a leading `~` stands for the home folder: only at the start of an argument, when the text ends there or
/// goes on with `/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tilde {
    Home,
    Text,
}

/// `text` with its variables expanded.
pub(super) fn expand(text: &str, tilde: Tilde, style: PathStyle, env: &dyn Fn(&str) -> Option<String>) -> String {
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
                Some(rest) if tilde == Tilde::Home && (rest.is_empty() || rest.starts_with('/')) => match env("HOME") {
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
