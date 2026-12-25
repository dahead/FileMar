//! What the adapters share, free of `#[cfg]`: running programs, failures, the process' temporary folder (its
//! system part comes in as [`temp_dir::TempRules`]), moving to the trash through the `trash` crate, own image thumbnails, the
//! sync clients' folders, "This PC", finding programs, the `Exec` values of freedesktop entries and the videos'
//! stills kept on disk.

pub(crate) mod cloud_clients;
pub(crate) mod cloud_sources;
mod error;
pub(crate) mod exec_line;
mod failure;
pub(crate) mod image_util;
mod process;
pub(crate) mod programs;
pub(crate) mod storyboard_cache;
pub(crate) mod temp_dir;
pub(crate) mod thumbnail;
pub(crate) mod virtual_folders;

pub use error::PlatformError;
pub use exec_line::{ExecArg, ExecCode, ExecLine, ExecPiece, FieldCode};
pub use failure::{
    DiagnosticSink, ElevationFailure, Offered, OpenFailure, PlatformFailure, Unwritten, log_to, on_failure, unsupported,
};
pub(crate) use failure::{diagnostic, report};
pub use image_util::decode as decode_image;
pub(crate) use process::capture;
pub use thumbnail::{decodes_image, image_thumbnail};
