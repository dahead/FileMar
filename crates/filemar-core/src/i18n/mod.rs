//! Translations (`PLAN.md` §2.3). UI texts are keyed by their US English wording: [`t`] returns the text in the
//! current language, [`tf!`](crate::tf) fills `{}` placeholders of a translated template. Missing entries fall back
//! to English. The language can change at any time (the next frame shows it).
//!
//! The German table is split by area (`de/*.rs`) and built into a hash map on first use.

mod de;

use std::collections::HashMap;
use std::fmt::{Display, Write};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    German,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::English, Language::German];

    /// Code stored in the settings.
    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::German => "de",
        }
    }

    /// Name of the language in itself (shown untranslated in the language list).
    pub fn native_name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::German => "Deutsch",
        }
    }

    /// The language for a settings code or an OS locale ("de", "de-DE", "de_AT.UTF-8"); English for anything else.
    pub fn from_code(code: &str) -> Language {
        let primary = code.split(['-', '_', '.', '@']).next().unwrap_or("");
        if primary.eq_ignore_ascii_case("de") { Language::German } else { Language::English }
    }

    /// The language to use: `setting` ("" = follow the OS) or the OS language `system`.
    pub fn resolve(setting: &str, system: &str) -> Language {
        Language::from_code(if setting.is_empty() { system } else { setting })
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Switches the language of all texts.
pub fn set_language(language: Language) {
    CURRENT.store(language as u8, Ordering::Relaxed);
}

pub fn language() -> Language {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Language::German,
        _ => Language::English,
    }
}

fn german() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut map = HashMap::with_capacity(1024);
        for table in de::TABLES {
            map.extend(table.iter().copied());
        }
        map
    })
}

/// `text` (US English) in the current language.
pub fn t(text: &'static str) -> &'static str {
    match language() {
        Language::English => text,
        Language::German => german().get(text).copied().unwrap_or(text),
    }
}

/// Fills the `{}` placeholders of `template` with `args` in order (`{{` and `}}` stand for braces).
pub fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16 * args.len());
    let mut args = args.iter();
    let mut rest = template;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if let Some(after) = tail.strip_prefix("{{").or_else(|| tail.strip_prefix("}}")) {
            out.push_str(&tail[..1]);
            rest = after;
        } else if let Some(after) = tail.strip_prefix("{}") {
            if let Some(arg) = args.next() {
                let _ = write!(out, "{arg}");
            }
            rest = after;
        } else {
            out.push_str(&tail[..1]);
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

/// `tf!("{} of {} items", shown, total)`: the translated template with its placeholders filled.
#[macro_export]
macro_rules! tf {
    ($template:literal $(, $arg:expr)* $(,)?) => {
        $crate::i18n::fill($crate::i18n::t($template), &[$(&$arg as &dyn ::std::fmt::Display),*])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_puts_args_in_order() {
        assert_eq!(fill("{} of {} items", &[&3, &"10"]), "3 of 10 items");
    }

    #[test]
    fn fill_keeps_escaped_braces() {
        assert_eq!(fill("{{x}} {}", &[&1]), "{x} 1");
    }

    #[test]
    fn fill_leaves_missing_args_empty() {
        assert_eq!(fill("{} {}", &[&1]), "1 ");
    }

    #[test]
    fn language_from_os_locales() {
        assert_eq!(Language::from_code("de_AT.UTF-8"), Language::German);
        assert_eq!(Language::from_code("de-DE"), Language::German);
        assert_eq!(Language::from_code("en_US"), Language::English);
        assert_eq!(Language::from_code(""), Language::English);
    }

    #[test]
    fn setting_wins_over_system_language() {
        assert_eq!(Language::resolve("", "de"), Language::German);
        assert_eq!(Language::resolve("en", "de"), Language::English);
    }

    #[test]
    fn german_tables_are_consistent() {
        let mut seen: HashMap<&str, &str> = HashMap::new();
        for table in de::TABLES {
            for &(en, de) in table.iter() {
                assert!(!en.is_empty() && !de.is_empty(), "empty entry {en:?} -> {de:?}");
                let placeholders = |s: &str| s.matches("{}").count();
                assert_eq!(placeholders(en), placeholders(de), "placeholders differ: {en:?} -> {de:?}");
                if let Some(other) = seen.insert(en, de) {
                    assert_eq!(other, de, "{en:?} has two different translations");
                }
            }
        }
    }
}
