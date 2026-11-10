//! Names to skip: wildcard patterns (`*`, `?`) separated by `;`, compared without case ("node_modules;*.tmp").

/// Compiled skip patterns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Patterns {
    /// Each pattern case-folded.
    patterns: Vec<Vec<char>>,
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

impl Patterns {
    pub fn parse(text: &str) -> Patterns {
        let patterns =
            text.split(';').map(str::trim).filter(|p| !p.is_empty()).map(|p| p.chars().map(fold).collect()).collect();
        Patterns { patterns }
    }

    /// Whether `name` matches one of the patterns; `buf` is scratch space reused between calls.
    pub fn matches(&self, name: &str, buf: &mut Vec<char>) -> bool {
        if self.patterns.is_empty() {
            return false;
        }
        buf.clear();
        buf.extend(name.chars().map(fold));
        self.patterns.iter().any(|p| wildcard(p, buf))
    }
}

/// `*` matches any run, `?` one character; linear backtracking over the last `*`.
fn wildcard(pattern: &[char], name: &[char]) -> bool {
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(&c) if c == '?' || c == name[n] => {
                p += 1;
                n += 1;
            }
            _ => match star {
                Some((sp, sn)) => {
                    p = sp + 1;
                    n = sn + 1;
                    star = Some((sp, sn + 1));
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_names_without_case() {
        let p = Patterns::parse(" node_modules ; *.TMP;a?c;; ");
        let mut buf = Vec::new();
        assert!(p.matches("node_modules", &mut buf));
        assert!(p.matches("Node_Modules", &mut buf));
        assert!(p.matches("x.tmp", &mut buf) && p.matches(".tmp", &mut buf));
        assert!(p.matches("abc", &mut buf) && p.matches("ÄBC".replace('Ä', "a").as_str(), &mut buf));
        assert!(!p.matches("ac", &mut buf) && !p.matches("x.tmp.bak", &mut buf) && !p.matches("node", &mut buf));
        assert!(Patterns::parse("*").matches("anything", &mut buf));
        assert!(Patterns::parse("a*b*c").matches("aXbYbZc", &mut buf));
        assert!(!Patterns::parse("a*b*c").matches("aXbYbZ", &mut buf));
        assert!(Patterns::parse("ä*").matches("Ärger", &mut buf));
        assert_eq!(Patterns::parse(" ; "), Patterns::default());
        assert!(!Patterns::default().matches("x", &mut buf));
    }
}
