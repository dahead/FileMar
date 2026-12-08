//! Properties dialog (Alt+Enter). One item: its type, full path, link target, size (folders counted on a worker),
//! the four times, attributes, owner, permissions (changeable), access list, version and signature where the
//! platform has them, and for a file the hash on click (algorithm from the settings) with a field to compare it
//! against a pasted hash. Several items: a summary page (location, total size, contents) first, then one page per
//! item with everything above – Previous / Next or PgUp / PgDn page through them. Everything is read on workers.

mod details;
mod dialog;
mod facts;
mod hash;
mod items;
mod mode;
mod msg;
mod page;
mod read;
mod rows;
mod view;

pub(crate) use dialog::Properties;
pub(crate) use items::PropertiesOf;
