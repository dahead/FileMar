//! `ffmpeg` on Linux ([`FfmpegHost`]): a program on the `PATH`, run in the thumbnailers' sandbox where the system has
//! one; the storyboards are kept in the cache folder `filemar/storyboards`.

use super::{thumbnailer_sandbox as sandbox, thumbnailers, xdg};
use crate::unix::ffmpeg::FfmpegHost;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) struct SandboxedFfmpeg;

impl FfmpegHost for SandboxedFfmpeg {
    fn installed(&self, program: &str) -> bool {
        thumbnailers::installed(program)
    }

    fn reader(&self, program: &str, input: &Path) -> Command {
        if sandbox::available() { sandbox::reader(OsStr::new(program), input) } else { Command::new(program) }
    }

    fn storyboards(&self) -> PathBuf {
        xdg::cache_home().join(filemar_core::APP_NAME).join("storyboards")
    }
}
