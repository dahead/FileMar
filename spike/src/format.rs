//! Cheap display formatting for sizes and dates (no allocation beyond the returned string).

use std::fmt::Write;

/// "0 KB", "12 KB", "1.4 MB", "3.2 GB" – Explorer-like (files below 1 KB show as 1 KB).
pub fn size(bytes: u64, out: &mut String) {
    out.clear();
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    let _ = match bytes {
        0 => write!(out, "0 KB"),
        b if b < MB => write!(out, "{} KB", b.div_ceil(KB)),
        b if b < GB => write!(out, "{:.1} MB", b as f64 / MB as f64),
        b => write!(out, "{:.1} GB", b as f64 / GB as f64),
    };
}

/// "YYYY-MM-DD HH:MM" in UTC (local time zones come later, outside the spike).
pub fn date(unix_secs: i64, out: &mut String) {
    out.clear();
    let days = unix_secs.div_euclid(86_400);
    let secs = unix_secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let _ = write!(out, "{y:04}-{m:02}-{d:02} {:02}:{:02}", secs / 3600, secs % 3600 / 60);
}

/// Howard Hinnant's days-to-civil algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        let mut s = String::new();
        super::date(0, &mut s);
        assert_eq!(s, "1970-01-01 00:00");
        super::date(1_762_400_000, &mut s);
        assert_eq!(s, "2025-11-06 03:33");
    }
}
