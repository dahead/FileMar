//! Splitting a command line into Explorer's tokens and reading them into [`Args`].
//!
//! Explorer separates its arguments with commas, not spaces: `/e,/select,"C:\a b\c.txt"`. A raw Windows command line
//! is split at commas outside quotes (spaces stay inside the path, like `explorer C:\Program Files`). Arguments that
//! the system already split (Linux `argv`) are tokens of their own; only an Explorer switch glued to its value
//! (`/select,/home/me/a.txt`) is split at its comma.

use super::args::{Args, ExplorerSwitch, Switch};

/// Tokens of a raw command line (the part after the program name), split like Explorer does.
pub fn from_raw(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in raw.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                current.push(ch);
            }
            ',' if !quoted => tokens.push(std::mem::take(&mut current)),
            _ => current.push(ch),
        }
    }
    tokens.push(current);
    tokens
}

/// Tokens of arguments the system already split: an Explorer switch with its value after a comma is split there.
pub fn from_argv(args: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut tokens = Vec::new();
    for arg in args {
        let mut rest = arg.as_str();
        while let Some((switch, value)) = rest.split_once(',').filter(|(s, _)| is_switch(s)) {
            tokens.push(switch.to_owned());
            rest = value;
        }
        if !rest.is_empty() {
            tokens.push(rest.to_owned());
        }
    }
    tokens
}

/// A switch on the command line.
enum Token {
    Explorer(ExplorerSwitch),
    Own(Switch),
}

/// The switch `token` is: an Explorer switch (any case) or a filemar switch (`--name`).
fn switch_of(token: &str) -> Option<Token> {
    ExplorerSwitch::parse(token).map(Token::Explorer).or_else(|| Switch::parse(token).map(Token::Own))
}

fn is_switch(token: &str) -> bool {
    switch_of(token).is_some()
}

/// Reads the tokens: the last plain token is the folder, the token after `/select` the item to select.
pub fn parse(tokens: impl IntoIterator<Item = String>) -> Args {
    let mut args = Args::default();
    let mut queue: std::collections::VecDeque<String> = tokens.into_iter().collect();
    let mut select_next = false;
    let mut skip_next = false;
    while let Some(token) = queue.pop_front() {
        let token = token.replace('"', "");
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        // "/select C:\x" (space instead of comma): the rest is the switch's value.
        let (head, tail) = match token.find([' ', '\t']) {
            Some(at) if is_switch(&token[..at]) => (&token[..at], Some(token[at..].to_owned())),
            _ => (token, None),
        };
        if let Some(switch) = switch_of(head) {
            if let Some(tail) = tail {
                queue.push_front(tail);
            }
            match switch {
                Token::Explorer(ExplorerSwitch::Select) => select_next = true,
                Token::Explorer(ExplorerSwitch::IdList) => skip_next = true,
                // filemar shows the folder in its own window.
                Token::Explorer(
                    ExplorerSwitch::E | ExplorerSwitch::Root | ExplorerSwitch::N | ExplorerSwitch::Separate,
                ) => {}
                Token::Own(switch) => args.switches.push(switch),
            }
            continue;
        }
        if std::mem::take(&mut skip_next) && token.starts_with(':') {
            continue;
        }
        if std::mem::take(&mut select_next) {
            args.select = Some(token.to_owned());
        } else {
            args.path = Some(token.to_owned());
        }
    }
    args
}
