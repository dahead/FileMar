//! Folder colors: a color per folder path, inherited by all subfolders. Tabs show the inherited color.

use filemar_fs::path::{ItemPath, PathCase, PathKey};
use filemar_fs::transfer::Move;
use filemar_i18n::tr_mark;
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

/// A color of the palette offered for folders, tabs, tab groups and tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaletteColor {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
    Gray,
}

impl PaletteColor {
    /// Every palette color, in the order menus and swatch rows show them.
    pub const ALL: [PaletteColor; 9] = [
        PaletteColor::Red,
        PaletteColor::Orange,
        PaletteColor::Yellow,
        PaletteColor::Green,
        PaletteColor::Teal,
        PaletteColor::Blue,
        PaletteColor::Purple,
        PaletteColor::Pink,
        PaletteColor::Gray,
    ];

    /// Message id of the color's name.
    pub fn message_id(self) -> &'static str {
        match self {
            PaletteColor::Red => tr_mark!("common.red"),
            PaletteColor::Orange => tr_mark!("common.orange"),
            PaletteColor::Yellow => tr_mark!("common.yellow"),
            PaletteColor::Green => tr_mark!("common.green"),
            PaletteColor::Teal => tr_mark!("common.teal"),
            PaletteColor::Blue => tr_mark!("common.blue"),
            PaletteColor::Purple => tr_mark!("common.purple"),
            PaletteColor::Pink => tr_mark!("common.pink"),
            PaletteColor::Gray => tr_mark!("common.gray"),
        }
    }

    pub fn rgb(self) -> Rgb {
        match self {
            PaletteColor::Red => Rgb(0xE7, 0x48, 0x56),
            PaletteColor::Orange => Rgb(0xF7, 0x63, 0x0C),
            PaletteColor::Yellow => Rgb(0xFF, 0xB9, 0x00),
            PaletteColor::Green => Rgb(0x16, 0xC6, 0x0C),
            PaletteColor::Teal => Rgb(0x00, 0xB7, 0xC3),
            PaletteColor::Blue => Rgb(0x00, 0x78, 0xD4),
            PaletteColor::Purple => Rgb(0x87, 0x64, 0xB8),
            PaletteColor::Pink => Rgb(0xE3, 0x00, 0x8C),
            PaletteColor::Gray => Rgb(0x7A, 0x75, 0x74),
        }
    }

    /// The first palette color (in [`PaletteColor::ALL`] order) whose color `taken` refuses.
    pub fn first_unused(taken: impl Fn(Rgb) -> bool) -> Option<PaletteColor> {
        PaletteColor::ALL.into_iter().find(|c| !taken(c.rgb()))
    }

    /// The palette color `n` steps into the palette, starting over after the last one: for coloring many things
    /// apart.
    pub fn cycled(n: usize) -> PaletteColor {
        PaletteColor::ALL[n % PaletteColor::ALL.len()]
    }
}

/// Path -> color. Keys are path keys ([`PathCase::path_key`]); set `case` after loading.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FolderColors {
    colors: BTreeMap<PathKey, Rgb>,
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
        self.colors = old.into_iter().map(|(k, v)| (case.path_key(k.as_path()), v)).collect();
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

    /// Colors set directly on subfolders of `folder`.
    pub fn children_of(&self, folder: &Path) -> Vec<ColoredChild> {
        if self.colors.is_empty() {
            return Vec::new();
        }
        let parent = self.case.path_key(folder);
        self.colors
            .iter()
            .filter_map(|(key, color)| {
                let path = key.as_path();
                let name = path.file_name()?.to_str()?;
                (self.case.path_key(path.parent()?) == parent)
                    .then(|| ColoredChild { name_key: name.to_owned(), color: *color })
            })
            .collect()
    }

    pub fn case(&self) -> PathCase {
        self.case
    }

    /// The colored folders strictly below `folder`.
    pub fn below(&self, folder: &Path) -> Vec<ColoredFolder> {
        let top = self.case.path_key(folder);
        self.colors
            .iter()
            .filter(|(key, _)| **key != top && self.case.is_under(key.as_path(), top.as_path()))
            .map(|(key, color)| ColoredFolder { key: key.clone(), color: *color })
            .collect()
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

    /// Folders were renamed or moved by `moves`, those of one folder at once ([`Move::follow`]): their colors and the
    /// colors of their subfolders move along.
    pub fn follow(&mut self, moves: &[Move<ItemPath>]) {
        let moved: Vec<(PathKey, PathKey)> =
            self.colors.keys().filter_map(|k| Some((k.clone(), Move::follow(moves, k, self.case)?))).collect();
        // All leave their old paths before the first takes its new one, which may be another's old one.
        let taken: Vec<(PathKey, Rgb)> =
            moved.into_iter().filter_map(|(old, new)| Some((new, self.colors.remove(&old)?))).collect();
        self.colors.extend(taken);
        self.version += 1;
    }

    /// One folder was renamed or moved: its color and the colors of its subfolders move along.
    pub fn move_path(&mut self, from: &Path, to: &Path) {
        let moved: Vec<(PathKey, std::path::PathBuf)> =
            self.colors.keys().filter_map(|k| Some((k.clone(), self.case.rebase(k.as_path(), from, to)?))).collect();
        for (key, path) in moved {
            let color = self.colors.remove(&key).expect("key listed above");
            self.colors.insert(self.case.path_key(&path), color);
        }
        self.version += 1;
    }
}

/// A subfolder with a color set on it ([`FolderColors::children_of`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColoredChild {
    /// The folder's name in the form of the path case rule ([`PathCase::key`]).
    pub name_key: String,
    pub color: Rgb,
}

impl ColoredChild {
    /// Whether this is the subfolder named `name`.
    pub fn is_named(&self, name: &str, case: PathCase) -> bool {
        case.key(name) == self.name_key
    }
}

/// A folder with a color set on it ([`FolderColors::below`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColoredFolder {
    /// The folder's path key: its path in the form of the path case rule, so compare its parts with
    /// [`PathCase::os_eq`].
    pub key: PathKey,
    pub color: Rgb,
}

/// Color for a new tab group: the first palette color no tab uses, otherwise cycling by tab count.
pub fn next_group_color(used: &[Rgb], tab_count: usize) -> Rgb {
    PaletteColor::first_unused(|c| used.contains(&c)).unwrap_or_else(|| PaletteColor::cycled(tab_count)).rgb()
}
