//! filemar's text editor plugin: a viewer provider (API 0.7) for `.txt` files. filemar opens a tab for a text file
//! whose path is entered in the address bar and hosts the editor; this plugin reads the file (UTF-8 or Latin-1, with
//! or without a byte order mark, Windows or Unix line breaks), hands over its text as editable, and writes the edited
//! text back in the same format when the user saves.

mod format;

use filemar_plugin_api::{Host, Plugin, ProvideReason, ProvideRequest, Provided, Provider, ProviderKind, abi};
use format::Format;
use std::collections::HashMap;
use std::io::Read as _;

/// Files up to this size are read whole and can be edited; of a larger one only the beginning is shown, read-only.
/// Half of what filemar takes: Latin-1 text grows when it becomes UTF-8.
const MAX_FILE: u64 = (abi::TEXT_MAX_BYTES / 2) as u64;

struct TextEditor {
    host: Host,
    /// The format each opened file was read in, so saving writes it the same way.
    formats: HashMap<String, Format>,
}

impl Plugin for TextEditor {
    fn load(host: Host) -> Result<Self, String> {
        let viewer = Provider { id: "text", kind: ProviderKind::Viewer, extensions: &["txt"], ..Provider::default() };
        host.register_provider(&viewer).map_err(|e| e.to_string())?;
        Ok(TextEditor { host, formats: HashMap::new() })
    }

    fn provide(&mut self, request: &ProvideRequest<'_>) -> Option<Provided> {
        if request.kind != ProviderKind::Viewer {
            return None;
        }
        Some(match request.reason {
            Some(ProvideReason::Save) => self.save(request.path, request.text),
            _ => self.open(request.path),
        })
    }
}

impl TextEditor {
    /// `text` in filemar's language with `{}` replaced by `args` in turn.
    fn text(&self, text: &str, args: &[&str]) -> String {
        args.iter().fold(self.host.translate(text), |out, arg| out.replacen("{}", arg, 1))
    }

    fn open(&mut self, path: &str) -> Provided {
        let read = || -> std::io::Result<(Vec<u8>, bool)> {
            let file = std::fs::File::open(path)?;
            let len = file.metadata()?.len();
            let mut bytes = Vec::with_capacity(len.min(MAX_FILE) as usize);
            file.take(MAX_FILE).read_to_end(&mut bytes)?;
            Ok((bytes, len > MAX_FILE))
        };
        let (bytes, cut) = match read() {
            Ok(read) => read,
            Err(e) => return Provided::Error(self.text("The file cannot be read: {}", &[&e.to_string()])),
        };
        let (text, format) = format::decode(&bytes, cut);
        self.formats.insert(path.to_owned(), format);
        let mut caption = format::describe(format).map(|part| self.host.translate(part)).join(" · ");
        if cut {
            caption = self.text("{} · Only the beginning of the file is shown; it is too large to edit.", &[&caption]);
        }
        Provided::Text { text, editable: !cut, caption }
    }

    fn save(&mut self, path: &str, text: &str) -> Provided {
        // Opened before this plugin started (a restart): the format of the file as it is now.
        let format = match self.formats.get(path) {
            Some(format) => *format,
            None => std::fs::read(path).map(|bytes| format::decode(&bytes, false).1).unwrap_or_default(),
        };
        let bytes = match format::encode(text, format) {
            Ok(bytes) => bytes,
            Err(c) => {
                let what = format!("“{c}”");
                return Provided::Error(self.text("{} cannot be saved in the file's encoding (Latin-1).", &[&what]));
            }
        };
        // Written in place, not through a new file: the file keeps its permissions, owner, links and attributes.
        match std::fs::write(path, bytes) {
            Ok(()) => Provided::Saved,
            Err(e) => Provided::Error(self.text("The file could not be saved: {}", &[&e.to_string()])),
        }
    }
}

filemar_plugin_api::export_plugin!(TextEditor);

#[cfg(test)]
mod tests {
    use super::format::{Format, decode, encode};

    #[test]
    fn a_file_saved_in_its_own_format_keeps_its_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, b"one\r\ntwo\r\n").unwrap();
        let (text, format) = decode(&std::fs::read(&path).unwrap(), false);
        assert_eq!(format, Format { crlf: true, ..Format::default() });
        std::fs::write(&path, encode(&format!("{text}three\n"), format).unwrap()).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"one\r\ntwo\r\nthree\r\n");
    }
}
