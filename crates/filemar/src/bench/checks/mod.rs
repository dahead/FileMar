//! The functional self-tests (`FILEMAR_BENCH_ONLY=<name>`), in the order of `super::scenarios::NAMES`. Each
//! constructor gets whether its test is the last one selected (only then may "windows" and "exit" end the process).

mod fileops;
mod fileops_more;
mod fs_util;

use super::check::Check;

pub static ALL: &[fn(bool) -> Box<dyn Check>] =
    &[|_| super::check::Script::boxed("File operations", fileops::State::default(), fileops::steps())];
