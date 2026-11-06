//! Expansion of rename patterns: `{name}`, `{n}`, `{date}` and `{today}` (tokens are case-insensitive;
//! unknown `{...}` text stays as typed).

pub fn expand(pattern: &str, name: &str, counter: u32, digits: u8, date: &str, today: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + name.len());
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let token = rest.find('}').map(|close| &rest[1..close]);
        let replacement = match token {
            Some(t) if t.eq_ignore_ascii_case("name") => Some(name.to_owned()),
            Some(t) if t.eq_ignore_ascii_case("n") => Some(format!("{counter:0width$}", width = digits as usize)),
            Some(t) if t.eq_ignore_ascii_case("date") => Some(date.to_owned()),
            Some(t) if t.eq_ignore_ascii_case("today") => Some(today.to_owned()),
            _ => None,
        };
        match (replacement, token) {
            (Some(r), Some(t)) => {
                out.push_str(&r);
                rest = &rest[t.len() + 2..];
            }
            _ => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::expand;

    #[test]
    fn tokens() {
        assert_eq!(expand("{NAME}_{n}", "photo", 7, 3, "", ""), "photo_007");
        assert_eq!(expand("{date} {name}", "x", 1, 1, "2026-01-02", ""), "2026-01-02 x");
        assert_eq!(expand("{today}-{n}", "x", 12, 1, "", "2026-11-06"), "2026-11-06-12");
        assert_eq!(expand("{other} {", "x", 1, 1, "", ""), "{other} {");
    }
}
