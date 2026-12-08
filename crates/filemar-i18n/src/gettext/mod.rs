//! The gettext catalog model: reading and writing `.po` files and the checks every catalog passes. Shared by the
//! tool (`mod gettext;`) and the build script (`#[path]`), not part of the library: the runtime reads
//! the tables the build script made from it.

mod checks;
mod files;
mod header;
mod id;
mod po;

pub(crate) use checks::{CatalogProblem, first_texts, placeholders, problems};
pub(crate) use files::{CatalogError, CatalogFile, LanguageCode, catalogs_in};
pub(crate) use header::HeaderField;
pub(crate) use id::MessageId;
pub(crate) use po::{Catalog, Entry, Texts};
