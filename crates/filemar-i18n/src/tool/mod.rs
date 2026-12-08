//! The tool's work on the repository: finding the message ids in the source and keeping the template and the
//! catalogs in step with them.

mod extract;
mod problem;
mod workspace;

pub(crate) use problem::{Problem, ToolError, Warning};
pub(crate) use workspace::{
    CATALOGS, GERMAN, Progress, call_problems, catalog, languages, missing_ids, repo_root, untranslated, unused_ids,
    uses, wanted,
};
