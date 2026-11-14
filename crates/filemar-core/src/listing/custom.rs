//! Sorting by keys from outside the listing (a plugin's column: the texts of the items' marks). The rules of
//! [`super::sort`] hold: folders first in both directions, ties broken by the natural name order.

use super::Listing;
use super::sort::natural_cmp;
use std::cmp::Ordering;

/// Sorts `idx` by `key` (lowercase text per item index, compared naturally); items without a key come after the
/// others in both directions.
pub fn sort_by_text<'a>(l: &Listing, idx: &mut [u32], key: impl Fn(u32) -> Option<&'a str>, descending: bool) {
    let mut entries: Vec<(u8, Option<&'a str>, u32)> =
        idx.iter().map(|&i| (u8::from(!l.item(i as usize).is_dir()), key(i), i)).collect();
    entries.sort_unstable_by(|a, b| {
        a.0.cmp(&b.0).then_with(|| match (a.1, b.1) {
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (x, y) => {
                let ord = x
                    .zip(y)
                    .map_or(Ordering::Equal, |(x, y)| natural_cmp(x, y))
                    .then_with(|| natural_cmp(l.lower(a.2 as usize), l.lower(b.2 as usize)))
                    .then_with(|| a.2.cmp(&b.2));
                if descending { ord.reverse() } else { ord }
            }
        })
    });
    for (slot, e) in idx.iter_mut().zip(&entries) {
        *slot = e.2;
    }
}

/// Sorts `idx` by a number per item (`key`), smaller first; folders stay first, items without a value last, ties
/// by name. `descending` reverses the order within the folders and within the files that have a value.
pub fn sort_by_number(l: &Listing, idx: &mut [u32], key: impl Fn(u32) -> Option<i64>, descending: bool) {
    let mut entries: Vec<(u8, Option<i64>, u32)> =
        idx.iter().map(|&i| (u8::from(!l.item(i as usize).is_dir()), key(i), i)).collect();
    entries.sort_unstable_by(|a, b| {
        a.0.cmp(&b.0).then_with(|| match (a.1, b.1) {
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (x, y) => {
                let ord = x
                    .cmp(&y)
                    .then_with(|| natural_cmp(l.lower(a.2 as usize), l.lower(b.2 as usize)))
                    .then_with(|| a.2.cmp(&b.2));
                if descending { ord.reverse() } else { ord }
            }
        })
    });
    for (slot, e) in idx.iter_mut().zip(&entries) {
        *slot = e.2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::{ATTR_DIRECTORY, ItemMeta};

    fn sample() -> Listing {
        let mut l = Listing::default();
        for name in ["a", "b", "c", "d"] {
            l.push_str(name, ItemMeta::default());
        }
        l.push_str("dir", ItemMeta { attrs: ATTR_DIRECTORY, ..Default::default() });
        l
    }

    fn keys(i: u32) -> Option<&'static str> {
        [Some("tag10"), None, Some("tag2"), Some("tag2"), None][i as usize]
    }

    #[test]
    fn items_sort_by_their_keys_with_folders_first_and_keyless_last() {
        let l = sample();
        let mut idx = vec![0, 1, 2, 3, 4];
        sort_by_text(&l, &mut idx, keys, false);
        assert_eq!(idx, [4, 2, 3, 0, 1]);
    }

    #[test]
    fn descending_keeps_keyless_items_last() {
        let l = sample();
        let mut idx = vec![0, 1, 2, 3, 4];
        sort_by_text(&l, &mut idx, keys, true);
        assert_eq!(idx, [4, 0, 3, 2, 1]);
    }

    #[test]
    fn numbers_sort_by_value_and_not_as_text() {
        let l = sample();
        let numbers = |i: u32| [Some(10), None, Some(-2), Some(9), None][i as usize];
        let mut idx = vec![0, 1, 2, 3, 4];
        sort_by_number(&l, &mut idx, numbers, false);
        assert_eq!(idx, [4, 2, 3, 0, 1]);
        sort_by_number(&l, &mut idx, numbers, true);
        assert_eq!(idx, [4, 0, 3, 2, 1]);
    }
}
