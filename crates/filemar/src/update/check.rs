//! Looking for a newer release at every source at once: the latest Codeberg release and the user's sources
//! (shares or web folders holding a manifest). Unreachable sources are skipped; only when none answers the check
//! fails. The newest version wins.

use super::fetch::{self, MAX_TEXT};
use filemar_core::i18n::t;
use filemar_core::update::signature::{self, PublicKey};
use filemar_core::update::{self, PackageKind, Release, Version};
use filemar_platform::Platform;
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

/// A source that does not answer within this time counts as unreachable (shares may hang for a long time).
const SOURCE_TIMEOUT: Duration = Duration::from_secs(40);

/// The sources whose probe has not returned yet. A probe of a dead hard-mounted share may block its thread for good:
/// such a source is not asked again (and counts as unreachable) until it returns, so checks do not pile up threads.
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

pub fn run(platform: &'static dyn Platform, user_sources: &str, kind: PackageKind) -> Result<Option<Release>, String> {
    let mut sources = vec![Source::Codeberg];
    sources.extend(update::split_sources(user_sources).into_iter().map(Source::User));
    let current = Version::current();
    let keys = signature::release_keys();
    let (tx, rx) = mpsc::channel();
    let (mut releases, mut errors, mut reached, mut asked) = (Vec::new(), Vec::new(), 0, 0);
    for source in &sources {
        let Some(probe) = Probe::start(source) else {
            errors.push(format!("{}: {}", source.label(), t("update.source_still_not_answering")));
            continue;
        };
        let (tx, source, keys) = (tx.clone(), source.clone(), keys.clone());
        let spawned = std::thread::Builder::new().name("update-source".into()).spawn(move || {
            let result = fetch(platform, &source, &update::target(), kind, current, &keys)
                .map_err(|e| format!("{}: {e}", source.label()));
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
        let mut text = t("update.no_update_source_could").to_owned();
        for e in errors {
            text.push('\n');
            text.push_str(&e);
        }
        return Err(text);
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
) -> Result<Option<Release>, String> {
    let (location, signed) = match source {
        Source::Codeberg => {
            let release = match fetch::read_text(platform, update::CODEBERG_LATEST, MAX_TEXT) {
                Ok(text) => text,
                // No release published yet.
                Err(e) if e.contains("404") => return Ok(None),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::fetch::fixture;

    /// A folder as `publish.py --share` leaves it, used as a source.
    fn share(manifest: &str, signature: Option<&str>) -> (tempfile::TempDir, Source) {
        let dir = tempfile::tempdir().unwrap();
        let name = update::manifest_name(fixture::TARGET);
        std::fs::write(dir.path().join(&name), manifest).unwrap();
        if let Some(signature) = signature {
            std::fs::write(dir.path().join(format!("{name}.sig")), signature).unwrap();
        }
        let source = Source::User(dir.path().to_string_lossy().into_owned());
        (dir, source)
    }

    fn check(source: &Source, current: Version, keys: &[PublicKey]) -> Result<Option<Release>, String> {
        fetch(filemar_platform::current(), source, fixture::TARGET, PackageKind::Tarball, current, keys)
    }

    #[test]
    fn a_signed_manifest_gives_the_release() {
        let (_dir, source) = share(fixture::MANIFEST, Some(fixture::MANIFEST_SIGNATURE));
        let release = check(&source, Version([0, 1, 0]), &fixture::keys()).unwrap().unwrap();
        assert_eq!(release.version, Version([99, 0, 0]));
        assert!(release.package.url.ends_with("f.tar.gz"));
    }

    #[test]
    fn an_unsigned_or_changed_manifest_is_refused() {
        let old = Version([0, 1, 0]);
        let (_dir, unsigned) = share(fixture::MANIFEST, None);
        assert!(check(&unsigned, old, &fixture::keys()).is_err());
        // Another package behind the same signature.
        let changed = fixture::MANIFEST.replace("f.tar.gz", "g.tar.gz");
        let (_dir, changed) = share(&changed, Some(fixture::MANIFEST_SIGNATURE));
        assert!(check(&changed, old, &fixture::keys()).is_err());
        let (_dir, signed) = share(fixture::MANIFEST, Some(fixture::MANIFEST_SIGNATURE));
        assert!(check(&signed, old, &[]).is_err(), "a build without a key takes no update");
        // No newer version: nothing to verify, and no error on every check of a source without signatures.
        assert_eq!(check(&unsigned, Version([99, 0, 0]), &fixture::keys()), Ok(None));
    }
}
