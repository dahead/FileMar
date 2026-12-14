//! Looking for a newer release at every source at once: the latest GitHub release and the user's sources
//! (shares or web folders holding a manifest). Unreachable sources are skipped; only when none answers the check
//! fails. The newest version wins; when there is none, a source whose update was refused (signature, target) makes
//! the check fail, so a refused update never reads as "up to date".

use super::fetch::{self, MAX_TEXT};
use super::inner::InFlight;
use filemar_core::update::{self, DownloadError, PackageKind, PublicKey, Release, UpdateError, UpdateLocation};
use filemar_core::update::{Target, UpdateSource, Version};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A source that does not answer within this time counts as unreachable (shares may hang for a long time).
const SOURCE_TIMEOUT: Duration = Duration::from_secs(40);

/// Marks a source as being probed (in the updater's probes in flight); the probe's thread drops it when the probe
/// returns.
struct Probe(Source, InFlight);

impl Probe {
    /// `None` while the previous probe of `source` still runs.
    fn start(source: &Source, in_flight: &InFlight) -> Option<Probe> {
        let mut busy = in_flight.lock().unwrap_or_else(|e| e.into_inner());
        if busy.contains(source) {
            return None;
        }
        busy.push(source.clone());
        Some(Probe(source.clone(), in_flight.clone()))
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.1.lock().unwrap_or_else(|e| e.into_inner()).retain(|b| *b != self.0);
    }
}

/// A place a release is looked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Source {
    GitHub,
    User(UpdateSource),
}

impl Source {
    /// The source as the messages name it.
    fn label(&self) -> String {
        match self {
            Source::GitHub => "GitHub".to_owned(),
            Source::User(source) => source.to_string(),
        }
    }
}

pub(super) fn run(
    user_sources: &[UpdateSource],
    kind: PackageKind,
    in_flight: &InFlight,
) -> Result<Option<Release>, UpdateError> {
    let mut sources = vec![Source::GitHub];
    sources.extend(user_sources.iter().cloned().map(Source::User));
    let current = Version::current();
    let keys = update::release_keys();
    let target = Target::current();
    let (tx, rx) = mpsc::channel();
    let (mut releases, mut errors, mut reached, mut asked) = (Vec::new(), Vec::new(), 0, 0);
    for source in &sources {
        let Some(probe) = Probe::start(source, in_flight) else {
            errors.push(UpdateError::Source(source.label(), Box::new(UpdateError::StillProbing)));
            continue;
        };
        let (tx, source, keys, target) = (tx.clone(), source.clone(), keys.clone(), target.clone());
        let spawned = filemar_ui_base::worker::start("update-source", move || {
            let result = fetch(&source, &target, kind, current, &keys)
                .map_err(|e| UpdateError::Source(source.label(), Box::new(e)));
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
    let newest = update::newest(releases);
    // Nothing newer to offer is "up to date" only if no source offered an update that was refused.
    let refused: Vec<UpdateError> = errors.into_iter().filter(UpdateError::source_answered).collect();
    if newest.is_none() && !refused.is_empty() {
        return Err(UpdateError::Refused(refused));
    }
    Ok(newest)
}

/// The newest release at `source` for `target` (this build's).
fn fetch(
    source: &Source,
    target: &Target,
    kind: PackageKind,
    current: Version,
    keys: &[PublicKey],
) -> Result<Option<Release>, UpdateError> {
    let (location, signed) = match source {
        Source::GitHub => {
            let release = match fetch::read_text(&update::github_latest(), MAX_TEXT) {
                Ok(text) => text,
                // No release published yet (HTTP 404).
                Err(UpdateError::Download(DownloadError::NotFound)) => return Ok(None),
                Err(e) => return Err(e),
            };
            let name = target.manifest_name();
            match update::release_asset(&release, &name)? {
                Some(url) => (url, update::release_asset(&release, &format!("{name}{}", update::SIGNATURE_SUFFIX))?),
                // The latest release has no package for this platform (yet).
                None => return Ok(None),
            }
        }
        Source::User(source) => {
            let location: UpdateLocation = source.manifest(target)?;
            let signed = location.signature();
            (location, Some(signed))
        }
    };
    let text = fetch::read_text(&location, MAX_TEXT)?;
    // Reading the version needs no trust; everything else in the manifest counts only once it is verified.
    let Some(release) = update::parse_manifest(&text, &location, target, kind, current)? else { return Ok(None) };
    fetch::verify_signed(&text, signed.as_ref(), keys)?;
    Ok(Some(release))
}
