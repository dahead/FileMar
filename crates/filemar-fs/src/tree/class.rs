//! File classes: roughly what a file is, from its extension (the views color files by it).

use crate::listing::Ext;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileClass {
    Code,
    Document,
    Image,
    Audio,
    Video,
    Archive,
    Binary,
    Other,
}

impl FileClass {
    pub const ALL: [FileClass; 8] = [
        FileClass::Code,
        FileClass::Document,
        FileClass::Image,
        FileClass::Audio,
        FileClass::Video,
        FileClass::Archive,
        FileClass::Binary,
        FileClass::Other,
    ];

    /// The class of a file with the extension `ext`; a file without one is [`FileClass::Other`].
    pub fn of(ext: Option<&Ext>) -> FileClass {
        let Some(ext) = ext else { return FileClass::Other };
        match ext.as_str() {
            "rs" | "c" | "h" | "cpp" | "hpp" | "cc" | "cs" | "py" | "js" | "mjs" | "ts" | "tsx" | "jsx" | "go"
            | "java" | "kt" | "swift" | "rb" | "sh" | "bash" | "ps1" | "lua" | "zig" | "php" | "pl" | "sql"
            | "html" | "css" | "scss" | "vue" | "svelte" | "dart" | "scala" | "hs" | "ml" | "fs" | "ex" | "erl"
            | "nim" | "wgsl" | "glsl" => FileClass::Code,
            "md" | "txt" | "rst" | "pdf" | "doc" | "docx" | "odt" | "rtf" | "xls" | "xlsx" | "ods" | "ppt" | "pptx"
            | "odp" | "json" | "yaml" | "yml" | "toml" | "ini" | "cfg" | "conf" | "xml" | "csv" | "log" | "lock"
            | "po" | "pot" | "epub" | "mobi" | "azw3" | "tex" => FileClass::Document,
            "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" | "bmp" | "ico" | "tif" | "tiff" | "heic" | "avif"
            | "psd" | "xcf" | "raw" | "cr2" | "nef" => FileClass::Image,
            "mp3" | "wav" | "flac" | "ogg" | "opus" | "m4a" | "aac" | "wma" => FileClass::Audio,
            "mp4" | "mkv" | "webm" | "avi" | "mov" | "wmv" | "m4v" | "mpg" | "mpeg" => FileClass::Video,
            "zip" | "tar" | "gz" | "tgz" | "xz" | "bz2" | "zst" | "7z" | "rar" | "deb" | "rpm" | "iso" | "img"
            | "dmg" | "cab" | "msi" | "jar" | "apk" | "appimage" => FileClass::Archive,
            "so" | "dll" | "exe" | "bin" | "o" | "a" | "lib" | "rlib" | "rmeta" | "wasm" | "pdb" | "sys" | "elf"
            | "class" | "pyc" => FileClass::Binary,
            _ => FileClass::Other,
        }
    }
}
