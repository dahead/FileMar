//! File classes of the landscape view: a block's color says roughly what a file is, from its extension.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

    /// The class of a file with the extension `ext` (without the dot, any case).
    pub fn of(ext: &str) -> FileClass {
        // Lowercase on the stack: every known extension is short.
        let mut buf = [0u8; 8];
        let bytes = ext.as_bytes();
        if bytes.is_empty() || bytes.len() > buf.len() {
            return FileClass::Other;
        }
        for (b, c) in buf.iter_mut().zip(bytes) {
            *b = c.to_ascii_lowercase();
        }
        match &buf[..bytes.len()] {
            b"rs" | b"c" | b"h" | b"cpp" | b"hpp" | b"cc" | b"cs" | b"py" | b"js" | b"mjs" | b"ts" | b"tsx"
            | b"jsx" | b"go" | b"java" | b"kt" | b"swift" | b"rb" | b"sh" | b"bash" | b"ps1" | b"lua" | b"zig"
            | b"php" | b"pl" | b"sql" | b"html" | b"css" | b"scss" | b"vue" | b"svelte" | b"dart" | b"scala"
            | b"hs" | b"ml" | b"fs" | b"ex" | b"erl" | b"nim" | b"wgsl" | b"glsl" => FileClass::Code,
            b"md" | b"txt" | b"rst" | b"pdf" | b"doc" | b"docx" | b"odt" | b"rtf" | b"xls" | b"xlsx" | b"ods"
            | b"ppt" | b"pptx" | b"odp" | b"json" | b"yaml" | b"yml" | b"toml" | b"ini" | b"cfg" | b"conf" | b"xml"
            | b"csv" | b"log" | b"lock" | b"po" | b"pot" | b"epub" | b"tex" => FileClass::Document,
            b"png" | b"jpg" | b"jpeg" | b"gif" | b"svg" | b"webp" | b"bmp" | b"ico" | b"tif" | b"tiff" | b"heic"
            | b"avif" | b"psd" | b"xcf" | b"raw" | b"cr2" | b"nef" => FileClass::Image,
            b"mp3" | b"wav" | b"flac" | b"ogg" | b"opus" | b"m4a" | b"aac" | b"wma" => FileClass::Audio,
            b"mp4" | b"mkv" | b"webm" | b"avi" | b"mov" | b"wmv" | b"m4v" | b"mpg" | b"mpeg" => FileClass::Video,
            b"zip" | b"tar" | b"gz" | b"tgz" | b"xz" | b"bz2" | b"zst" | b"7z" | b"rar" | b"deb" | b"rpm" | b"iso"
            | b"img" | b"dmg" | b"cab" | b"msi" | b"jar" | b"apk" | b"appimage" => FileClass::Archive,
            b"so" | b"dll" | b"exe" | b"bin" | b"o" | b"a" | b"lib" | b"rlib" | b"rmeta" | b"wasm" | b"pdb"
            | b"sys" | b"elf" | b"class" | b"pyc" => FileClass::Binary,
            _ => FileClass::Other,
        }
    }

    /// The class of the file named `name` (by its extension).
    pub fn of_name(name: &str) -> FileClass {
        match name.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() => FileClass::of(ext),
            _ => FileClass::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_case_does_not_matter() {
        assert_eq!(FileClass::of("JPG"), FileClass::Image);
    }

    #[test]
    fn unknown_extension_is_other() {
        assert_eq!(FileClass::of("qqq"), FileClass::Other);
    }

    #[test]
    fn dot_file_without_extension_is_other() {
        assert_eq!(FileClass::of_name(".bashrc"), FileClass::Other);
    }

    #[test]
    fn name_takes_the_last_extension() {
        assert_eq!(FileClass::of_name("a.tar.gz"), FileClass::Archive);
    }
}
