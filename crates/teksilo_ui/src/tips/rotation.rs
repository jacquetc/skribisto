// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Which tip comes next. Pure: the catalogue order, what may be shown, and what
//! has been shown go in, and a key comes out.
//!
//! Deliberately not random. The catalogue is written in the order a writer
//! should meet the tips, the ones that protect their work first, and a draw
//! would throw that away. It would also make "the next tip" untestable and let
//! two tips in a row be the same one.

/// The key to show next, or `None` when nothing in `order` may be shown.
///
/// - `order`: every tip key, in catalogue order.
/// - `eligible`: whether a key may be shown right now.
/// - `seen`: keys already shown, oldest first (`crate::models::tips_file`).
/// - `showing`: the key on screen, which is never the answer while another
///   eligible tip exists. "Next tip" must change the tip.
///
/// A tip never shown wins, in catalogue order. When all have been shown, the
/// one shown longest ago wins.
pub fn pick<'a>(
    order: &[&'a str],
    eligible: impl Fn(&str) -> bool,
    seen: &[String],
    showing: Option<&str>,
) -> Option<&'a str> {
    let candidates: Vec<&'a str> = order.iter().copied().filter(|k| eligible(k)).collect();
    let others: Vec<&'a str> = candidates
        .iter()
        .copied()
        .filter(|k| Some(*k) != showing)
        .collect();
    // With one eligible tip, showing it again is the only honest answer.
    let pool = if others.is_empty() {
        candidates
    } else {
        others
    };

    if let Some(unseen) = pool.iter().copied().find(|k| !seen.iter().any(|s| s == k)) {
        return Some(unseen);
    }
    pool.into_iter()
        .min_by_key(|k| seen.iter().position(|s| s == k).unwrap_or(usize::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDER: &[&str] = &["a", "b", "c"];

    fn seen(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|k| k.to_string()).collect()
    }

    #[test]
    fn a_fresh_install_starts_with_the_first_tip() {
        assert_eq!(pick(ORDER, |_| true, &[], None), Some("a"));
    }

    #[test]
    fn tips_come_in_catalogue_order_each_once() {
        assert_eq!(pick(ORDER, |_| true, &seen(&["a"]), None), Some("b"));
        assert_eq!(pick(ORDER, |_| true, &seen(&["a", "b"]), None), Some("c"));
    }

    #[test]
    fn when_all_were_shown_the_one_shown_longest_ago_returns() {
        assert_eq!(
            pick(ORDER, |_| true, &seen(&["b", "c", "a"]), None),
            Some("b")
        );
    }

    #[test]
    fn a_tip_added_in_a_later_release_is_shown_before_any_repeat() {
        // "c" is new: the two older tips have both been seen.
        assert_eq!(pick(ORDER, |_| true, &seen(&["b", "a"]), None), Some("c"));
    }

    #[test]
    fn a_tip_that_may_not_be_shown_is_passed_over() {
        assert_eq!(pick(ORDER, |k| k != "a", &[], None), Some("b"));
        assert_eq!(
            pick(ORDER, |k| k != "b", &seen(&["b", "c", "a"]), None),
            Some("c")
        );
    }

    #[test]
    fn next_never_answers_with_the_tip_on_screen() {
        // Everything seen, and "a" is both the oldest and the one showing.
        assert_eq!(
            pick(ORDER, |_| true, &seen(&["a", "b", "c"]), Some("a")),
            Some("b")
        );
        // Nothing seen yet: the first tip is on screen, so the second is next.
        assert_eq!(pick(ORDER, |_| true, &[], Some("a")), Some("b"));
    }

    #[test]
    fn the_only_eligible_tip_may_be_shown_again() {
        assert_eq!(
            pick(ORDER, |k| k == "b", &seen(&["b"]), Some("b")),
            Some("b")
        );
    }

    #[test]
    fn nothing_eligible_means_no_tip() {
        assert_eq!(pick(ORDER, |_| false, &[], None), None);
        assert_eq!(pick(&[], |_| true, &[], None), None);
    }

    #[test]
    fn a_key_the_catalogue_no_longer_has_is_ignored() {
        assert_eq!(
            pick(ORDER, |_| true, &seen(&["gone", "a"]), None),
            Some("b")
        );
    }
}
