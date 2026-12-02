//! "Group by" in the details view: after each rebuild of the shown items they are put into groups (fs
//! `listing::group`), and a header with the group's name and item count is painted above each group's first row
//! (the layout leaves room for it). Other views show the items ungrouped. [`Grouping`] holds the state and paints
//! the headers; the list's part that needs other parts (the tag masks, the duplicate marks, the headers' texts) is in
//! the `groups` module.

mod groups;
mod state;

pub(in crate::list) use state::Grouping;
