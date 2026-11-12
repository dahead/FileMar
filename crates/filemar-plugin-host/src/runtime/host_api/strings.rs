//! A plugin's language and translations: `i18n/<language>.toml` in the plugin's folder maps English texts to the
//! language's (`"Say hello" = "Hallo sagen"`). Registered texts are translated before they go to filemar; strings
//! handed to the plugin (`language`, the translations `translate` finds) are interned so they live until it is shut
//! down. Only texts of the translation files are interned, so the pool cannot grow with what the plugin asks for.

use super::lock;
use crate::protocol::Contribution;
use filemar_plugin_api::abi::FmStr;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;

pub struct Strings {
    dir: PathBuf,
    language: Mutex<String>,
    translations: Mutex<HashMap<String, String>>,
    /// Every string handed to the plugin; boxed, so their bytes never move.
    pool: Mutex<HashSet<Box<str>>>,
}

impl Strings {
    /// `plugin_dir` holds the translations (`i18n/`).
    pub fn new(plugin_dir: PathBuf, language: &str) -> Strings {
        let strings = Strings {
            dir: plugin_dir,
            language: Mutex::new(String::new()),
            translations: Mutex::default(),
            pool: Mutex::default(),
        };
        strings.set_language(language);
        strings
    }

    /// Switches to `language` and reads its translations (none when the plugin ships no file for it).
    pub fn set_language(&self, language: &str) {
        *lock(&self.language) = language.to_owned();
        let file = self.dir.join("i18n").join(format!("{language}.toml"));
        let table = std::fs::read_to_string(file)
            .ok()
            .and_then(|text| toml::from_str::<HashMap<String, String>>(&text).ok())
            .unwrap_or_default();
        *lock(&self.translations) = table;
    }

    pub fn language(&self) -> FmStr {
        let language = lock(&self.language).clone();
        self.intern(&language)
    }

    /// The translation of `text`, interned; `None` when there is none.
    pub fn translate(&self, text: &str) -> Option<FmStr> {
        let translated = lock(&self.translations).get(text).cloned()?;
        Some(self.intern(&translated))
    }

    /// `text` translated.
    pub fn text(&self, text: &str) -> String {
        lock(&self.translations).get(text).cloned().unwrap_or_else(|| text.to_owned())
    }

    fn intern(&self, s: &str) -> FmStr {
        let mut pool = lock(&self.pool);
        if let Some(kept) = pool.get(s) {
            return FmStr::new(kept);
        }
        let kept: Box<str> = s.into();
        // The box's bytes stay where they are when the set grows, and nothing is ever removed.
        let out = FmStr { ptr: kept.as_ptr(), len: kept.len() };
        pool.insert(kept);
        out
    }

    /// `c` with its texts translated.
    pub fn translated(&self, c: &Contribution) -> Contribution {
        let t = |s: &String| if s.is_empty() { String::new() } else { self.text(s) };
        let mut c = c.clone();
        match &mut c {
            Contribution::Command { title, description, .. } => (*title, *description) = (t(title), t(description)),
            Contribution::Column(col) => (col.title, col.description) = (t(&col.title), t(&col.description)),
            Contribution::Mark(m) => (m.text, m.label) = (t(&m.text), t(&m.label)),
            Contribution::Button(b) => b.label = t(&b.label),
            Contribution::Toolbar { title, .. } => *title = t(title),
            Contribution::StatusItem(s) => (s.text, s.tooltip) = (t(&s.text), t(&s.tooltip)),
            Contribution::Provider(p) => p.title = t(&p.title),
            Contribution::SidebarSection { title, .. } => *title = t(title),
            Contribution::VirtualFolder(v) => v.title = t(&v.title),
            Contribution::Setting(s) => {
                (s.title, s.description) = (t(&s.title), t(&s.description));
                for (_, label) in &mut s.choices {
                    *label = t(label);
                }
            }
            Contribution::MenuItem { .. } | Contribution::MenuBarItem { .. } | Contribution::Icon(_) => {}
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_follow_the_language() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("i18n")).unwrap();
        std::fs::write(dir.path().join("i18n/de.toml"), "\"Say hello\" = \"Hallo sagen\"\n").unwrap();
        let strings = Strings::new(dir.path().to_path_buf(), "de");
        assert_eq!(strings.text("Say hello"), "Hallo sagen");
        assert_eq!(strings.text("Other"), "Other");
        // SAFETY: interned strings live as long as `strings`.
        let translated = unsafe { strings.translate("Say hello").unwrap().as_str() }.unwrap();
        assert_eq!(translated, "Hallo sagen");
        // Texts without a translation are not kept.
        for n in 0..100 {
            assert!(strings.translate(&format!("changing text {n}")).is_none());
        }
        assert_eq!(lock(&strings.pool).len(), 1);
        strings.set_language("en");
        assert_eq!(strings.text("Say hello"), "Say hello");
        // An interned string stays valid after the language changed.
        assert_eq!(translated, "Hallo sagen");
    }
}
