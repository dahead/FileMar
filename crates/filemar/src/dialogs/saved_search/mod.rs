//! "New saved search" and "Edit saved search": the folder (the one field that is needed), an optional name (empty:
//! the folder's name, with `-1`, `-2` … behind it when taken, shown as the field's placeholder) and the criteria –
//! name, file types, content, kind, size and date modified. The input is checked while typing (the folder is looked
//! up on a worker); Save stays disabled with the reason beside it until everything fits.

mod choices;
mod dialog;
mod folder_check;
mod inputs;
mod view;

pub(crate) use dialog::{SavedSearchDialog, SavedSearchEvent};
