//! filemar's code and data preview plugin: preview providers for source code (syntax highlighting), JSON
//! (pretty-printed and colored), CSV / TSV (aligned tables), ZIP files (their contents) and common binary formats (a
//! hex dump). filemar draws the documents in the preview pane and in quick look; without the plugin it shows code,
//! JSON and tables as plain text and has no preview for binary files.

mod binary;
mod doc;
mod highlight;
mod json;
mod read;
mod table;

use filemar_plugin_api::{
    Answer, DocLine, Document, FileTypes, Host, LineStyle, Plugin, Preview, PreviewRequest, SpanStyle,
};
use std::path::Path;

/// A text file is read up to this many bytes, and at most this many lines are shown.
const MAX_BYTES: usize = 256 * 1024;
const MAX_LINES: usize = 3000;

/// Binary formats shown as a hex dump (types with a system preview, such as images or PDF, are left to filemar).
const HEX_EXTENSIONS: &[&str] =
    &["bin", "dat", "o", "obj", "a", "lib", "so", "class", "pyc", "wasm", "db", "sqlite", "dmp"];

struct CodePreview {
    host: Host,
}

impl Plugin for CodePreview {
    fn load(host: Host) -> Result<Self, String> {
        let mut extensions: Vec<&str> = vec!["json", "csv", "tsv", "zip"];
        extensions.extend(highlight::extensions().filter(|e| !extensions.contains(e)).collect::<Vec<_>>());
        extensions.extend_from_slice(HEX_EXTENSIONS);
        let types = FileTypes { id: "code", extensions: &extensions };
        host.register_preview_provider(&types, false).map_err(|e| e.to_string())?;
        Ok(CodePreview { host })
    }

    fn preview(&mut self, request: &PreviewRequest<'_>) -> Answer<Preview> {
        let path = Path::new(request.path);
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
        let (lines, wrap, caption) = match ext.as_str() {
            "zip" => self.zip(path),
            ext if HEX_EXTENSIONS.contains(&ext) => self.hex(path),
            // Binary content: filemar decides what to show.
            ext => match self.text(path, ext) {
                Some(text) => text,
                None => return Answer::Refused,
            },
        };
        Answer::Now(Preview::Document { document: Document { lines, wrap }, caption })
    }
}

impl CodePreview {
    /// Source code, JSON or a table; `None` for binary content (filemar decides what to show).
    fn text(&self, path: &Path, ext: &str) -> Option<(Vec<DocLine>, bool, String)> {
        let (text, truncated) = match read::text(path, MAX_BYTES) {
            Ok(text) => text?,
            Err(e) => return Some(self.failure("Cannot read the file: {}", &e.to_string())),
        };
        let separator = match ext {
            "csv" => Some(','),
            "tsv" => Some('\t'),
            _ => None,
        };
        if let Some(separator) = separator {
            let t = table::table(&text, separator);
            let caption = self.tf("{} rows, {} columns", &[&t.rows.to_string(), &t.columns.to_string()]);
            return Some(self.with_note(t.lines, truncated || t.cut, false, caption));
        }
        let is_json = ext == "json" || ext == "jsonc";
        // Only a whole file can be pretty-printed; JSON with comments stays as it is.
        let pretty = if is_json && !truncated { json::pretty(&text) } else { None };
        let (text, cut) = limit_lines(pretty.as_deref().unwrap_or(&text));
        let lines = if is_json { json::colored(text) } else { highlight::code(text, highlight::style_of(ext)?) };
        Some(self.with_note(lines, truncated || cut, true, String::new()))
    }

    fn zip(&self, path: &Path) -> (Vec<DocLine>, bool, String) {
        let (unit, mark) = (self.host.translate("bytes"), self.decimal_mark());
        match binary::zip(path, &|n| binary::size_human(n, &unit, mark)) {
            Ok(dump) => {
                let size = binary::size_human(dump.bytes, &unit, mark);
                let caption = self.tf("ZIP file: {} files, {} unpacked", &[&dump.files.to_string(), &size]);
                self.with_note(dump.lines, dump.cut, true, caption)
            }
            Err(e) => self.failure("Cannot read the ZIP file: {}", &e),
        }
    }

    fn hex(&self, path: &Path) -> (Vec<DocLine>, bool, String) {
        match binary::hex(path) {
            Ok(dump) => {
                let size = binary::size_human(dump.bytes, &self.host.translate("bytes"), self.decimal_mark());
                let caption = self.tf("Binary file, {}", &[&size]);
                self.with_note(dump.lines, dump.cut, false, caption)
            }
            Err(e) => self.failure("Cannot read the file: {}", &e.to_string()),
        }
    }

    /// The document, with the note that only the beginning is shown when something was left out.
    fn with_note(
        &self,
        mut lines: Vec<DocLine>,
        cut: bool,
        wrap: bool,
        caption: String,
    ) -> (Vec<DocLine>, bool, String) {
        if cut {
            doc::note(&mut lines, self.host.translate("Only the beginning of the file is shown."));
        }
        (lines, wrap, caption)
    }

    fn failure(&self, text: &str, error: &str) -> (Vec<DocLine>, bool, String) {
        let line = DocLine {
            style: LineStyle::Body,
            spans: vec![(self.tf(text, &[error]), SpanStyle::Secondary)],
            image: None,
        };
        (vec![line], true, String::new())
    }

    /// `text` translated, its `{}` replaced by `args` in turn.
    fn tf(&self, text: &str, args: &[&str]) -> String {
        args.iter().fold(self.host.translate(text), |out, arg| out.replacen("{}", arg, 1))
    }

    /// The decimal mark of filemar's language.
    fn decimal_mark(&self) -> char {
        if self.host.language().starts_with("de") { ',' } else { '.' }
    }
}

/// At most [`MAX_LINES`] lines of `text`, and whether lines were left out.
fn limit_lines(text: &str) -> (&str, bool) {
    match text.match_indices('\n').nth(MAX_LINES - 1) {
        Some((pos, _)) => (&text[..pos], true),
        None => (text, false),
    }
}

filemar_plugin_api::export_plugin!(CodePreview);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_lines_cuts_after_max_lines() {
        let long = "x\n".repeat(MAX_LINES + 5);
        let (text, cut) = limit_lines(&long);
        assert!(cut);
        assert_eq!(text.lines().count(), MAX_LINES);
        assert_eq!(limit_lines("a\nb\n"), ("a\nb\n", false));
    }
}
