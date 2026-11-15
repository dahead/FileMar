//! Folder colors: a color per folder path, inherited by all subfolders. Tabs show the inherited color.

use crate::paths::PathCase;
use crate::tr_mark;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn parse(s: &str) -> Option<Rgb> {
        let hex = s.strip_prefix('#')?;
        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        Some(Rgb(byte(0)?, byte(2)?, byte(4)?))
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgb::parse(&s).ok_or_else(|| serde::de::Error::custom(format!("invalid color {s:?}, expected #RRGGBB")))
    }
}

/// The colors offered for folders, tabs and tab groups (name, color).
pub const PALETTE: [(&str, Rgb); 9] = [
    (tr_mark!("common.red"), Rgb(0xE7, 0x48, 0x56)),
    (tr_mark!("common.orange"), Rgb(0xF7, 0x63, 0x0C)),
    (tr_mark!("common.yellow"), Rgb(0xFF, 0xB9, 0x00)),
    (tr_mark!("common.green"), Rgb(0x16, 0xC6, 0x0C)),
    (tr_mark!("common.teal"), Rgb(0x00, 0xB7, 0xC3)),
    (tr_mark!("common.blue"), Rgb(0x00, 0x78, 0xD4)),
    (tr_mark!("common.purple"), Rgb(0x87, 0x64, 0xB8)),
    (tr_mark!("common.pink"), Rgb(0xE3, 0x00, 0x8C)),
    (tr_mark!("common.gray"), Rgb(0x7A, 0x75, 0x74)),
];

/// Path -> color. Keys are path keys ([`PathCase::path_key`]); set `case` after loading.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FolderColors {
    colors: BTreeMap<String, Rgb>,
    #[serde(skip)]
    case: PathCase,
    /// Counts changes, so views showing colors know when to look again (not saved, not compared).
    #[serde(skip)]
    version: u64,
}

impl PartialEq for FolderColors {
    fn eq(&self, other: &Self) -> bool {
        self.colors == other.colors && self.case == other.case
    }
}

impl Eq for FolderColors {}

impl FolderColors {
    pub fn new(case: PathCase) -> Self {
        Self { colors: BTreeMap::new(), case, version: 0 }
    }

    /// Changes with every change of a color (and with the path case rule).
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Sets the comparison rule and re-keys entries loaded from disk.
    pub fn set_case(&mut self, case: PathCase) {
        self.case = case;
        let old = std::mem::take(&mut self.colors);
        self.colors = old.into_iter().map(|(k, v)| (case.path_key(Path::new(&k)), v)).collect();
        self.version += 1;
    }

    pub fn len(&self) -> usize {
        self.colors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.colors.is_empty()
    }

    /// Color set on exactly this folder.
    pub fn get(&self, path: &Path) -> Option<Rgb> {
        self.colors.get(&self.case.path_key(path)).copied()
    }

    /// Color of this folder or of its nearest colored ancestor.
    pub fn inherited(&self, path: &Path) -> Option<Rgb> {
        path.ancestors().find_map(|p| self.get(p))
    }

    /// Colors set directly on subfolders of `folder`, as (name key, color). Name keys follow the path case rule
    /// ([`PathCase::key`] of the folder name).
    pub fn children_of(&self, folder: &Path) -> Vec<(String, Rgb)> {
        if self.colors.is_empty() {
            return Vec::new();
        }
        let parent = self.case.path_key(folder);
        self.colors
            .iter()
            .filter_map(|(key, color)| {
                let path = Path::new(key.as_str());
                let name = path.file_name()?.to_str()?;
                (self.case.path_key(path.parent()?) == parent).then(|| (name.to_owned(), *color))
            })
            .collect()
    }

    pub fn case(&self) -> PathCase {
        self.case
    }

    /// Sets (`Some`) or removes (`None`) the color of a folder.
    pub fn set(&mut self, path: &Path, color: Option<Rgb>) {
        let key = self.case.path_key(path);
        match color {
            Some(c) => self.colors.insert(key, c),
            None => self.colors.remove(&key),
        };
        self.version += 1;
    }

    /// A folder was renamed or moved: its color and the colors of its subfolders move along.
    pub fn move_path(&mut self, from: &Path, to: &Path) {
        let moved: Vec<String> =
            self.colors.keys().filter(|k| self.case.is_under(Path::new(k.as_str()), from)).cloned().collect();
        let from_len = self.case.path_key(from).len();
        let to_key = self.case.path_key(to);
        for key in moved {
            let color = self.colors.remove(&key).expect("key listed above");
            let rest = key[from_len..].trim_start_matches(['/', '\\']);
            let new_key =
                if rest.is_empty() { to_key.clone() } else { self.case.path_key(&Path::new(&to_key).join(rest)) };
            self.colors.insert(new_key, color);
        }
        self.version += 1;
    }
}

/// Color for a new tab group: the first palette color no tab uses, otherwise cycling by tab count.
pub fn next_group_color(used: &[Rgb], tab_count: usize) -> Rgb {
    PALETTE.iter().map(|(_, c)| *c).find(|c| !used.contains(c)).unwrap_or(PALETTE[tab_count % PALETTE.len()].1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLUE: Rgb = Rgb(0, 0x78, 0xD4);

    #[test]
    fn hex_round_trip() {
        assert_eq!(Rgb::parse("#0078d4"), Some(BLUE));
        assert_eq!(BLUE.to_hex(), "#0078D4");
        assert_eq!(Rgb::parse("0078D4"), None);
    }

    #[test]
    fn inheritance_and_case() {
        let mut fc = FolderColors::new(PathCase::Insensitive);
        fc.set(Path::new("/Data/Projects/"), Some(BLUE));
        assert_eq!(fc.inherited(Path::new("/data/projects/a/b")), Some(BLUE));
        assert_eq!(fc.get(Path::new("/data/projects/a")), None);
        assert_eq!(fc.inherited(Path::new("/data")), None);
        fc.set(Path::new("/data/projects"), None);
        assert!(fc.is_empty());
    }

    #[test]
    fn colors_move_with_the_folder() {
        let mut fc = FolderColors::new(PathCase::Sensitive);
        fc.set(Path::new("/a/x"), Some(BLUE));
        fc.set(Path::new("/a/x/sub"), Some(PALETTE[0].1));
        fc.set(Path::new("/a/xy"), Some(PALETTE[1].1));
        fc.move_path(Path::new("/a/x"), Path::new("/b/z"));
        assert_eq!(fc.get(Path::new("/b/z")), Some(BLUE));
        assert_eq!(fc.get(Path::new("/b/z/sub")), Some(PALETTE[0].1));
        assert_eq!(fc.get(Path::new("/a/xy")), Some(PALETTE[1].1), "siblings with a common prefix stay");
        assert_eq!(fc.len(), 3);
    }

    #[test]
    fn group_colors() {
        assert_eq!(next_group_color(&[], 0), PALETTE[0].1);
        assert_eq!(next_group_color(&[PALETTE[0].1], 1), PALETTE[1].1);
        let all: Vec<Rgb> = PALETTE.iter().map(|p| p.1).collect();
        assert_eq!(next_group_color(&all, 10), PALETTE[1].1);
    }
}
