//! Texts in filemar's language: translated (`i18n/<code>.po`), sizes and counts written as filemar writes them.

use filemar_plugin_api::Host;

/// The texts of one language.
pub struct Texts {
    host: Host,
    german: bool,
}

impl Texts {
    pub fn new(host: Host) -> Texts {
        Texts { host, german: host.language() == "de" }
    }

    /// `text` translated, its `{}` replaced by `args` in turn.
    pub fn text(&self, text: &str, args: &[&str]) -> String {
        let mut out = self.host.translate(text);
        for arg in args {
            out = out.replacen("{}", arg, 1);
        }
        out
    }

    /// `one` for a single thing (its `{}` get `args`), else `many` (its first `{}` gets `n`, the others `args`).
    pub fn count(&self, n: u64, one: &str, many: &str, args: &[&str]) -> String {
        if n == 1 {
            return self.text(one, args);
        }
        let n = self.number(n);
        let mut all = vec![n.as_str()];
        all.extend_from_slice(args);
        self.text(many, &all)
    }

    /// A count with thousands separators ("12,345" / "12.345").
    pub fn number(&self, n: u64) -> String {
        thousands(n, if self.german { '.' } else { ',' })
    }

    /// A size as filemar shows it ("512 bytes", "1.25 KB", "12.5 MB").
    pub fn size(&self, bytes: u64) -> String {
        size_text(bytes, self.german, &self.host.translate("bytes"))
    }

    /// "1.5 GB in 1,234 files".
    pub fn size_in_files(&self, bytes: u64, files: u64) -> String {
        let size = self.size(bytes);
        if files == 1 {
            self.text("{} in 1 file", &[&size])
        } else {
            self.text("{} in {} files", &[&size, &self.number(files)])
        }
    }
}

fn thousands(n: u64, sep: char) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

/// filemar's short size: 1024-based units, 2 decimals below 10, 1 below 100, trailing zeros dropped.
fn size_text(bytes: u64, german: bool, bytes_word: &str) -> String {
    const UNITS: [&str; 6] = ["bytes", "KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{bytes} {bytes_word}");
    }
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    let decimals = if v < 10.0 {
        2
    } else if v < 100.0 {
        1
    } else {
        0
    };
    let mut out = format!("{v:.decimals$}");
    if decimals > 0 {
        out.truncate(out.trim_end_matches('0').trim_end_matches('.').len());
    }
    if german {
        out = out.replace('.', ",");
    }
    format!("{out} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_numbers_read_like_filemar() {
        assert_eq!(size_text(512, false, "bytes"), "512 bytes");
        assert_eq!(size_text(1280, false, "bytes"), "1.25 KB");
        assert_eq!(size_text(12_900_000, true, "Bytes"), "12,3 MB");
        assert_eq!(thousands(1_234_567, ','), "1,234,567");
    }
}
