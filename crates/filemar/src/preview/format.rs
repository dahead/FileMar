//! How a file is previewed, chosen once from its name ([`PreviewFormat`]): a picture, the contents of an archive, a
//! table, text of a known kind, or anything else. The one table of the extensions the preview knows is here.

use super::highlight::CommentStyle;
use super::loaded::Syntax;
use filemar_fs::archive::FolderFormat;
use filemar_fs::listing::Ext;

/// How the content of a file is previewed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PreviewFormat {
    /// A picture filemar's own decoder reads (else it is previewed like [`PreviewFormat::Other`]).
    Image,
    /// An archive that opens as a folder: its contents.
    Archive(FolderFormat),
    /// Text in rows of cells.
    Table(Separator),
    /// Text of a known kind: shown as text even when empty, never left to a system preview handler.
    Text(TextFormat),
    /// Anything else: a system preview handler, plain text if it reads as text, a thumbnail or a hex dump.
    Other,
}

/// What separates the cells of a row in a table file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Separator {
    Comma,
    Tab,
}

impl Separator {
    pub(super) fn char(self) -> char {
        match self {
            Separator::Comma => ',',
            Separator::Tab => '\t',
        }
    }
}

/// A kind of text file the preview styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextFormat {
    Plain,
    /// Pretty-printed when read whole.
    Json,
    Markdown,
    /// Source code with this comment style.
    Code(CommentStyle),
}

impl From<TextFormat> for Syntax {
    fn from(format: TextFormat) -> Syntax {
        match format {
            TextFormat::Plain => Syntax::Plain,
            TextFormat::Json => Syntax::Json,
            TextFormat::Markdown => Syntax::Markdown,
            TextFormat::Code(style) => Syntax::Code(style),
        }
    }
}

impl PreviewFormat {
    /// The format of a file named `name`; a name without an extension is plain text.
    pub(super) fn of_name(name: &str) -> PreviewFormat {
        if let Some(format) = FolderFormat::from_name(name) {
            return PreviewFormat::Archive(format);
        }
        match Ext::of_name(name) {
            None => PreviewFormat::Text(TextFormat::Plain),
            Some(ext) if filemar_platform::decodes_image(&ext) => PreviewFormat::Image,
            Some(ext) => Self::of_ext(&ext),
        }
    }

    fn of_ext(ext: &Ext) -> PreviewFormat {
        use CommentStyle::{Dashes, Hash, Markup, Slashes};
        let text = match ext.as_str() {
            "csv" => return PreviewFormat::Table(Separator::Comma),
            "tsv" => return PreviewFormat::Table(Separator::Tab),
            "txt" | "log" | "php" | "bat" | "cmd" | "lock" | "srt" => TextFormat::Plain,
            "json" | "jsonc" => TextFormat::Json,
            "md" | "markdown" => TextFormat::Markdown,
            "rs" | "c" | "h" | "cpp" | "hpp" | "cc" | "cs" | "java" | "kt" | "go" | "js" | "ts" | "tsx" | "jsx"
            | "swift" | "gradle" | "css" | "dart" | "scala" => TextFormat::Code(Slashes),
            "sh" | "bash" | "zsh" | "fish" | "py" | "rb" | "toml" | "yaml" | "yml" | "ps1" | "psm1" | "conf"
            | "cfg" | "ini" | "properties" | "env" | "gitignore" | "gitattributes" | "editorconfig" | "desktop"
            | "service" | "r" | "pl" | "nix" | "mk" | "cmake" => TextFormat::Code(Hash),
            "sql" | "lua" | "hs" => TextFormat::Code(Dashes),
            "xml" | "html" | "htm" | "svg" | "xaml" | "csproj" | "props" | "vue" => TextFormat::Code(Markup),
            _ => return PreviewFormat::Other,
        };
        PreviewFormat::Text(text)
    }

    /// Whether the file is shown as text by its kind, not by what its content reads as.
    pub(super) fn is_known_text(self) -> bool {
        match self {
            PreviewFormat::Table(_) | PreviewFormat::Text(_) => true,
            PreviewFormat::Image | PreviewFormat::Archive(_) | PreviewFormat::Other => false,
        }
    }
}
