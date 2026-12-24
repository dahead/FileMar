//! `ffmpeg` on macOS ([`FfmpegHost`]): an installed program, run without a sandbox; the storyboards are kept in the
//! cache folder `filemar/storyboards`.

use super::programs;
use crate::unix::ffmpeg::FfmpegHost;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) struct InstalledFfmpeg;

impl FfmpegHost for InstalledFfmpeg {
    fn installed(&self, program: &str) -> bool {
        programs::find(program).is_some()
    }

    fn reader(&self, program: &str, _input: &Path) -> Command {
        Command::new(programs::find(program).unwrap_or_else(|| PathBuf::from(program)))
    }

    fn storyboards(&self) -> PathBuf {
        dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join(filemar_core::APP_NAME).join("storyboards")
    }
}
