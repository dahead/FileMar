//! Ranks from a column's values: numbers keep their value, texts rank in natural order with case ignored (equal
//! texts share a rank), missing values rank after every other.

use super::ranks;
use crate::listing::{ItemIx, SortValue};
use std::borrow::Cow;

fn rank_list(values: Vec<SortValue<'_>>) -> Vec<u64> {
    let ranks = ranks(values);
    (0..ranks.len()).map(|i| ranks[ItemIx::from_usize(i)]).collect()
}

#[test]
fn numbers_keep_their_value_and_missing_ranks_last() {
    let values = vec![SortValue::Number(7), SortValue::Missing, SortValue::Number(0)];
    assert_eq!(rank_list(values), [7, u64::MAX, 0]);
}

#[test]
fn texts_rank_in_natural_order_without_case() {
    let text = |s: &'static str| SortValue::Text(Cow::Borrowed(s));
    let values = vec![text("b10"), text("B2"), text("a"), text("b2"), SortValue::Missing, text("A")];
    assert_eq!(rank_list(values), [2, 1, 0, 1, u64::MAX, 0]);
}
