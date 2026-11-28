//! What the program in the terminal tells filemar and what goes back to it: the window title (OSC 0/2), the working
//! folder (OSC 7) and the replies to queries (cursor position, device attributes).

use std::io::Write;

#[derive(Default)]
pub(crate) struct Host {
    title: String,
    cwd: Option<String>,
    /// This computer's host names: a folder report naming another host (a shell that went to a server by ssh) is
    /// not taken as a local folder.
    local_hosts: Vec<String>,
    /// Replies to queries, to be written back to the shell.
    responses: Vec<u8>,
}

impl Host {
    /// Window title set by the program; empty if none.
    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    /// OSC 0/2: the title is the parameters after the code, joined by `;`, without control characters.
    pub(crate) fn set_title(&mut self, params: &[&[u8]]) {
        let title = params.iter().map(|p| String::from_utf8_lossy(p)).collect::<Vec<_>>().join(";");
        self.title = title.chars().filter(|c| !c.is_control()).take(256).collect();
    }

    /// Working folder last reported for this computer.
    pub(crate) fn cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    /// OSC 7: a shell on another computer (ssh) reports that computer's folder: it is not a local path, and the
    /// last local one is kept.
    pub(crate) fn report_folder(&mut self, url: &[u8]) {
        if let Some(path) = file_url_path(url, &self.local_hosts) {
            self.cwd = Some(path);
        }
    }

    pub(crate) fn set_local_hosts(&mut self, hosts: Vec<String>) {
        self.local_hosts = hosts;
    }

    pub(crate) fn reply(&mut self, bytes: &[u8]) {
        self.responses.extend_from_slice(bytes);
    }

    pub(crate) fn reply_fmt(&mut self, args: std::fmt::Arguments<'_>) {
        let _ = self.responses.write_fmt(args);
    }

    pub(crate) fn take_responses(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.responses)
    }

    /// RIS: the program's title and folder are forgotten; this computer's host names (filemar's, not the
    /// program's) and the replies already due stay.
    pub(crate) fn reset(&mut self) {
        self.title.clear();
        self.cwd = None;
    }
}

/// The path of a `file://host/path` URL (OSC 7), percent-decoded; `None` unless the host is empty, `localhost` or
/// one of `local_hosts` (compared ignoring case).
fn file_url_path(url: &[u8], local_hosts: &[String]) -> Option<String> {
    let rest = url.strip_prefix(b"file://")?;
    let slash = rest.iter().position(|&b| b == b'/')?;
    let host = percent_decode(&rest[..slash]);
    let local = host.is_empty()
        || host.eq_ignore_ascii_case(b"localhost")
        || local_hosts.iter().any(|h| host.eq_ignore_ascii_case(h.as_bytes()));
    if !local {
        return None;
    }
    let path = &rest[slash..];
    let path = String::from_utf8(percent_decode(path)).ok()?;
    // Windows shells report `/C:/Users/…`.
    let windows = path.len() > 2 && path.as_bytes()[2] == b':';
    Some(if windows { path[1..].replace('/', "\\") } else { path })
}

/// `%xx` escapes replaced by their bytes; anything else (also a malformed escape) stays as it is. The emulator's own
/// copy of `launch`'s decoder: the terminal crate depends on nothing but the translations.
fn percent_decode(text: &[u8]) -> Vec<u8> {
    let hex = |b: u8| (b as char).to_digit(16);
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i] == b'%'
            && let (Some(h), Some(l)) = (text.get(i + 1).and_then(|&b| hex(b)), text.get(i + 2).and_then(|&b| hex(b)))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
            continue;
        }
        out.push(text[i]);
        i += 1;
    }
    out
}
