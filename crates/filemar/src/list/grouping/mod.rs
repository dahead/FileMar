//! "Group by" in the classic views: after each rebuild of the shown items they are put into groups (fs
//! `listing::group`), and the rows component paints a head with the group's name and item count before each group
//! (the layout leaves room for it). Other views show the items ungrouped. [`Grouping`] holds the state; the list's
//! part that needs other parts (the tag sets, the duplicate marks) is in the `groups` module.

mod groups;
mod state;

pub(in crate::list) use state::Grouping;
