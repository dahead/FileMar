//! The gettext catalog model: reading and writing `.po` files and the checks every catalog passes. Shared by the
//! tool (`mod gettext;` in `main.rs`) and the build script (`#[path]`), not part of the library: the runtime reads
//! the tables the build script made from it.

mod checks;
mod po;

pub(crate) use checks::{ENGLISH, catalogs_in, first_texts, placeholders, problems, read};
pub(crate) use po::{Catalog, Entry};
