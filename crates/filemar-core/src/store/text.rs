//! The stored text of typed values that a file may hold empty or in a form this version no longer reads: an
//! optional place or local path written as `""` when there is none, and lists whose entries are read one by one,
//! so an entry that names nothing is left out instead of costing the whole list.

use serde::{Deserialize, Deserializer, Serializer};
use std::fmt::Display;
use std::str::FromStr;

/// `Option<T>` stored as its text, `""` for `None`; a text `T` does not read (a saved search stored by its name)
/// is `None` too.
pub(crate) mod optional {
    use super::*;

    pub(crate) fn serialize<T: Display, S: Serializer>(value: &Option<T>, s: S) -> Result<S::Ok, S::Error> {
        match value {
            Some(value) => s.collect_str(value),
            None => s.serialize_str(""),
        }
    }

    pub(crate) fn deserialize<'de, T: FromStr, D: Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error> {
        Ok(String::deserialize(d)?.parse().ok())
    }
}

/// A list stored as the texts of its entries; an entry whose text names nothing is left out.
pub(crate) mod entries {
    use super::*;

    pub(crate) fn serialize<'a, C, T, S>(list: &'a C, s: S) -> Result<S::Ok, S::Error>
    where
        &'a C: IntoIterator<Item = &'a T>,
        T: Display + 'a,
        S: Serializer,
    {
        s.collect_seq(list.into_iter().map(|entry| entry.to_string()))
    }

    pub(crate) fn deserialize<'de, C, T, D>(d: D) -> Result<C, D::Error>
    where
        C: FromIterator<T>,
        T: FromStr,
        D: Deserializer<'de>,
    {
        Ok(Vec::<String>::deserialize(d)?.into_iter().filter_map(|text| text.parse().ok()).collect())
    }
}

/// `Option<LocalPath>` stored as the path's text, `""` for `None`.
pub(crate) mod optional_path {
    use super::*;
    use filemar_fs::path::LocalPath;
    use serde::Serialize;

    pub(crate) fn serialize<S: Serializer>(value: &Option<LocalPath>, s: S) -> Result<S::Ok, S::Error> {
        match value {
            Some(path) => path.serialize(s),
            None => s.serialize_str(""),
        }
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<LocalPath>, D::Error> {
        let text = String::deserialize(d)?;
        Ok((!text.is_empty()).then(|| LocalPath::stored(text)))
    }
}
