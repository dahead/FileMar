//! 26.5: requests about real files. The fixture registers a provider of every kind for files ending in `.vfsdoc`
//! and answers each request with its own function: an icon of the size asked, a thumbnail answered later from
//! another thread, a preview that is a document (an image for a file whose text starts with `image`), the rows
//! of a Properties section, the file's text for its tab (an error for a missing file) and saving it (refused
//! for the text `refuse`).

use filemar_plugin_api::{
    Answer, DocLine, Document, Error, Host, IconRequest, Image, LineStyle, Preview, PreviewRequest, PropertiesRequest,
    Provider, ProviderKind, SaveRequest, TabContent, Text, ThumbnailRequest, ViewerRequest,
};

const EXTENSIONS: &[&str] = &["vfsdoc"];

pub fn register(host: &Host) -> Result<(), Error> {
    let kinds = [
        ("vfs-icon", ProviderKind::Icon),
        ("vfs-thumbnail", ProviderKind::Thumbnail),
        ("vfs-preview", ProviderKind::Preview),
        ("vfs-facts", ProviderKind::Properties),
        ("vfs-tab", ProviderKind::Viewer),
    ];
    for (id, kind) in kinds {
        host.register_provider(&Provider { id, kind, title: "VFS facts", extensions: EXTENSIONS, folders: false })?;
    }
    Ok(())
}

/// A square of one color.
fn square(side: u32, rgba: [u8; 4]) -> Image {
    Image { width: side, height: side, rgba: rgba.repeat((side * side) as usize) }
}

pub fn icon(request: &IconRequest<'_>) -> Answer<Image> {
    Answer::Now(square(request.pixels.clamp(1, 64), [200, 40, 40, 255]))
}

pub fn thumbnail(host: &Host, request: &ThumbnailRequest<'_>) -> Answer<Image> {
    let (host, job, side) = (*host, request.job, request.pixels.clamp(1, 64));
    std::thread::spawn(move || {
        let _ = host.answer_image(job, &square(side, [40, 40, 200, 255]));
    });
    Answer::Later
}

pub fn preview(request: &PreviewRequest<'_>) -> Answer<Preview> {
    let text = match std::fs::read_to_string(request.path) {
        Ok(text) => text,
        Err(e) => return Answer::Error(e.to_string()),
    };
    if text.starts_with("image") {
        return Answer::Now(Preview::Image(square(8, [40, 200, 40, 255])));
    }
    let mut lines = vec![DocLine::new(LineStyle::Heading(1), request.provider)];
    lines.extend(text.lines().map(|line| DocLine::new(LineStyle::Body, line)));
    let caption = format!("{} lines", text.lines().count());
    Answer::Now(Preview::Document { document: Document { lines, wrap: true }, caption })
}

pub fn properties(request: &PropertiesRequest<'_>) -> Answer<Vec<(String, String)>> {
    let bytes = std::fs::metadata(request.path).map(|m| m.len()).unwrap_or_default();
    Answer::Now(vec![("Bytes".into(), bytes.to_string()), ("Items".into(), request.paths.len().to_string())])
}

pub fn viewer(request: &ViewerRequest<'_>) -> Answer<TabContent> {
    match std::fs::read_to_string(request.path) {
        Ok(text) => {
            let caption = if request.refresh { "read again" } else { "read" };
            Answer::Now(TabContent::Text(Text { text, editable: true, caption: caption.into() }))
        }
        Err(e) => Answer::Error(format!("Cannot read: {e}")),
    }
}

pub fn save(request: &SaveRequest<'_>) -> Answer<()> {
    if request.text == "refuse" {
        return Answer::Error("Refused by the fixture".into());
    }
    match std::fs::write(request.path, request.text) {
        Ok(()) => Answer::Now(()),
        Err(e) => Answer::Error(e.to_string()),
    }
}
