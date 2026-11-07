//! Looking for a newer release at every source at once: the latest Codeberg release and the user's sources
//! (shares or web folders holding a manifest). Unreachable sources are skipped; only when none answers the check
//! fails. The newest version wins.

use filemar_core::control::Control;
use filemar_core::i18n::t;
use filemar_core::update::{self, PackageKind, Release, Version};
use filemar_platform::Platform;
use std::io::{self, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A source that does not answer within this time counts as unreachable (shares may hang for a long time).
const SOURCE_TIMEOUT: Duration = Duration::from_secs(40);
/// Manifests and release descriptions are small; anything larger is not one.
const MAX_TEXT: usize = 4 << 20;

#[derive(Clone)]
enum Source {
    Codeberg,
    User(String),
}

impl Source {
    fn label(&self) -> &str {
        match self {
            Source::Codeberg => "Codeberg",
            Source::User(s) => s,
        }
    }
}

pub fn run(platform: &'static dyn Platform, user_sources: &str, kind: PackageKind) -> Result<Option<Release>, String> {
    let mut sources = vec![Source::Codeberg];
    sources.extend(update::split_sources(user_sources).into_iter().map(Source::User));
    let current = Version::current();
    let (tx, rx) = mpsc::channel();
    for source in &sources {
        let (tx, source) = (tx.clone(), source.clone());
        let _ = std::thread::Builder::new().name("update-source".into()).spawn(move || {
            let result = fetch(platform, &source, kind, current).map_err(|e| format!("{}: {e}", source.label()));
            let _ = tx.send(result);
        });
    }
    drop(tx);
    let deadline = Instant::now() + SOURCE_TIMEOUT;
    let (mut releases, mut errors, mut reached) = (Vec::new(), Vec::new(), 0);
    for _ in 0..sources.len() {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(Ok(release)) => {
                reached += 1;
                releases.extend(release);
            }
            Ok(Err(e)) => errors.push(e),
            Err(_) => break,
        }
    }
    if reached == 0 {
        let mut text = t("No update source could be reached.").to_owned();
        for e in errors {
            text.push('\n');
            text.push_str(&e);
        }
        return Err(text);
    }
    Ok(update::newest(releases))
}

fn fetch(
    platform: &dyn Platform,
    source: &Source,
    kind: PackageKind,
    current: Version,
) -> Result<Option<Release>, String> {
    let target = update::target();
    let location = match source {
        Source::Codeberg => {
            let release = match get_text(platform, update::CODEBERG_LATEST) {
                Ok(text) => text,
                // No release published yet.
                Err(e) if e.contains("404") => return Ok(None),
                Err(e) => return Err(e),
            };
            match update::release_asset(&release, &update::manifest_name(&target))? {
                Some(url) => url,
                // The latest release has no package for this platform (yet).
                None => return Ok(None),
            }
        }
        Source::User(source) => update::manifest_location(source, &target),
    };
    let text = if update::is_web(&location) {
        get_text(platform, &location)?
    } else {
        let bytes = std::fs::read(&location).map_err(|e| e.to_string())?;
        String::from_utf8(bytes).map_err(|e| e.to_string())?
    };
    update::parse_manifest(&text, &location, kind, current)
}

/// A small text from the web.
fn get_text(platform: &dyn Platform, url: &str) -> Result<String, String> {
    let mut out = Limited(Vec::new());
    platform.download(url, &mut out, &Control::new()).map_err(|e| e.to_string())?;
    String::from_utf8(out.0).map_err(|e| e.to_string())
}

struct Limited(Vec<u8>);

impl Write for Limited {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.0.len() + buf.len() > MAX_TEXT {
            return Err(io::Error::other("answer too large"));
        }
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
