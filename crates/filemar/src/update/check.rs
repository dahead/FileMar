//! Looking for a newer release at every source at once: the latest Codeberg release and the user's sources
//! (shares or web folders holding a manifest). Unreachable sources are skipped; only when none answers the check
//! fails. The newest version wins.

use super::fetch::{self, MAX_TEXT};
use filemar_core::update::signature::{self, PublicKey};
use filemar_core::update::{self, PackageKind, Release, UpdateError, Version};
use filemar_platform::Platform;
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

/// A source that does not answer within this time counts as unreachable (shares may hang for a long time).
const SOURCE_TIMEOUT: Duration = Duration::from_secs(40);

/// The sources whose probe has not returned yet. A probe of a dead hard-mounted share may block its thread for good:
/// such a source is not asked again (and counts as unreachable) until it returns, so checks do not pile up threads.
/// A static, not a GPUI global: the probe threads remove their source.
static IN_FLIGHT: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Marks a source as being probed; the probe's thread drops it when the probe returns.
struct Probe(String);

impl Probe {
    /// `None` while the previous probe of `source` still runs.
    fn start(source: &Source) -> Option<Probe> {
        let mut busy = IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        let label = source.label();
        if busy.iter().any(|b| b == label) {
            return None;
        }
        busy.push(label.to_owned());
        Some(Probe(label.to_owned()))
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).retain(|b| *b != self.0);
    }
}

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

pub fn run(
    platform: &'static dyn Platform,
    user_sources: &str,
    kind: PackageKind,
) -> Result<Option<Release>, UpdateError> {
    let mut sources = vec![Source::Codeberg];
    sources.extend(update::split_sources(user_sources).into_iter().map(Source::User));
    let current = Version::current();
    let keys = signature::release_keys();
    let (tx, rx) = mpsc::channel();
    let (mut releases, mut errors, mut reached, mut asked) = (Vec::new(), Vec::new(), 0, 0);
    for source in &sources {
        let Some(probe) = Probe::start(source) else {
            errors.push(UpdateError::Source(source.label().to_owned(), Box::new(UpdateError::StillProbing)));
            continue;
        };
        let (tx, source, keys) = (tx.clone(), source.clone(), keys.clone());
        let spawned = std::thread::Builder::new().name("update-source".into()).spawn(move || {
            let result = fetch(platform, &source, &update::target(), kind, current, &keys)
                .map_err(|e| UpdateError::Source(source.label().to_owned(), Box::new(e)));
            drop(probe);
            let _ = tx.send(result);
        });
        asked += usize::from(spawned.is_ok());
    }
    drop(tx);
    let deadline = Instant::now() + SOURCE_TIMEOUT;
    for _ in 0..asked {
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
        return Err(UpdateError::NoSource(errors));
    }
    Ok(update::newest(releases))
}

/// The newest release at `source` for `target` (this build's [`update::target`]).
fn fetch(
    platform: &dyn Platform,
    source: &Source,
    target: &str,
    kind: PackageKind,
    current: Version,
    keys: &[PublicKey],
) -> Result<Option<Release>, UpdateError> {
    let (location, signed) = match source {
        Source::Codeberg => {
            let release = match fetch::read_text(platform, update::CODEBERG_LATEST, MAX_TEXT) {
                Ok(text) => text,
                // No release published yet (HTTP 404).
                Err(UpdateError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e),
            };
            let name = update::manifest_name(target);
            match update::release_asset(&release, &name)? {
                Some(url) => (url, update::release_asset(&release, &format!("{name}{}", signature::SUFFIX))?),
                // The latest release has no package for this platform (yet).
                None => return Ok(None),
            }
        }
        Source::User(source) => {
            let location = update::manifest_location(source, target);
            let signed = fetch::signature_location(&location);
            (location, Some(signed))
        }
    };
    let text = fetch::read_text(platform, &location, MAX_TEXT)?;
    // Reading the version needs no trust; everything else in the manifest counts only once it is verified.
    let Some(release) = update::parse_manifest(&text, &location, target, kind, current)? else { return Ok(None) };
    fetch::verify_signed(platform, &text, signed.as_deref(), keys)?;
    Ok(Some(release))
}
