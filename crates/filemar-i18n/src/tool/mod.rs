//! The tool's work on the repository: finding the message ids in the source and keeping the template and the
//! catalogs in step with them.

mod extract;
mod workspace;

pub(crate) use workspace::{
    CATALOGS, GERMAN, call_problems, english, languages, missing_ids, progress, repo_root, untranslated, unused_ids,
    uses, wanted,
};
