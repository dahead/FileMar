//! The plugins self-test's part for 26.5's requests about real files, with the fixture's providers for `.vfsdoc`
//! files (a plugin of API 0.9, so each request reaches a function of its own): the icon of the type in the size
//! asked; a thumbnail answered later from another thread; a preview that is a document and one that is an image;
//! the rows of a Properties section; the text of a file's tab, read again, and the plugin's error for a missing
//! file; the edited text saved and a save the plugin refuses.

use super::super::check::StepFn;
use super::plugins::State;
use super::plugins_vfs_list::{until, vfs};
use super::plugins_vfs_stream::{Line, Report};
use crate::plugins::providers::{self, About};
use filemar_plugin_host::client::{Answer, Text};
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use std::time::Duration;

const EXT: &str = "vfsdoc";

fn work(folder: &Path) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut check = |name: &'static str, ok: bool, detail: String| lines.push(Line::Check(name, ok, detail));
    let (doc, picture, missing) = (folder.join("a.vfsdoc"), folder.join("b.vfsdoc"), folder.join("none.vfsdoc"));
    let _ = std::fs::write(&doc, "first\nsecond");
    let _ = std::fs::write(&picture, "image");

    let never = || false;
    fn about(path: &Path) -> About<'_> {
        About::file(path, EXT, false)
    }
    let icon = providers::icon(EXT, 24).ok().flatten();
    let size = icon.as_ref().map(|i| (i.width, i.height, i.rgba.len()));
    check(
        "A plugin's icon of a file type comes in the size asked",
        size == Some((24, 24, 24 * 24 * 4)),
        format!("{size:?}"),
    );

    let thumbnail = providers::thumbnail(&about(&doc), 48, &never).ok().flatten();
    let got = thumbnail.as_ref().map(|i| (i.width, i.rgba.get(..4).map(<[u8]>::to_vec)));
    let ok = got == Some((48, Some(vec![40, 40, 200, 255])));
    check("A thumbnail a plugin answers later from another thread arrives", ok, format!("{got:?}"));

    let preview = providers::preview(&about(&doc), &never);
    let ok = match &preview {
        Some(Answer::Document { lines, wrap: true, caption }) => {
            let texts: Vec<&str> = lines.iter().flat_map(|l| l.spans.iter().map(|(text, _)| text.as_str())).collect();
            texts == ["vfs-preview", "first", "second"] && caption == "2 lines"
        }
        _ => false,
    };
    check("A plugin's preview that is a document names its provider and the file's lines", ok, format!("{preview:?}"));
    let preview = providers::preview(&about(&picture), &never);
    let ok = matches!(&preview, Some(Answer::Image { width: 8, height: 8, .. }));
    check("A plugin's preview that is an image", ok, format!("{preview:?}"));

    let sections = providers::properties(&about(&doc), &[doc.clone(), picture.clone()], &never);
    let rows = vec![("Bytes".to_owned(), "12".to_owned()), ("Items".to_owned(), "2".to_owned())];
    let ok = sections == [("VFS facts".to_owned(), rows)];
    check("A plugin's Properties section has its title and rows", ok, format!("{sections:?}"));

    let text = |answer: &Option<Answer>| match answer {
        Some(Answer::Text(Text { text, editable: true, caption })) => Some((text.clone(), caption.clone())),
        _ => None,
    };
    let (first, again) =
        (providers::viewer(&about(&doc), false, &never), providers::viewer(&about(&doc), true, &never));
    let ok = text(&first) == Some(("first\nsecond".into(), "read".into()))
        && text(&again) == Some(("first\nsecond".into(), "read again".into()));
    check("A plugin hands over the text of a file's tab, and again on reload", ok, format!("{first:?}, {again:?}"));
    let failed = providers::viewer(&about(&missing), false, &never);
    let ok = matches!(&failed, Some(Answer::Error(reason)) if reason.starts_with("Cannot read"));
    check("A plugin's error for a file it cannot read reaches filemar", ok, format!("{failed:?}"));

    let saved = providers::save(&about(&doc), "edited".into());
    let on_disk = std::fs::read_to_string(&doc).unwrap_or_default();
    check(
        "A plugin saves the text of a file's tab",
        saved == Some(Answer::Done) && on_disk == "edited",
        format!("{saved:?}, {on_disk:?}"),
    );
    let refused = providers::save(&about(&doc), "refuse".into());
    let on_disk = std::fs::read_to_string(&doc).unwrap_or_default();
    let ok = refused == Some(Answer::Error("Refused by the fixture".into())) && on_disk == "edited";
    check("A save the plugin refuses says why and leaves the file", ok, format!("{refused:?}, {on_disk:?}"));
    let _ = (std::fs::remove_file(doc), std::fs::remove_file(picture));
    lines
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|s, _| {
        let (report, folder): (Report, PathBuf) = (s.vfs_files.clone(), s.root.clone());
        crate::dialogs::spawn_worker("file request self-test", move || {
            let lines = work(&folder);
            *report.lock().unwrap_or_else(PoisonError::into_inner) = Some(lines);
        });
    }));
    v.push(until(Duration::from_secs(60), |s, _| s.vfs_files.lock().unwrap_or_else(PoisonError::into_inner).is_some()));
    v.push(vfs(|s, e| {
        let lines = s.vfs_files.lock().unwrap_or_else(PoisonError::into_inner).take();
        e.check("The checks of requests about files ran", lines.is_some(), "");
        for line in lines.unwrap_or_default() {
            match line {
                Line::Check(name, ok, detail) => e.check(name, ok, detail),
                Line::Note(text) => e.note(text),
            }
        }
    }));
}
