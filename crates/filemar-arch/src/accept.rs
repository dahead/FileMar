//! `baseline --accept "<reason>"`: takes findings whose keys changed (a type moved, a rule keys its findings
//! differently), never more findings. It refuses when the total count of any kind would rise, and logs every use in
//! the table under `### Baseline accept log` of docs/architecture.md (date, reason, what changed, commit `pending`
//! until the commit's hash is filled in).

use crate::baseline::Baseline;
use crate::checks::Finding;
use std::collections::BTreeMap;
use std::path::Path;

const LOG_HEADING: &str = "### Baseline accept log";

/// Total count and number of lines per kind.
fn totals<'a>(lines: impl Iterator<Item = (&'a str, usize)>) -> BTreeMap<&'a str, (usize, usize)> {
    let mut out: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (kind, count) in lines {
        let t = out.entry(kind).or_default();
        t.0 += count;
        t.1 += 1;
    }
    out
}

/// What accepting `findings` over `old` changes, as `kind total before → after (lines before → after)` per kind
/// whose total or lines changed; `Err` lists the kinds whose total would rise.
pub(crate) fn guard(old: &Baseline, findings: &[Finding]) -> Result<Vec<String>, Vec<String>> {
    let before = totals(old.iter().map(|((kind, _), count)| (kind.as_str(), *count)));
    let after = totals(findings.iter().map(|f| (f.kind, f.count)));
    let (mut changed, mut raised) = (Vec::new(), Vec::new());
    for kind in before.keys().chain(after.keys()).collect::<std::collections::BTreeSet<_>>() {
        let (b, a) = (before.get(kind).copied().unwrap_or_default(), after.get(kind).copied().unwrap_or_default());
        let line = format!("{kind} {} → {} (lines {} → {})", b.0, a.0, b.1, a.1);
        if a.0 > b.0 {
            raised.push(line);
        } else if a != b {
            changed.push(line);
        }
    }
    if raised.is_empty() { Ok(changed) } else { Err(raised) }
}

/// Appends a row to the accept log table of `doc`.
pub(crate) fn log(doc: &Path, reason: &str, changed: &[String]) -> Result<(), String> {
    let text = std::fs::read_to_string(doc).map_err(|e| format!("{}: {e}", doc.display()))?;
    let mut lines: Vec<&str> = text.lines().collect();
    let heading = lines
        .iter()
        .position(|l| *l == LOG_HEADING)
        .ok_or_else(|| format!("{}: no `{LOG_HEADING}` section", doc.display()))?;
    let table = lines[heading..].iter().position(|l| l.starts_with('|')).map(|i| heading + i);
    let table = table.ok_or_else(|| format!("{}: no table under `{LOG_HEADING}`", doc.display()))?;
    let end = table + lines[table..].iter().take_while(|l| l.starts_with('|')).count();
    let what = if changed.is_empty() { "keys only".to_owned() } else { changed.join("; ") };
    let row = format!("| {} | {} | {what} | pending |", today(), reason.replace('|', "/"));
    lines.insert(end, &row);
    let mut out = lines.join("\n");
    out.push('\n');
    std::fs::write(doc, out).map_err(|e| format!("{}: {e}", doc.display()))
}

/// Today's date (UTC) as `YYYY-MM-DD`.
fn today() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    // Days since 1970-01-01 to a civil date (Howard Hinnant's `civil_from_days`).
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}
