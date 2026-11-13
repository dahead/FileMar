//! filemar's Markdown viewer plugin: a viewer provider (API 0.7) for `.md` and `.markdown` files. filemar opens a tab
//! for a Markdown file whose path is entered in the address bar and draws the styled document this plugin hands over,
//! read-only. The renderer and the reader are the ones of the Markdown preview plugin (`plugins/markdown`), copied so
//! each package stands alone.

mod read;
mod render;

use filemar_plugin_api::{
    DocLine, Document, Host, LineStyle, Plugin, ProvideReason, ProvideRequest, Provided, Provider, ProviderKind,
    SpanStyle,
};

/// The file is read up to this many bytes.
const MAX_BYTES: usize = 4 << 20;
/// At most this many lines are shown (filemar takes documents of up to 20,000 lines, the note included).
const MAX_LINES: usize = 19_990;

struct MarkdownViewer {
    host: Host,
}

impl Plugin for MarkdownViewer {
    fn load(host: Host) -> Result<Self, String> {
        let viewer = Provider {
            id: "markdown",
            kind: ProviderKind::Viewer,
            extensions: &["md", "markdown"],
            ..Provider::default()
        };
        host.register_provider(&viewer).map_err(|e| e.to_string())?;
        Ok(MarkdownViewer { host })
    }

    fn provide(&mut self, request: &ProvideRequest<'_>) -> Option<Provided> {
        // Read-only: filemar never offers saving, so a save request gets no answer.
        if request.kind != ProviderKind::Viewer || request.reason == Some(ProvideReason::Save) {
            return None;
        }
        let (text, mut truncated) = match read::text(std::path::Path::new(request.path), MAX_BYTES) {
            Ok(read) => read,
            Err(e) => {
                let message = self.host.translate("The file cannot be read: {}").replacen("{}", &e.to_string(), 1);
                return Some(Provided::Error(message));
            }
        };
        let mut lines = render::markdown(&text);
        if lines.len() > MAX_LINES {
            lines.truncate(MAX_LINES);
            truncated = true;
        }
        if truncated {
            let note = self.host.translate("Only the beginning of the file is shown.");
            lines.push(DocLine::default());
            lines.push(DocLine { style: LineStyle::Body, spans: vec![(note, SpanStyle::Secondary)] });
        }
        let caption = self.host.translate("Markdown · read-only");
        Some(Provided::Document { document: Document { lines, wrap: true }, caption })
    }
}

filemar_plugin_api::export_plugin!(MarkdownViewer);
