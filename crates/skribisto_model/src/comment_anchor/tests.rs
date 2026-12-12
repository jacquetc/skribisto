// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

use super::*;

// ── the shift rule ──────────────────────────────────────────────────────
//
// Table-driven, because the whole point of the exclusive-edge decision is the
// boundary cases, and those are exactly what an example-by-example test misses.

#[test]
fn an_edit_entirely_before_the_comment_shifts_it_wholesale() {
    // "abc[def)" -> insert 2 at 0
    assert_eq!(shift_range(3, 6, 0, 0, 2), (5, 8));
}

#[test]
fn an_edit_entirely_after_the_comment_leaves_it_alone() {
    assert_eq!(shift_range(3, 6, 10, 0, 5), (3, 6));
}

#[test]
fn an_insertion_strictly_inside_extends_the_comment() {
    // The one case where a comment SHOULD grow: the writer is elaborating
    // within the very text they annotated.
    assert_eq!(shift_range(3, 6, 4, 0, 3), (3, 9));
}

#[test]
fn typing_at_the_start_boundary_stays_outside_the_comment() {
    // The decision: exclusive at both edges (Word / Google Docs behaviour).
    // A left-sticky rule applied to both endpoints — which is what
    // `TextCursor` does — would give (3, 9) here and swallow the new text.
    let (s, e) = shift_range(3, 6, 3, 0, 3);
    assert_eq!((s, e), (6, 9));
    assert_eq!(e - s, 3, "length is unchanged; the comment merely moved");
}

#[test]
fn typing_at_the_end_boundary_stays_outside_the_comment() {
    let (s, e) = shift_range(3, 6, 6, 0, 4);
    assert_eq!((s, e), (3, 6));
    assert_eq!(e - s, 3);
}

#[test]
fn deleting_the_head_of_the_comment_resumes_after_the_replacement() {
    // Replace [2,4) with 1 char. The comment started at 3, inside that range.
    let (s, e) = shift_range(3, 8, 2, 2, 1);
    assert_eq!(s, 3, "start resumes after the inserted replacement");
    assert_eq!(e, 7, "end shifts by the -1 delta");
}

#[test]
fn deleting_the_tail_of_the_comment_stops_before_the_replacement() {
    // Replace [5,9) with 2 chars. The comment ended at 8, inside that range.
    let (s, e) = shift_range(3, 8, 5, 4, 2);
    assert_eq!(s, 3);
    assert_eq!(
        e, 5,
        "end stops before the new text rather than absorbing it"
    );
}

#[test]
fn deleting_the_whole_comment_collapses_it_to_zero_length() {
    let (s, e) = shift_range(3, 8, 0, 20, 0);
    assert_eq!(e, s, "an empty range is the live-orphan signal");
}

#[test]
fn select_all_and_retype_collapses_the_comment() {
    let (s, e) = shift_range(10, 20, 0, 100, 7);
    assert_eq!(e, s);
}

#[test]
fn the_end_never_precedes_the_start() {
    // Fuzz the rule's invariant over a grid of edits; a start/end inversion
    // would be a panic-shaped bug in every consumer downstream.
    for start in 0..12 {
        for len in 0..8 {
            for pos in 0..16 {
                for removed in 0..8 {
                    for added in 0..4 {
                        let (s, e) = shift_range(start, start + len, pos, removed, added);
                        assert!(e >= s, "inverted for {start},{len},{pos},{removed},{added}");
                    }
                }
            }
        }
    }
}

// ── images ──────────────────────────────────────────────────────────────

/// The document text of a scene holding one inline image. The image is a
/// single `U+FFFC`, which is what makes every offset after it depend on the
/// picture still being counted.
const WITH_IMAGE: &str = "The lighthouse stood alone. \u{FFFC} The keeper had gone.";

#[test]
fn a_comment_after_an_image_lands_on_the_words_it_names() {
    // The regression this guards: the addressable plain text briefly dropped
    // the sentinel while the document kept it, so every anchor past a picture
    // pointed one character early — enough to slice a word in half and, once
    // re-resolved, to orphan a comment that never moved.
    let chars: Vec<char> = WITH_IMAGE.chars().collect();
    let start = WITH_IMAGE.chars().count() - "keeper had gone.".chars().count();
    let end = start + "keeper".chars().count();
    assert_eq!(chars[start..end].iter().collect::<String>(), "keeper");

    let a = capture(WITH_IMAGE, start, end, 0);
    assert_eq!(a.exact, "keeper");
    match resolve(WITH_IMAGE, &a, false, &[0]) {
        Resolution::Anchored { start: at, length } => {
            assert_eq!(chars[at..at + length].iter().collect::<String>(), "keeper");
        }
        other => panic!("a comment after an image must still anchor: {other:?}"),
    }
}

#[test]
fn a_quote_spanning_an_image_keeps_it_and_still_matches() {
    // The sentinel stays in the stored quote. Normalising it out would make
    // the quote something the prose does not contain, so the next resolve
    // would fail to find it and orphan a comment that never moved.
    let start = "The ".chars().count();
    let end = "The lighthouse stood alone. \u{FFFC} The".chars().count();
    let a = capture(WITH_IMAGE, start, end, 0);
    assert!(
        a.exact.contains('\u{FFFC}'),
        "the image left the quote: {:?}",
        a.exact
    );
    assert_eq!(
        resolve(WITH_IMAGE, &a, false, &[0]),
        Resolution::Anchored {
            start,
            length: end - start
        }
    );
}

#[test]
fn a_quote_with_an_image_is_shown_as_a_picture_not_an_empty_box() {
    // Stored verbatim, displayed legibly.
    assert_eq!(for_display("a \u{FFFC} b"), "a 🖼 b");
    assert_eq!(for_display("no image here"), "no image here");
    assert_eq!(
        for_display("Roses are red,\u{2028}violets"),
        "Roses are red, violets"
    );
}

// ── capture ─────────────────────────────────────────────────────────────

#[test]
fn capture_takes_bounded_context_on_both_sides() {
    let text = "The lamp guttered, and then it did not.";
    let a = capture(text, 4, 8, 0);
    assert_eq!(a.exact, "lamp");
    assert_eq!(a.prefix, "The ");
    assert!(a.suffix.starts_with(" guttered"));
    assert_eq!(a.length, 4);
    assert!(!a.exact_truncated);
}

#[test]
fn capture_is_char_indexed_not_byte_indexed() {
    // Every char here is multi-byte. A byte-indexed capture would slice
    // mid-character and either panic or produce mojibake.
    let text = "éàü—ñ";
    let a = capture(text, 1, 3, 0);
    assert_eq!(a.exact, "àü");
    assert_eq!(a.prefix, "é");
    assert_eq!(a.suffix, "—ñ");
}

#[test]
fn a_long_selection_is_captured_as_head_and_tail() {
    let text: String = std::iter::repeat_n('x', 100)
        .chain("MIDDLE".chars())
        .chain(std::iter::repeat_n('y', 400))
        .collect();
    let a = capture(&text, 0, text.chars().count(), 0);
    assert!(a.exact_truncated);
    assert!(a.exact.contains('…'));
    assert!(a.exact.chars().count() < MAX_EXACT_CHARS + 2);
}

/// **The regression.** Prose contains ellipses. A truncated quote is stored
/// as `head…tail`, and the comparison used to recover the two halves by
/// searching for the first `…` — which, when the captured head itself ended
/// a sentence with one, is not the separator. The halves came back wrong,
/// the comparison failed against text nobody had touched, and the comment
/// was reported lost on the next open.
#[test]
fn a_quote_whose_own_prose_contains_an_ellipsis_still_matches_itself() {
    // An ellipsis inside the captured head, well before the separator.
    let text: String = "he trailed off… "
        .chars()
        .chain(std::iter::repeat_n('x', 500))
        .collect();
    let total = text.chars().count();
    let a = capture(&text, 0, total, 0);

    assert!(a.exact_truncated, "the fixture must exercise truncation");
    assert!(
        a.exact.chars().take(TRUNCATED_SIDE).any(|c| c == '…'),
        "the fixture must put a real ellipsis inside the captured head"
    );

    let chars: Vec<char> = text.chars().collect();
    assert!(
        matches_at(&chars, &a, 0),
        "an unedited quote must match itself, ellipsis in the prose or not"
    );
    assert!(
        resolve(&text, &a, false, &[0]).is_anchored(),
        "and must not be reported orphaned"
    );
}

/// A paragraph comment with no block index must not swallow the manuscript.
///
/// `block_extent`'s empty-input fast path answers "the whole document",
/// which is right for measuring and catastrophic as a comment's extent.
/// Nor may it orphan: the verdict is written back, so a missing block index
/// would mark real comments lost. It keeps the stored range instead.
#[test]
fn a_paragraph_comment_without_blocks_keeps_its_stored_range() {
    let text = "one two three four five";
    let a = Anchor {
        start: 4,
        length: 3,
        exact: "two".into(),
        block_span: 1,
        ..Default::default()
    };
    match resolve(text, &a, true, &[]) {
        Resolution::Anchored { start, length } => {
            assert_eq!(
                (start, length),
                (4, 3),
                "the stored range must survive, not expand to the document"
            );
        }
        other => panic!("expected the stored range, got {other:?}"),
    }
}

#[test]
fn capture_clamps_rather_than_panicking_on_out_of_range_offsets() {
    let a = capture("short", 3, 999, 0);
    assert_eq!(a.exact, "rt");
}

// ── resolve ─────────────────────────────────────────────────────────────

fn scene() -> &'static str {
    "The lamp guttered, and then it did not."
}

#[test]
fn tier1_hits_when_the_prose_is_unedited() {
    let a = capture(scene(), 4, 8, 0);
    assert_eq!(
        resolve(scene(), &a, false, &[0]),
        Resolution::Anchored {
            start: 4,
            length: 4
        }
    );
}

#[test]
fn tier2_relocates_the_quote_after_an_edit_upstream() {
    let a = capture(scene(), 4, 8, 0);
    let edited = format!("Yesterday. {}", scene());
    assert_eq!(
        resolve(&edited, &a, false, &[0]),
        Resolution::Anchored {
            start: 15,
            length: 4
        },
        "the stored offset is stale but the quote still locates it exactly"
    );
}

#[test]
fn deleted_text_orphans_with_text_not_found() {
    let a = capture(scene(), 4, 8, 0);
    assert_eq!(
        resolve("Something else entirely.", &a, false, &[0]),
        Resolution::Orphan(CommentOrphanReason::TextNotFound)
    );
}

#[test]
fn context_disambiguates_a_repeated_phrase() {
    let text = "he said softly. she said softly. they said softly.";
    // Anchor the middle "said", with "she " as its distinguishing prefix.
    let start = text.find("she said").unwrap() + 4;
    let a = capture(text, start, start + 4, 0);
    // Shift everything right; the offset hint is now wrong for every candidate.
    let edited = format!("Well, {text}");
    match resolve(&edited, &a, false, &[0]) {
        Resolution::Anchored { start: at, .. } => {
            let got: String = edited.chars().skip(at.saturating_sub(4)).take(8).collect();
            assert_eq!(got, "she said", "context must pick the right occurrence");
        }
        other => panic!("expected a unique match, got {other:?}"),
    }
}

#[test]
fn a_genuinely_ambiguous_quote_is_reported_not_guessed() {
    // Two identical occurrences with identical context, equidistant from the
    // stored hint. Guessing here is what produces a comment silently attached
    // to the wrong sentence.
    let text = "aXa aXa";
    let a = Anchor {
        start: 3,
        length: 1,
        prefix: "a".into(),
        exact: "X".into(),
        exact_truncated: false,
        suffix: "a".into(),
        block_ordinal: 0,
        block_span: 1,
    };
    assert_eq!(
        resolve(text, &a, false, &[0]),
        Resolution::Orphan(CommentOrphanReason::Ambiguous)
    );
}

// ── paragraph comments ──────────────────────────────────────────────────

#[test]
fn a_paragraph_comment_re_derives_its_extent_so_a_growing_paragraph_stays_covered() {
    let starts = [0usize, 10, 30];
    let a = Anchor {
        start: 10,
        length: 5,
        prefix: String::new(),
        exact: "second".into(),
        exact_truncated: false,
        suffix: String::new(),
        block_ordinal: 1,
        block_span: 1,
    };
    // The text is longer than when the anchor was captured; the extent must be
    // the block's CURRENT bounds, not the stored length.
    let text: String = std::iter::repeat_n('z', 40).collect();
    assert_eq!(
        resolve(&text, &a, true, &starts),
        Resolution::Anchored {
            start: 10,
            // 10..29 — the block's own characters. 29 is the paragraph break
            // that begins block 2, and covering it would put the mark on the
            // next line.
            length: 19
        }
    );
}

#[test]
fn a_paragraph_comment_survives_a_total_rewrite_of_its_paragraph() {
    // Its quote is gone, so a range comment would orphan — but "this paragraph"
    // still means something, so it falls back to the ordinal.
    let starts = [0usize, 10];
    let a = Anchor {
        start: 10,
        length: 4,
        prefix: String::new(),
        exact: "gone".into(),
        exact_truncated: false,
        suffix: String::new(),
        block_ordinal: 1,
        block_span: 1,
    };
    let text: String = std::iter::repeat_n('q', 25).collect();
    assert!(resolve(&text, &a, true, &starts).is_anchored());
}

#[test]
fn block_lookup_maps_offsets_to_their_containing_block() {
    let starts = [0usize, 10, 30];
    assert_eq!(block_of(&starts, 0), 0);
    assert_eq!(block_of(&starts, 9), 0);
    assert_eq!(block_of(&starts, 10), 1);
    assert_eq!(block_of(&starts, 29), 1);
    assert_eq!(block_of(&starts, 30), 2);
    assert_eq!(block_of(&starts, 999), 2);
}

#[test]
fn block_extent_of_the_last_block_runs_to_the_end_of_the_document() {
    let starts = [0usize, 10, 30];
    assert_eq!(block_extent(&starts, 42, 2, 2), (30, 42));
}

#[test]
fn block_extent_stops_short_of_the_paragraph_break() {
    // Block 1 begins at 10, so 9 is block 0's terminating break. Ending at 10
    // would draw block 0's mark down onto block 1's first line — the "bracket
    // takes one line more" bug.
    let starts = [0usize, 10, 30];
    assert_eq!(block_extent(&starts, 42, 0, 0), (0, 9));
}

#[test]
fn a_span_of_contiguous_blocks_covers_all_of_them_as_one_extent() {
    let starts = [0usize, 10, 30];
    assert_eq!(block_extent(&starts, 42, 0, 1), (0, 29));
    assert_eq!(block_extent(&starts, 42, 0, 2), (0, 42));
}

#[test]
fn a_span_running_past_the_last_block_clamps_instead_of_panicking() {
    // Blocks vanish under the writer: a three-paragraph comment survives its
    // paragraphs being merged into one.
    let starts = [0usize, 10];
    assert_eq!(block_extent(&starts, 20, 0, 9), (0, 20));
    assert_eq!(block_extent(&starts, 20, 5, 9), (10, 20));
}

// ── stored values that make no sense ────────────────────────────────────

/// A row's numbers come from a file, which a hand may have edited or a fault damaged:
/// the largest values a row can hold are re-anchored without overflowing. The sums
/// used to be plain additions, which stop a debug build and wrap in a release one.
#[test]
fn absurd_stored_values_are_reanchored_without_overflow() {
    let text = "The lamp guttered.\nIt did not go out.";
    let starts = [0usize, 19];
    let reason = CommentOrphanReason::NotOrphaned;
    for (range_start, range_length, block_ordinal_hint) in [
        (u64::MAX, u64::MAX, u64::MAX),
        (u64::MAX, 1, 0),
        (1, u64::MAX, 0),
        (u64::MAX - 1, 2, u64::MAX),
        (4, 4, u64::MAX),
    ] {
        for is_paragraph in [false, true] {
            let stored = StoredAnchor {
                is_paragraph,
                range_start,
                range_length,
                quote_prefix: "The ",
                quote_exact: "lamp",
                quote_exact_truncated: false,
                quote_suffix: " guttered.",
                block_ordinal_hint,
                orphaned: false,
                orphan_reason: &reason,
            };
            let verdict = reanchor(&stored, text, &starts);
            if let Resolution::Anchored { start, length } = verdict.resolution {
                assert!(
                    start
                        .checked_add(length)
                        .is_some_and(|end| end <= text.chars().count()),
                    "{range_start} {range_length}: anchored outside the text"
                );
            }
            // Without blocks, a paragraph comment keeps what it can of its range.
            let _ = reanchor(&stored, text, &[]);
            let _ = reanchor(&stored, "", &[]);
        }
    }
    // A truncated quote with a length the text cannot hold.
    let long: String = "x".repeat(TRUNCATED_SIDE * 2 + 1);
    let stored = StoredAnchor {
        is_paragraph: false,
        range_start: u64::MAX,
        range_length: u64::MAX,
        quote_prefix: "",
        quote_exact: &long,
        quote_exact_truncated: true,
        quote_suffix: "",
        block_ordinal_hint: 0,
        orphaned: false,
        orphan_reason: &reason,
    };
    assert_eq!(
        reanchor(&stored, text, &starts).resolution,
        Resolution::Orphan(CommentOrphanReason::TextNotFound)
    );
}

// ── a text stored anew ──────────────────────────────────────────────────

/// What `edits` say of `old` and `new`, checked: everything outside the edits is the
/// same text in both, and the edits account for every difference.
fn assert_edits_turn(old: &str, new: &str, edits: &[(usize, usize, usize)]) {
    let old: Vec<char> = old.chars().collect();
    let new: Vec<char> = new.chars().collect();
    let (mut o, mut n) = (0usize, 0usize);
    // Last edit first in the list: read it backwards to walk the text forwards.
    for &(position, removed, added) in edits.iter().rev() {
        assert!(
            position >= o,
            "edits overlap or are out of order: {edits:?}"
        );
        let kept = position - o;
        assert_eq!(old[o..position], new[n..n + kept], "{edits:?}");
        o = position + removed;
        n += kept + added;
    }
    assert_eq!(old[o..], new[n..], "{edits:?}");
}

#[test]
fn the_edits_between_two_texts_account_for_every_difference() {
    for (old, new) in [
        ("", ""),
        ("same", "same"),
        ("", "new text"),
        ("old text", ""),
        ("The lamp guttered.", "The old lamp guttered."),
        ("The lamp guttered.", "The lamp."),
        ("I recieve it", "I receive it"),
        ("one two three four five", "one 2 three 4 five"),
        ("First.\nSecond one.\nThird.", "First!\nThird.\nSecond two."),
        ("Remove the salt-bleached deck.", "Something else entirely."),
        ("l’ete 🙂 a Tokyo", "l’été 🙂 à 東京"),
        ("e\u{301}te\u{301}", "\u{e9}t\u{e9}"),
        ("  leading", "leading  "),
    ] {
        let edits = edits_between(old, new);
        assert_edits_turn(old, new, &edits);
        assert_eq!(edits.is_empty(), old == new, "{old:?} -> {new:?}");
    }
}

#[test]
fn a_corrected_word_is_narrowed_to_the_characters_that_differ() {
    // Position 5 of "I recieve it": the `ie` of the word, replaced by `ei`.
    assert_eq!(
        edits_between("I recieve it", "I receive it"),
        vec![(5, 2, 2)]
    );
    // Two corrections far apart are two edits, not one stretch between them.
    assert_eq!(
        edits_between(
            "a lamq was lit and a dooor shut",
            "a lamp was lit and a door shut"
        ),
        vec![(24, 1, 0), (5, 1, 1)]
    );
    // A word replaced by an unlike one is replaced whole.
    assert_eq!(
        edits_between("a big house", "a large house"),
        vec![(2, 3, 5)]
    );
}

fn stored_from<'a>(anchor: &'a Anchor, reason: &'a CommentOrphanReason) -> StoredAnchor<'a> {
    StoredAnchor {
        is_paragraph: false,
        range_start: anchor.start as u64,
        range_length: anchor.length as u64,
        quote_prefix: &anchor.prefix,
        quote_exact: &anchor.exact,
        quote_exact_truncated: anchor.exact_truncated,
        quote_suffix: &anchor.suffix,
        block_ordinal_hint: anchor.block_ordinal as u64,
        orphaned: false,
        orphan_reason: reason,
    }
}

/// A range comment on the first `quote` of `old`, re-anchored after `old` is replaced
/// by `new`: the text it then covers, or the reason it is lost.
fn followed(old: &str, quote: &str, new: &str) -> Result<String, CommentOrphanReason> {
    let byte = old.find(quote).expect("the quote is in the old text");
    let start = old[..byte].chars().count();
    let anchor = capture(old, start, start + quote.chars().count(), 0);
    let reason = CommentOrphanReason::NotOrphaned;
    let stored = stored_from(&anchor, &reason);
    let starts: Vec<usize> = std::iter::once(0)
        .chain(
            new.chars()
                .enumerate()
                .filter(|(_, c)| *c == '\n')
                .map(|(i, _)| i + 1),
        )
        .collect();
    let verdict = Rewrite::new(old, new, &starts).reanchor(&stored);
    match verdict.resolution {
        Resolution::Anchored { start, length } => {
            let covered: String = new.chars().skip(start).take(length).collect();
            // A comment that follows edited text stores the quote of where it now is.
            if let Some(quote) = &verdict.quote {
                assert_eq!(quote.exact, covered);
                assert_eq!((quote.start, quote.length), (start, length));
                assert_eq!(
                    resolve(new, quote, false, &starts),
                    Resolution::Anchored { start, length },
                    "the stored quote finds the same place at the next reading"
                );
            } else {
                assert_eq!(covered, quote, "an unedited quote needs no new one");
            }
            Ok(covered)
        }
        Resolution::Orphan(reason) => Err(reason),
    }
}

/// The quote alone loses a comment as soon as a letter of its text changes. Following
/// the edits keeps it wherever something of its text is left.
#[test]
fn a_comment_follows_its_text_through_a_correction_inside_it() {
    let old = "She crossed the salt-bleeched deck at dawn.";
    // By the quote alone: lost.
    let anchor = capture(old, 16, 34, 0);
    assert_eq!(anchor.exact, "salt-bleeched deck");
    assert_eq!(
        resolve(
            "She crossed the salt-bleached deck at dawn.",
            &anchor,
            false,
            &[0]
        ),
        Resolution::Orphan(CommentOrphanReason::TextNotFound)
    );
    for (quote, new, covered) in [
        // A letter corrected inside the phrase, and inside a lone word.
        (
            "salt-bleeched deck",
            "She crossed the salt-bleached deck at dawn.",
            "salt-bleached deck",
        ),
        (
            "salt-bleeched",
            "She crossed the salt-bleached deck at dawn.",
            "salt-bleached",
        ),
        // A word added inside it, and one taken out.
        (
            "salt-bleeched deck",
            "She crossed the salt-bleeched old deck at dawn.",
            "salt-bleeched old deck",
        ),
        (
            "crossed the salt-bleeched deck",
            "She crossed the deck at dawn.",
            "crossed the deck",
        ),
        // Its head or its tail rewritten: what is left of it.
        (
            "salt-bleeched deck",
            "She crossed the worn deck at dawn.",
            "deck",
        ),
        (
            "salt-bleeched deck",
            "She crossed the salt-bleeched planks at dawn.",
            "salt-bleeched",
        ),
        // Corrected, with the text before it changed too, in the same write.
        (
            "salt-bleeched deck",
            "At first light, she crossed the salt-bleached deck.",
            "salt-bleached deck",
        ),
        // Corrected, and another correction close by, inside its stored context.
        (
            "salt-bleeched deck",
            "She crosed the salt-bleached deck at dawwn.",
            "salt-bleached deck",
        ),
    ] {
        assert_eq!(followed(old, quote, new).as_deref(), Ok(covered), "{new:?}");
    }
}

#[test]
fn a_comment_whose_text_is_gone_is_still_lost() {
    let old = "Keep this sentence.\nRemove the salt-bleached deck.";
    // The paragraph rewritten, the words replaced, the words deleted.
    for new in [
        "Keep this sentence.\nSomething else entirely.",
        "Keep this sentence.\nRemove the worn planks.",
        "Keep this sentence.\nRemove the.",
        // The blank and the hyphen are all the two have in common.
        "Keep this sentence.\nRemove the worn-out thing.",
        "Keep this sentence.",
        "",
    ] {
        assert_eq!(
            followed(old, "salt-bleached deck", new),
            Err(CommentOrphanReason::TextNotFound),
            "{new:?}"
        );
    }
}

/// A comment on a word that is changed, where the same word stands elsewhere in the
/// text, stays on the word that was changed: the edits are followed before the quote
/// is looked for. Looked for first, the quote was found at the other place and the
/// comment went there.
#[test]
fn a_comment_stays_on_its_text_when_the_same_words_stand_elsewhere() {
    let old = "The lamp guttered. Far off, a second lamp answered.";
    let reason = CommentOrphanReason::NotOrphaned;
    let anchor = capture(old, 4, 8, 0);
    let stored = stored_from(&anchor, &reason);
    for (new, start, covered, moved) in [
        (
            "The lamps guttered. Far off, a second lamp answered.",
            4,
            "lamps",
            true,
        ),
        // Untouched, and a word put in before it: the first one still, further on.
        (
            "The old lamp guttered. Far off, a second lamp answered.",
            8,
            "lamp",
            true,
        ),
        // Untouched, and the other one changed.
        (
            "The lamp guttered. Far off, a second lantern answered.",
            4,
            "lamp",
            false,
        ),
    ] {
        let verdict = Rewrite::new(old, new, &[0]).reanchor(&stored);
        assert_eq!(
            verdict.resolution,
            Resolution::Anchored {
                start,
                length: covered.chars().count()
            },
            "{new:?}"
        );
        assert_eq!(verdict.changed, moved, "{new:?}");
        // The quote is stored anew exactly where the commented text was edited.
        assert_eq!(
            verdict.quote.as_ref().map(|q| q.exact.as_str()),
            (covered != "lamp").then_some(covered),
            "{new:?}"
        );
    }
    // The word replaced by another: the commented text is gone, and the same word
    // further on, which was there all along, is not where the comment goes.
    for new in [
        "The lantern guttered. Far off, a second lamp answered.",
        "The guttered. Far off, a second lamp answered.",
    ] {
        let verdict = Rewrite::new(old, new, &[0]).reanchor(&stored);
        assert_eq!(
            verdict.resolution,
            Resolution::Orphan(CommentOrphanReason::TextNotFound),
            "{new:?}"
        );
    }
    let old = "He said no. Later he said no again.";
    let anchor = capture(old, 3, 10, 0);
    let verdict = Rewrite::new(old, "He said nope. Later he said no again.", &[0])
        .reanchor(&stored_from(&anchor, &reason));
    assert_eq!(
        verdict.resolution,
        Resolution::Anchored {
            start: 3,
            length: 9
        }
    );
    assert!(verdict.changed, "it is longer");
    assert_eq!(verdict.quote.map(|q| q.exact).as_deref(), Some("said nope"));
}

/// Where the quote is still to be found, it decides, as before: a paragraph moved
/// takes its comment along, and a quote that now stands twice with nothing to choose
/// between the places is reported, not guessed.
#[test]
fn an_unedited_quote_is_still_found_by_itself() {
    assert_eq!(
        followed(
            "First.\nThe salt-bleached deck.\nLast.",
            "salt-bleached",
            "The salt-bleached deck.\nFirst, reworded.\nLast."
        )
        .as_deref(),
        Ok("salt-bleached")
    );
    assert_eq!(
        followed("Alpha beta gamma.", "beta", "q beta qq beta q"),
        Err(CommentOrphanReason::Ambiguous)
    );
}

/// Offsets are counted in Unicode scalar values: a comment after, or over, letters
/// with combining marks, characters outside the BMP and wide characters lands on its
/// own text.
#[test]
fn a_comment_follows_its_text_where_characters_are_not_bytes() {
    for (old, quote, new, covered) in [
        // An emoji (one scalar value, four bytes, two UTF-16 units) before the comment.
        (
            "Ça alors 🙂🙂 ! Le pont blanchi par le sél.",
            "blanchi par le sél",
            "Ça alors 🙂🙂🙂 ! Le pont blanchi par le sel.",
            "blanchi par le sel",
        ),
        // The correction is the accent itself, typed as a combining mark.
        (
            "Un ete\u{301} sans fin 🙂.",
            "ete\u{301} sans",
            "Un \u{e9}t\u{e9} sans fin 🙂.",
            "\u{e9}t\u{e9} sans",
        ),
        // No blanks between words, and a paragraph added before.
        (
            "東京の夜。ランプは消えた。",
            "ランプは消えた",
            "序。\n東京の夜。ランプが消えた。",
            "ランプが消えた",
        ),
        (
            "그는 갑판을 건넜다.",
            "갑판을 건넜다",
            "어제 그는 갑판을 건넜어요.",
            "갑판을 건넜어요",
        ),
        (
            "Việt Nam đẹp lám.",
            "đẹp lám",
            "Nước Việt Nam đẹp lắm.",
            "đẹp lắm",
        ),
    ] {
        assert_eq!(followed(old, quote, new).as_deref(), Ok(covered), "{new:?}");
    }
}

/// A word respelled at the very edge of a comment is still the comment's word: its
/// first letter corrected, or its ending. A word replaced by another one there is not.
#[test]
fn a_word_respelled_at_the_edge_of_a_comment_stays_inside_it() {
    let old = "She crossed the Salt-bleached deck at dawn.";
    for (quote, new, covered) in [
        (
            "Salt-bleached deck",
            "She crossed the salt-bleached deck at dawn.",
            "salt-bleached deck",
        ),
        (
            "Salt",
            "She crossed the salt-bleached deck at dawn.",
            "salt",
        ),
        // Its last letter.
        (
            "Salt-bleached deck",
            "She crossed the Salt-bleached desk at dawn.",
            "Salt-bleached desk",
        ),
        (
            "deck",
            "She crossed the Salt-bleached dech at dawn.",
            "dech",
        ),
        // Replaced, not respelled: what is typed at an edge is outside.
        (
            "Salt-bleached deck",
            "She crossed the Salt-bleached planks at dawn.",
            "Salt-bleached",
        ),
        (
            "the Salt-bleached",
            "She crossed a Salt-bleached deck at dawn.",
            "Salt-bleached",
        ),
    ] {
        assert_eq!(followed(old, quote, new).as_deref(), Ok(covered), "{new:?}");
    }
}

/// Typed text is stored in NFC, and an editor may still hold the text as it was typed:
/// a comment made there quotes the decomposed spelling, at offsets counted in it. It is
/// found in the stored text all the same, at that text's own offsets.
#[test]
fn a_quote_in_another_form_than_the_text_is_found() {
    // "Un été sans fin.", the accents typed as combining marks, and stored composed.
    let typed = "Un e\u{301}te\u{301} sans fin, a\u{300} Vie\u{323}\u{302}t Nam.";
    let stored = "Un \u{e9}t\u{e9} sans fin, \u{e0} Vi\u{1ec7}t Nam.";
    let reason = CommentOrphanReason::NotOrphaned;
    for (quote, found) in [
        ("e\u{301}te\u{301} sans", "\u{e9}t\u{e9} sans"),
        ("sans fin", "sans fin"),
        ("Vie\u{323}\u{302}t Nam", "Vi\u{1ec7}t Nam"),
    ] {
        let byte = typed.find(quote).expect("typed");
        let start = typed[..byte].chars().count();
        let anchor = capture(typed, start, start + quote.chars().count(), 0);
        let stored_anchor = stored_from(&anchor, &reason);
        let expected = stored[..stored.find(found).expect("stored")]
            .chars()
            .count();

        // At a reading of the stored text, with nothing known of the typed one.
        let verdict = reanchor(&stored_anchor, stored, &[0]);
        assert_eq!(
            verdict.resolution,
            Resolution::Anchored {
                start: expected,
                length: found.chars().count()
            },
            "{quote:?}"
        );
        let covered: String = stored
            .chars()
            .skip(expected)
            .take(found.chars().count())
            .collect();
        assert_eq!(covered, found);
        if let Some(quote) = verdict.quote {
            assert_eq!(
                quote.exact, found,
                "the quote to store is the stored text's"
            );
        }
        // And across the write that stored the typed text composed.
        let verdict = Rewrite::new(typed, stored, &[0]).reanchor(&stored_anchor);
        assert_eq!(
            verdict.resolution,
            Resolution::Anchored {
                start: expected,
                length: found.chars().count()
            }
        );
    }
    // A word of the comment corrected in the same write that composed the text.
    assert_eq!(
        followed(
            typed,
            "sans fin, a\u{300} Vie\u{323}\u{302}t",
            "Un \u{e9}t\u{e9} sans fins, \u{e0} Vi\u{1ec7}t Nam."
        )
        .as_deref(),
        Ok("sans fins, \u{e0} Vi\u{1ec7}t")
    );
    // A quote already in the text's form is not looked for twice, and an NFC quote
    // that is not there is still lost.
    let anchor = capture(stored, 3, 6, 0);
    assert_eq!(
        reanchor(&stored_from(&anchor, &reason), "Un hiver sans fin.", &[0]).resolution,
        Resolution::Orphan(CommentOrphanReason::TextNotFound)
    );
}

/// A range comment at `range` of `old`, re-anchored after `old` is replaced by `new`.
fn rewritten(old: &str, range: std::ops::Range<usize>, new: &str) -> Reanchored {
    let anchor = capture(old, range.start, range.end, 0);
    let reason = CommentOrphanReason::NotOrphaned;
    let starts: Vec<usize> = std::iter::once(0)
        .chain(
            new.chars()
                .enumerate()
                .filter(|(_, c)| *c == '\n')
                .map(|(i, _)| i + 1),
        )
        .collect();
    Rewrite::new(old, new, &starts).reanchor(&stored_from(&anchor, &reason))
}

/// A row stored before typed text was composed keeps its bytes while its paragraph is
/// not edited. A comment on a letter still spelled with its mark and on the words
/// after it stays where it is when the same text is stored again, and when another
/// paragraph is edited: nothing of it changed. Only the old text used to be composed
/// before the two were compared, so the unchanged letter read as a word replaced and
/// the comment was moved off it, its quote rewritten.
#[test]
fn a_comment_on_text_still_stored_decomposed_does_not_move_when_nothing_changed() {
    let held = "e\u{301} Z";
    let verdict = rewritten(held, 0..4, held);
    assert_eq!(
        verdict.resolution,
        Resolution::Anchored {
            start: 0,
            length: 4
        }
    );
    assert!(!verdict.changed);
    assert_eq!(verdict.quote, None);

    // An edit in another paragraph, before it and after it.
    for (old, new, at, length) in [
        ("e\u{301} Z\nA lamp.", "e\u{301} Z\nA lantern.", 0, 4),
        ("A lamp.\ne\u{301} Z", "A lantern.\ne\u{301} Z", 8, 4),
        (
            "Vie\u{323}\u{302}t Nam, e\u{326}\u{301} Z",
            "Vie\u{323}\u{302}t Nam, e\u{326}\u{301} Z!",
            0,
            10,
        ),
        (
            "Vie\u{323}\u{302}t Nam, e\u{326}\u{301} Z",
            "Vie\u{323}\u{302}t Nam, e\u{326}\u{301} Z!",
            12,
            3,
        ),
    ] {
        let len = old.chars().count();
        let range = at..(at + length).min(len);
        let moved = new.chars().count() as isize - len as isize;
        let start = if at == 8 {
            at.saturating_add_signed(moved)
        } else {
            at
        };
        let verdict = rewritten(old, range.clone(), new);
        assert_eq!(
            verdict.resolution,
            Resolution::Anchored {
                start,
                length: range.len()
            },
            "{old:?}"
        );
        assert_eq!(
            verdict.quote, None,
            "{old:?}: the same words, the same quote"
        );
    }
}

/// A write that composes a paragraph takes a mark into the letter before it, also
/// when another mark stood between the two (`e`, comma below, acute: the `é` is the
/// first and the third). A comment keeps to the characters its text became: one that
/// held the letter holds the accent that went into it, and one on the accent alone is
/// on the letter that took it, not on nothing.
#[test]
fn a_comment_keeps_to_its_text_through_a_write_that_composes_it() {
    let typed = "e\u{326}\u{301} z";
    let stored = "\u{e9}\u{326} z";
    for (range, now) in [
        (0..2, 0..2),
        (2..3, 0..1),
        (0..3, 0..2),
        (1..2, 1..2),
        (0..5, 0..4),
        (4..5, 3..4),
    ] {
        let verdict = rewritten(typed, range.clone(), stored);
        assert_eq!(
            verdict.resolution,
            Resolution::Anchored {
                start: now.start,
                length: now.len()
            },
            "{range:?}"
        );
        if let Some(quote) = verdict.quote {
            let covered: String = stored.chars().skip(now.start).take(now.len()).collect();
            assert_eq!(quote.exact, covered, "{range:?}");
        }
    }
    // The reverse cannot be stored, but a caller may hold it: a composed text set
    // against the same one decomposed is the same text.
    let verdict = rewritten(stored, 0..1, typed);
    assert_eq!(
        verdict.resolution,
        Resolution::Anchored {
            start: 0,
            length: 3
        }
    );
}

/// A paragraph comment, an orphan and a comment that had already drifted from its
/// quote are judged as before: there is no range of theirs to follow.
#[test]
fn only_a_range_comment_on_its_quote_is_followed() {
    let old = "The lamp guttered.";
    let new = "The lump guttered.";
    let anchor = capture(old, 4, 8, 0);
    let reason = CommentOrphanReason::NotOrphaned;
    let lost = CommentOrphanReason::TextNotFound;
    let rewrite = Rewrite::new(old, new, &[0]);

    let range = stored_from(&anchor, &reason);
    assert_eq!(
        rewrite.reanchor(&range).resolution,
        Resolution::Anchored {
            start: 4,
            length: 4
        }
    );
    let paragraph = StoredAnchor {
        is_paragraph: true,
        ..range
    };
    assert_eq!(
        rewrite.reanchor(&paragraph),
        reanchor(&paragraph, new, &[0])
    );
    let orphan = StoredAnchor {
        orphaned: true,
        orphan_reason: &lost,
        ..range
    };
    assert_eq!(rewrite.reanchor(&orphan), reanchor(&orphan, new, &[0]));
    let drifted = StoredAnchor {
        range_start: 9,
        ..range
    };
    assert_eq!(rewrite.reanchor(&drifted), reanchor(&drifted, new, &[0]));
}

/// Two texts whose stored place spells the quote: the one with the comment's own
/// words around it agrees more, the stale one less, and a place out of the text
/// agrees with nothing.
#[test]
fn the_context_around_a_place_tells_the_text_the_comment_was_made_in() {
    let reason = CommentOrphanReason::NotOrphaned;
    let stored = StoredAnchor {
        is_paragraph: false,
        range_start: 13,
        range_length: 3,
        quote_prefix: "The key. The ",
        quote_exact: "key",
        quote_exact_truncated: false,
        quote_suffix: ".",
        block_ordinal_hint: 0,
        orphaned: false,
        orphan_reason: &reason,
    };
    let made_in = "The key. The key.";
    let stale = "Morning. The key. The key.";
    assert!(sits_on_its_quote(&stored, made_in, &[0]));
    assert!(sits_on_its_quote(&stored, stale, &[0]));
    assert_eq!(context_agreement(&stored, made_in), 14);
    assert!(context_agreement(&stored, stale) < 14);
    assert_eq!(context_agreement(&stored, "key"), 0);
}
