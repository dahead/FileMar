//! A list of file extensions the user typed (`jpg; png, pdf`): parsed once into [`Ext`]s, written back in one
//! spelling.

use super::file_type::Ext;
use std::fmt;
use std::str::FromStr;

/// Extensions, each once, in the order typed. Empty: no extension asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtList(Vec<Ext>);

impl ExtList {
    /// The extensions of a typed list: parts split at `;`, `,` and white space, each with its wildcard and dot
    /// dropped (`*.jpg; .png, PDF` → `jpg`, `png`, `pdf`). Empty parts are left out.
    pub fn parse(text: &str) -> ExtList {
        let mut list = Vec::new();
        for part in text.split([';', ',', ' ', '\t']) {
            if let Some(ext) = Ext::parse(part.trim().trim_start_matches('*'))
                && !list.contains(&ext)
            {
                list.push(ext);
            }
        }
        ExtList(list)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether `ext` is in the list.
    pub fn contains(&self, ext: &Ext) -> bool {
        self.0.contains(ext)
    }

    /// A list of one extension.
    pub fn one(ext: Ext) -> ExtList {
        ExtList(vec![ext])
    }
}

/// The written spelling: `jpg; png; pdf`.
impl fmt::Display for ExtList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, ext) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str("; ")?;
            }
            f.write_str(ext.as_str())?;
        }
        Ok(())
    }
}

/// [`ExtList::parse`]; never fails.
impl FromStr for ExtList {
    type Err = std::convert::Infallible;

    fn from_str(text: &str) -> Result<ExtList, Self::Err> {
        Ok(ExtList::parse(text))
    }
}

/// Stored as its written spelling.
impl serde::Serialize for ExtList {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for ExtList {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<ExtList, D::Error> {
        String::deserialize(d).map(|text| ExtList::parse(&text))
    }
}
