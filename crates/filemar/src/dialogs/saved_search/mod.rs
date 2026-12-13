//! "New saved search" and "Edit saved search": the folder (empty: the folder shown where the search is opened), an
//! optional name (empty: the folder's name, with `-1`, `-2` … behind it when taken, shown as the field's placeholder)
//! and the criteria – name patterns separated by `;`, file types, content, kind, size and date modified. The input is checked while typing (the folder is looked
//! up on a worker); Save stays disabled with the reason beside it until everything fits. Its width follows the grip
//! in its corner or the whole window (maximized), and the window keeps it for the next time.

mod choices;
mod dialog;
mod folder_check;
mod icons;
mod inputs;
mod view;

pub(crate) use dialog::{SavedSearchDialog, SavedSearchEvent, initial_size};
