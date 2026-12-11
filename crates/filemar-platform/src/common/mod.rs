//! What both adapters share, free of `#[cfg]`: running programs, failures, the process' temporary folder (its
//! system part comes in as [`temp_dir::TempRules`]), the trash through the `trash` crate, own image thumbnails, the
//! sync clients' folders, "This PC", finding programs, the `Exec` values of freedesktop entries and the video area of
//! a system without a decoder.

pub(crate) mod cloud_clients;
mod error;
mod exec_line;
mod failure;
pub(crate) mod image_util;
pub(crate) mod no_videos;
mod process;
pub(crate) mod programs;
pub(crate) mod temp_dir;
pub(crate) mod thumbnail;
pub(crate) mod trash;
pub(crate) mod trash_folder;
pub(crate) mod virtual_folders;

pub use error::PlatformError;
pub use exec_line::{ExecArg, ExecCode, ExecLine, ExecPiece, FieldCode};
pub use failure::{DiagnosticSink, Offered, OpenFailure, PlatformFailure, Unwritten, log_to, on_failure, unsupported};
pub(crate) use failure::{diagnostic, report};
pub use image_util::decode as decode_image;
pub(crate) use process::capture;
pub use thumbnail::{decodes_image, image_thumbnail};
