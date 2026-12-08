//! How a language writes numbers: its thousands separator and its decimal mark, and the grouping and the decimal
//! fractions written with them.

use std::fmt::Write;

/// The thousands separator and the decimal mark of a language ("," and '.' in English).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumberMarks {
    thousands: &'static str,
    decimal: char,
}

impl NumberMarks {
    pub const ENGLISH: NumberMarks = NumberMarks { thousands: ",", decimal: '.' };

    /// The marks a language's text of "1,234.5" shows ("1.234,5", "1 234,5", "1234,5"); English ones from any
    /// other text.
    pub(crate) fn from_sample(number: &'static str) -> NumberMarks {
        let mut chars = number.trim().chars();
        let (Some('5'), Some(decimal), Some('4')) = (chars.next_back(), chars.next_back(), chars.next_back()) else {
            return NumberMarks::ENGLISH;
        };
        let thousands = chars.as_str().strip_prefix('1').and_then(|s| s.strip_suffix("23"));
        NumberMarks { thousands: thousands.unwrap_or(NumberMarks::ENGLISH.thousands), decimal }
    }

    pub fn decimal(self) -> char {
        self.decimal
    }

    /// Adds `n` in groups of three digits: "1,234,567" ("1.234.567" in German).
    pub fn group(self, n: u64, out: &mut String) {
        let mut digits = [0u8; 20];
        let mut len = 0;
        let mut v = n;
        loop {
            digits[len] = b'0' + (v % 10) as u8;
            len += 1;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        for i in (0..len).rev() {
            out.push(digits[i] as char);
            if i > 0 && i % 3 == 0 {
                out.push_str(self.thousands);
            }
        }
    }

    /// Adds `v` with `decimals` digits after the decimal mark: "0.8" ("0,8" in German).
    pub fn fixed(self, v: f64, decimals: usize, out: &mut String) {
        let start = out.len();
        let _ = write!(out, "{v:.decimals$}");
        if self.decimal != '.'
            && let Some(i) = out[start..].find('.')
        {
            out.replace_range(start + i..start + i + 1, self.decimal.encode_utf8(&mut [0; 4]));
        }
    }
}
