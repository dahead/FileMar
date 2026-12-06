//! Archive formats, recognized by the file name: ZIP and the tar family open as read-only folders, are extracted and
//! written ([`FolderFormat`]); 7z is only extracted (its solid blocks make browsing slow, so it is not opened as a
//! folder, and there is no 7z writer). The format is told from the name once, into [`ArchiveFile`] or the place inside
//! an archive; reading and writing archives is `archive`'s job.

use super::LocalPath;

/// Any archive format filemar knows: every one can be extracted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ArchiveFormat {
    /// It also opens as a folder and is written.
    Folder(FolderFormat),
    /// Extracted only, always whole.
    SevenZ,
}

/// A format whose archives open as read-only folders and that new archives are written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FolderFormat {
    Zip,
    Tar(TarCompression),
}

/// How the stream of a tar archive is compressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TarCompression {
    Plain,
    Gz,
    Xz,
    Zst,
}

const fn tar(compression: TarCompression) -> ArchiveFormat {
    ArchiveFormat::Folder(FolderFormat::Tar(compression))
}

/// Name endings, lowercase, longest first per format (`.tar.gz` before `.gz` would matter if `.gz` were one).
const ENDINGS: &[(&str, ArchiveFormat)] = &[
    (".zip", ArchiveFormat::Folder(FolderFormat::Zip)),
    (".tar", tar(TarCompression::Plain)),
    (".tar.gz", tar(TarCompression::Gz)),
    (".tgz", tar(TarCompression::Gz)),
    (".tar.xz", tar(TarCompression::Xz)),
    (".txz", tar(TarCompression::Xz)),
    (".tar.zst", tar(TarCompression::Zst)),
    (".tzst", tar(TarCompression::Zst)),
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

    /// The format, if archives of it open as folders.
    pub fn folder(self) -> Option<FolderFormat> {
        match self {
            ArchiveFormat::Folder(format) => Some(format),
            ArchiveFormat::SevenZ => None,
        }
    }
}

impl From<FolderFormat> for ArchiveFormat {
    fn from(format: FolderFormat) -> Self {
        ArchiveFormat::Folder(format)
    }
}

impl FolderFormat {
    /// The format of a name that opens as a folder.
    pub fn from_name(name: &str) -> Option<FolderFormat> {
        ArchiveFormat::from_name(name).and_then(ArchiveFormat::folder)
    }

    /// The usual name ending of an archive of this format (`.tar.gz`).
    pub fn extension(self) -> &'static str {
        match self {
            FolderFormat::Zip => ".zip",
            FolderFormat::Tar(TarCompression::Plain) => ".tar",
            FolderFormat::Tar(TarCompression::Gz) => ".tar.gz",
            FolderFormat::Tar(TarCompression::Xz) => ".tar.xz",
            FolderFormat::Tar(TarCompression::Zst) => ".tar.zst",
        }
    }
}

/// An archive file on this computer and its format.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ArchiveFile {
    pub path: LocalPath,
    pub format: ArchiveFormat,
}

impl ArchiveFile {
    /// `path` as an archive, if its name ends like one of a known format.
    pub fn of(path: LocalPath) -> Option<ArchiveFile> {
        let format = ArchiveFormat::from_name(&path.as_path().file_name()?.to_string_lossy())?;
        Some(ArchiveFile { path, format })
    }

    /// The name without its archive ending (`photos.tar.gz` -> `photos`): the name of the folder it is extracted
    /// into; `None` when nothing is left.
    pub fn stem(&self) -> Option<String> {
        let name = self.path.as_path().file_name()?.to_string_lossy();
        let (_, ending) = ArchiveFormat::of_name(&name)?;
        let stem = &name[..name.len() - ending];
        (!stem.is_empty()).then(|| stem.to_owned())
    }
}
