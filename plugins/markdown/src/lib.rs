//! filemar's Markdown plugin for `.md` and `.markdown` files: a preview provider (preview pane and quick look) and a
//! viewer provider (the file's own tab, read-only, opened from the address bar or the context menu entry "Open in
//! new tab"). Both hand over the same styled document; the tab reads more of the file. Without the plugin filemar
//! shows Markdown as plain text.

mod doc;
mod read;
mod render;

use filemar_plugin_api::{
    Answer, Command, FileTypes, Host, Invocation, MenuEntry, MenuPlace, NavTarget, Plugin, Preview, PreviewRequest,
    TabContent, ViewerRequest,
};
use std::path::Path;

const EXTENSIONS: &[&str] = &["md", "markdown"];
const OPEN_TAB: &str = "open-tab";

struct Markdown {
    host: Host,
}

impl Plugin for Markdown {
    fn load(host: Host) -> Result<Self, String> {
        register(&host).map_err(|e| e.to_string())?;
        Ok(Markdown { host })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        if invocation.command() != OPEN_TAB {
            return Err(format!("unknown command {:?}", invocation.command()));
        }
        let mut opened = false;
        for path in invocation.selection().filter(|path| is_markdown(path)) {
            opened = true;
            if let Err(e) = self.host.navigate(path, NavTarget::NewTab, None) {
                let message = self.host.translate("{} cannot be opened in a new tab: {}");
                self.host.show_status(&message.replacen("{}", path, 1).replacen("{}", &e.to_string(), 1), true);
            }
        }
        if !opened {
            self.host.show_status(&self.host.translate("No Markdown file is selected."), true);
        }
        Ok(())
    }

    fn preview(&mut self, request: &PreviewRequest<'_>) -> Answer<Preview> {
        match doc::build(&self.host, request.path, doc::PREVIEW) {
            Ok(document) => Answer::Now(Preview::Document { document, caption: String::new() }),
            // filemar shows the file as it can.
            Err(_) => Answer::Refused,
        }
    }

    // Read-only: a document, so filemar never offers saving.
    fn viewer(&mut self, request: &ViewerRequest<'_>) -> Answer<TabContent> {
        let tr = |text: &str| self.host.translate(text);
        match doc::build(&self.host, request.path, doc::TAB) {
            Ok(document) => Answer::Now(TabContent::Document { document, caption: tr("Markdown · read-only") }),
            Err(e) => Answer::Error(tr("The file cannot be read: {}").replacen("{}", &e.to_string(), 1)),
        }
    }
}

fn register(host: &Host) -> Result<(), filemar_plugin_api::Error> {
    host.register_preview_provider(&FileTypes { id: "markdown", extensions: EXTENSIONS }, false)?;
    host.register_viewer_provider(&FileTypes { id: "markdown-tab", extensions: EXTENSIONS })?;
    host.register_command(&Command {
        id: OPEN_TAB,
        title: "Open in new tab",
        description: "Opens the Markdown file in a tab of its own.",
        ..Command::default()
    })?;
    let entry = MenuEntry { id: "open-tab-menu", command: OPEN_TAB, ..MenuEntry::default() };
    host.register_menu_entry(&entry, MenuPlace::Files(EXTENSIONS))
}

/// Whether `path` names a file with one of [`EXTENSIONS`] (in any case).
fn is_markdown(path: &str) -> bool {
    let extension = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or_default();
    EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(extension))
}

filemar_plugin_api::export_plugin!(Markdown);

#[cfg(test)]
mod tests {
    use super::is_markdown;

    #[test]
    fn markdown_files_by_extension() {
        assert!(is_markdown("/a/notes.md"));
        assert!(is_markdown("C:\\a\\b.Markdown"));
        assert!(!is_markdown("/a/notes.txt"));
        assert!(!is_markdown("/a/md"));
    }
}
