//! Archive formats, recognized by the file name: ZIP and the tar family open as read-only folders and can be
//! extracted; 7z can be extracted (its solid blocks make browsing slow, so it is not opened as a folder).

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    Tar,
    TarGz,
    TarXz,
    TarZst,
    SevenZ,
}

/// Name endings, lowercase, longest first per format (`.tar.gz` before `.gz` would matter if `.gz` were one).
const ENDINGS: &[(&str, ArchiveFormat)] = &[
    (".zip", ArchiveFormat::Zip),
    (".tar", ArchiveFormat::Tar),
    (".tar.gz", ArchiveFormat::TarGz),
    (".tgz", ArchiveFormat::TarGz),
    (".tar.xz", ArchiveFormat::TarXz),
    (".txz", ArchiveFormat::TarXz),
    (".tar.zst", ArchiveFormat::TarZst),
    (".tzst", ArchiveFormat::TarZst),
    (".7z", ArchiveFormat::SevenZ),
];

impl ArchiveFormat {
    /// The format a file name stands for (case-insensitive), with the length of its ending.
    fn of_name(name: &str) -> Option<(ArchiveFormat, usize)> {
        ENDINGS.iter().find_map(|&(ending, format)| {
            let n = ending.len();
            let matches = name.len() > n && name.is_char_boundary(name.len() - n);
            (matches && name[name.len() - n..].eq_ignore_ascii_case(ending)).then_some((format, n))
        })
    }

    /// The format of an archive file name (`a.tar.gz`), any supported one.
    pub fn from_name(name: &str) -> Option<ArchiveFormat> {
        Self::of_name(name).map(|(f, _)| f)
    }

    /// The format of a name that opens as a folder (every format but 7z).
    pub fn browsable(name: &str) -> Option<ArchiveFormat> {
        Self::from_name(name).filter(|f| *f != ArchiveFormat::SevenZ)
    }

    /// The usual name ending of an archive of this format (`.tar.gz`).
    pub fn extension(self) -> &'static str {
        match self {
            ArchiveFormat::Zip => ".zip",
            ArchiveFormat::Tar => ".tar",
            ArchiveFormat::TarGz => ".tar.gz",
            ArchiveFormat::TarXz => ".tar.xz",
            ArchiveFormat::TarZst => ".tar.zst",
            ArchiveFormat::SevenZ => ".7z",
        }
    }

    /// The name without its archive ending (`photos.tar.gz` -> `photos`): the folder "Extract here" creates.
    pub fn stem(name: &str) -> &str {
        Self::of_name(name).map_or(name, |(_, n)| &name[..name.len() - n])
    }

    /// The decompressed tar stream of a tar-family archive.
    pub(super) fn tar_stream(self, archive: &Path) -> io::Result<Box<dyn Read>> {
        let file = BufReader::with_capacity(256 * 1024, File::open(archive)?);
        Ok(match self {
            ArchiveFormat::Tar => Box::new(file),
            ArchiveFormat::TarGz => Box::new(flate2::read::MultiGzDecoder::new(file)),
            ArchiveFormat::TarXz => Box::new(lzma_rust2::XzReader::new(file, true)),
            ArchiveFormat::TarZst => Box::new(ruzstd::decoding::StreamingDecoder::new(file).map_err(io::Error::other)?),
            ArchiveFormat::Zip | ArchiveFormat::SevenZ => {
                return Err(io::Error::other("not a tar archive"));
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_endings_are_recognized() {
        assert_eq!(ArchiveFormat::from_name("A.TAR.GZ"), Some(ArchiveFormat::TarGz));
    }

    #[test]
    fn seven_zip_does_not_open_as_a_folder() {
        assert_eq!(ArchiveFormat::browsable("a.7z"), None);
    }

    #[test]
    fn a_bare_ending_is_no_archive() {
        assert_eq!(ArchiveFormat::from_name(".zip"), None);
    }

    #[test]
    fn the_stem_drops_the_whole_ending() {
        assert_eq!(ArchiveFormat::stem("photos.tar.zst"), "photos");
    }
}
