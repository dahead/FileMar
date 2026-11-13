//! filemar's Markdown plugin: a preview provider for `.md` and `.markdown` files. filemar draws the styled document
//! in the preview pane and in quick look; without the plugin it shows these files as plain text.

mod read;
mod render;

use filemar_plugin_api::{
    DocLine, Document, Host, LineStyle, Plugin, ProvideRequest, Provided, Provider, ProviderKind, SpanStyle,
};

/// The file is read up to this many bytes.
const MAX_BYTES: usize = 256 * 1024;
/// At most this many lines are shown.
const MAX_LINES: usize = 3000;

struct Markdown {
    host: Host,
}

impl Plugin for Markdown {
    fn load(host: Host) -> Result<Self, String> {
        let provider = Provider {
            id: "markdown",
            kind: ProviderKind::Preview,
            extensions: &["md", "markdown"],
            ..Provider::default()
        };
        host.register_provider(&provider).map_err(|e| e.to_string())?;
        Ok(Markdown { host })
    }

    fn provide(&mut self, request: &ProvideRequest<'_>) -> Option<Provided> {
        if request.kind != ProviderKind::Preview {
            return None;
        }
        let (text, mut truncated) = read::text(std::path::Path::new(request.path), MAX_BYTES).ok()?;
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
        Some(Provided::Document { document: Document { lines, wrap: true }, caption: String::new() })
    }
}

filemar_plugin_api::export_plugin!(Markdown);
