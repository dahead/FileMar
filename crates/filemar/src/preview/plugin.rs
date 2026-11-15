//! Previews from plugins: on the preview worker, a plugin that provides previews for the item's type is
//! asked first; its image or styled document is turned into what the preview draws.

use super::doc::{DocBuilder, LineStyle, TextDoc, Tok};
use super::load::{Loaded, image_loaded};
use crate::plugins::providers;
use filemar_plugin_api::abi::{
    LINE_BULLET, LINE_CODE, LINE_HEADING, LINE_MONO, LINE_QUOTE, SPAN_ACCENT, SPAN_CODE, SPAN_COMMENT, SPAN_KEYWORD,
    SPAN_NUMBER, SPAN_SECONDARY, SPAN_STRING,
};
use filemar_plugin_host::client::{Answer, DocLine};
use filemar_plugin_host::protocol::kinds::PROVIDER_PREVIEW;

/// The plugin's preview of the file, folder or node, if a plugin provides one for its type and hands one over;
/// `stop`: the selection moved on.
pub fn load(about: &providers::About, stop: &dyn Fn() -> bool) -> Option<Loaded> {
    if !providers::has(PROVIDER_PREVIEW, about) {
        return None;
    }
    match providers::preview(about, stop)? {
        Answer::Image { width, height, rgba } => {
            Some(image_loaded(filemar_platform::Image { width, height, rgba: rgba.0 }, None))
        }
        Answer::Document { lines, wrap, caption } => Some(Loaded::Text {
            doc: document(&lines, wrap),
            truncated: false,
            caption: (!caption.is_empty()).then_some(caption),
        }),
        _ => None,
    }
}

fn tok(style: u32) -> Tok {
    match style {
        SPAN_SECONDARY => Tok::Secondary,
        SPAN_ACCENT => Tok::Accent,
        SPAN_CODE => Tok::Code,
        SPAN_KEYWORD => Tok::Keyword,
        SPAN_STRING => Tok::Str,
        SPAN_NUMBER => Tok::Number,
        SPAN_COMMENT => Tok::Comment,
        _ => Tok::Text,
    }
}

/// The plugin's lines as the preview's styled lines.
pub(super) fn document(lines: &[DocLine], wrap: bool) -> TextDoc {
    let mut b = DocBuilder::new(LineStyle::Body);
    for line in lines {
        let level = u8::try_from(line.level).unwrap_or(8);
        let (style, code) = match line.style {
            LINE_MONO => (LineStyle::Mono, false),
            LINE_HEADING => (LineStyle::Heading(level.clamp(1, 6)), false),
            LINE_BULLET => (LineStyle::Bullet(level.min(8) * 2), false),
            LINE_QUOTE => (LineStyle::Quote, false),
            LINE_CODE => (LineStyle::Body, true),
            _ => (LineStyle::Body, false),
        };
        b.style(style);
        // A picture, converted to what GPUI draws; its spans are the caption below it.
        if let Some(image) = &line.image {
            let image =
                filemar_platform::Image { width: image.width, height: image.height, rgba: image.rgba.0.clone() };
            if let Loaded::Image { image, size, .. } = image_loaded(image, None) {
                b.picture(super::doc::Picture { image, size });
            }
        }
        if line.style == LINE_BULLET {
            b.push("•  ", Tok::Secondary);
        }
        for (text, span) in &line.spans {
            b.push(text, if code { Tok::CodeBlock } else { tok(*span) });
        }
        b.end_line();
    }
    b.finish(wrap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_lines_keep_their_styles() {
        let lines = vec![
            DocLine { style: LINE_HEADING, level: 1, spans: vec![("Title".into(), 0)], image: None },
            DocLine { style: LINE_BULLET, level: 1, spans: vec![("item".into(), SPAN_ACCENT)], image: None },
            DocLine { style: LINE_CODE, level: 0, spans: vec![("let x = 1;".into(), SPAN_KEYWORD)], image: None },
        ];
        let doc = document(&lines, true);
        assert_eq!(doc.lines[0].style, LineStyle::Heading(1));
        assert_eq!((doc.lines[1].style, doc.lines[1].text.as_ref()), (LineStyle::Bullet(2), "•  item"));
        assert_eq!(doc.lines[1].spans, [(5, Tok::Secondary), (4, Tok::Accent)]);
        assert_eq!(doc.lines[2].spans[0].1, Tok::CodeBlock);
    }

    #[test]
    fn a_picture_of_a_plugins_document_is_a_line_with_its_caption() {
        use filemar_plugin_host::client::DocImage;
        let image = DocImage { width: 2, height: 1, rgba: vec![9; 8].into() };
        let picture = DocLine {
            style: filemar_plugin_api::abi::LINE_IMAGE,
            level: 0,
            spans: vec![("A chart".into(), SPAN_SECONDARY)],
            image: Some(image),
        };
        let doc = document(&[picture, DocLine::default()], true);
        let shown = doc.lines[0].picture.as_ref().map(|p| p.size);
        assert_eq!((shown, doc.lines[0].text.as_ref(), doc.lines.len()), (Some((2, 1)), "A chart", 2));
        assert_eq!((doc.lines[1].picture.is_none(), doc.pictures().count()), (true, 1));
    }
}
