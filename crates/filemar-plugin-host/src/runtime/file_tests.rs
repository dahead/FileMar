//! API 0.9's requests about files through the runtime: each request reaches its function and takes its answers
//! only, a refused request ends without one, and a plugin of API 0.8 is asked the same through `provide`.

use super::tests::{exchange, load};
use super::*;
use crate::protocol::{Answer, DocLine, FileAsk, LoadSpec};
use filemar_plugin_api::abi::{FmHostApi, FmPluginApi, FmStatus, LINE_HEADING, TEXT_MAX_BYTES};
use filemar_plugin_api::{
    Answer as SdkAnswer, DocLine as SdkLine, Document, Error, Host, IconRequest, Image, LineStyle, Plugin, Preview,
    PreviewRequest, PropertiesRequest, ProvideReason, ProvideRequest, Provided, ProviderKind, SaveRequest, TabContent,
    Text, ThumbnailRequest, ViewerRequest,
};
use std::path::Path;

struct Files {
    host: Host,
}

fn image(side: u32) -> Image {
    Image { width: side, height: side, rgba: vec![9; (side * side * 4) as usize] }
}

impl Plugin for Files {
    fn load(host: Host) -> Result<Self, String> {
        Ok(Files { host })
    }

    fn icon(&mut self, request: &IconRequest<'_>) -> SdkAnswer<Image> {
        if request.extension == "md" { SdkAnswer::Now(image(request.pixels)) } else { SdkAnswer::Refused }
    }

    /// Answers later, after an answer of another request's kind and an image with too few pixels were refused.
    fn thumbnail(&mut self, request: &ThumbnailRequest<'_>) -> SdkAnswer<Image> {
        let text = self.host.answer_text(request.job, &Text::default());
        let short = self.host.answer_image(request.job, &Image { width: 2, height: 2, rgba: vec![0; 4] });
        let refused = Err(Error(FmStatus::INVALID_ARGUMENT));
        let side = if text == refused && short == refused { 2 } else { 1 };
        match self.host.answer_image(request.job, &image(side)) {
            Ok(()) => SdkAnswer::Later,
            Err(e) => SdkAnswer::Error(e.to_string()),
        }
    }

    fn preview(&mut self, request: &PreviewRequest<'_>) -> SdkAnswer<Preview> {
        if request.path.ends_with(".png") {
            return SdkAnswer::Now(Preview::Image(image(1)));
        }
        let document = Document { lines: vec![SdkLine::new(LineStyle::Heading(2), request.path)], wrap: true };
        SdkAnswer::Now(Preview::Document { document, caption: "1 line".into() })
    }

    fn properties(&mut self, request: &PropertiesRequest<'_>) -> SdkAnswer<Vec<(String, String)>> {
        SdkAnswer::Now(vec![("Item".into(), request.path.into()), ("Items".into(), request.paths.len().to_string())])
    }

    fn viewer(&mut self, request: &ViewerRequest<'_>) -> SdkAnswer<TabContent> {
        let text = |text: String| TabContent::Text(Text { text, editable: true, caption: "UTF-8".into() });
        match request.path {
            "/broken.txt" => SdkAnswer::Error("Cannot read".into()),
            "/huge.txt" => SdkAnswer::Now(text("x".repeat(TEXT_MAX_BYTES + 1))),
            "/doc.txt" => SdkAnswer::Now(TabContent::Document { document: Document::default(), caption: "c".into() }),
            path => SdkAnswer::Now(text(format!("{path}, refresh: {}", request.refresh))),
        }
    }

    fn save(&mut self, request: &SaveRequest<'_>) -> SdkAnswer<()> {
        if request.text == "full disk" { SdkAnswer::Error("Disk full".into()) } else { SdkAnswer::Now(()) }
    }

    /// What a plugin of API 0.8 is asked instead.
    fn provide(&mut self, request: &ProvideRequest<'_>) -> Option<Provided> {
        match (request.kind, request.reason) {
            (ProviderKind::Viewer, Some(ProvideReason::Save)) => Some(Provided::Saved),
            (ProviderKind::Viewer, _) => Some(Provided::Text {
                text: format!("0.8: {} ({})", request.path, request.extension),
                editable: false,
                caption: String::new(),
            }),
            (ProviderKind::Thumbnail, _) => Some(Provided::Rows(Vec::new())),
            _ => None,
        }
    }
}

unsafe extern "C" fn files_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Files>(host) }
}

/// The linked test plugins of this file, by library name.
pub(super) fn linked(path: &Path) -> Option<Module> {
    (path == Path::new("files")).then(|| Module::linked(files_init))
}

/// Loads the plugin as one of API 0.`minor`.
fn load_as(minor: u16, storage: &Path) -> ToHost {
    match load(1, "files", storage) {
        ToHost::Load(spec) => ToHost::Load(LoadSpec { api_minor: minor, ..spec }),
        other => other,
    }
}

fn ask(call: u64, ask: FileAsk) -> ToHost {
    ToHost::AskFile { call, plugin: 1, ask }
}

/// The answer the job `call` got, and whether the plugin took its request.
fn outcome(sent: &[FromHost], call: u64) -> (Option<&Answer>, bool) {
    let answer = sent.iter().find_map(|m| match m {
        FromHost::JobAnswer { job, answer, done: true, .. } if *job == call => Some(answer),
        _ => None,
    });
    (answer, sent.contains(&FromHost::Asked { call, taken: true }))
}

#[test]
fn each_request_about_a_file_reaches_its_function_and_takes_its_answers() {
    let storage = tempfile::tempdir().unwrap();
    let p = || "p".to_owned();
    let viewer = |path: &str, refresh| FileAsk::Viewer { provider: p(), path: path.into(), refresh };
    let save = |text: &str| FileAsk::Save { provider: p(), path: "/a.txt".into(), text: text.into() };
    let sent = exchange(&[
        load_as(9, storage.path()),
        ask(3, FileAsk::Icon { provider: p(), extension: "md".into(), pixels: 2 }),
        ask(4, FileAsk::Icon { provider: p(), extension: "rs".into(), pixels: 2 }),
        ask(5, FileAsk::Thumbnail { provider: p(), path: "/a.png".into(), pixels: 64 }),
        ask(6, FileAsk::Preview { provider: p(), path: "/a.png".into() }),
        ask(7, FileAsk::Preview { provider: p(), path: "/a.md".into() }),
        ask(8, FileAsk::Properties { provider: p(), path: "/a.md".into(), paths: vec!["/a.md".into(), "/b".into()] }),
        ask(9, viewer("/a.txt", true)),
        ask(10, viewer("/broken.txt", false)),
        ask(11, viewer("/huge.txt", false)),
        ask(12, viewer("/doc.txt", false)),
        ask(13, save("new")),
        ask(14, save("full disk")),
    ]);
    let image =
        |side: u32| Answer::Image { width: side, height: side, rgba: vec![9; (side * side * 4) as usize].into() };
    assert_eq!(outcome(&sent, 3), (Some(&image(2)), true));
    assert_eq!(outcome(&sent, 4), (None, false), "a refused request has no answer");
    assert_eq!(outcome(&sent, 5), (Some(&image(2)), true), "a text and a short image were refused first");
    assert_eq!(outcome(&sent, 6), (Some(&image(1)), true));
    let line = DocLine { style: LINE_HEADING, level: 2, spans: vec![("/a.md".into(), 0)], image: None };
    let document = Answer::Document { lines: vec![line], wrap: true, caption: "1 line".into() };
    assert_eq!(outcome(&sent, 7), (Some(&document), true));
    let rows = Answer::Rows(vec![("Item".into(), "/a.md".into()), ("Items".into(), "2".into())]);
    assert_eq!(outcome(&sent, 8), (Some(&rows), true));
    let text = Answer::Text(Text { text: "/a.txt, refresh: true".into(), editable: true, caption: "UTF-8".into() });
    assert_eq!(outcome(&sent, 9), (Some(&text), true));
    assert_eq!(outcome(&sent, 10), (Some(&Answer::Error("Cannot read".into())), true));
    assert_eq!(outcome(&sent, 11).0, None, "a text over the limit is refused");
    let empty = Answer::Document { lines: Vec::new(), wrap: false, caption: "c".into() };
    assert_eq!(outcome(&sent, 12), (Some(&empty), true));
    assert_eq!(outcome(&sent, 13), (Some(&Answer::Done), true));
    assert_eq!(outcome(&sent, 14), (Some(&Answer::Error("Disk full".into())), true));
}

#[test]
fn a_plugin_of_api_08_answers_requests_about_files_through_provide() {
    let storage = tempfile::tempdir().unwrap();
    let p = || "p".to_owned();
    let sent = exchange(&[
        load_as(8, storage.path()),
        ask(3, FileAsk::Viewer { provider: p(), path: "/a/B.TXT".into(), refresh: false }),
        ask(4, FileAsk::Save { provider: p(), path: "/a.txt".into(), text: "new".into() }),
        ask(5, FileAsk::Preview { provider: p(), path: "/a.md".into() }),
        ask(6, FileAsk::Thumbnail { provider: p(), path: "/a.png".into(), pixels: 64 }),
    ]);
    let text = Answer::Text(Text { text: "0.8: /a/B.TXT (txt)".into(), editable: false, caption: String::new() });
    assert_eq!(outcome(&sent, 3), (Some(&text), true));
    assert_eq!(outcome(&sent, 4), (Some(&Answer::Done), true));
    assert_eq!(outcome(&sent, 5), (None, false), "a provider that hands over nothing");
    assert_eq!(outcome(&sent, 6), (None, false), "rows are no thumbnail");
}
