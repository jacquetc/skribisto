// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

use proptest::prelude::*;
use skrib_format::prose_blocks::{ProseBlock, ProseRun, read_blocks, same_block};

use super::*;

/// Paragraphs as a stored text: blank lines between them, a line break at the end.
fn text(paragraphs: &[&str]) -> String {
    if paragraphs.is_empty() {
        return String::new();
    }
    format!("{}\n", paragraphs.join("\n\n"))
}

fn blocks(djot: &str) -> Vec<ProseBlock> {
    read_blocks(djot).expect("the test text reads as blocks")
}

/// Whether `hay` holds `block`, as it is or with its typed text composed, the form a
/// merge stores a block it writes afresh in.
fn holds(hay: &[ProseBlock], block: &ProseBlock) -> bool {
    hay.iter()
        .any(|b| same_block(&as_stored(b), &as_stored(block)))
}

fn merged(outcome: TextOutcome) -> String {
    match outcome {
        TextOutcome::Merged { text } => text,
        other => panic!("expected a merge, got {other:?}"),
    }
}

fn conflict_of(outcome: TextOutcome) -> (TextConflict, String) {
    match outcome {
        TextOutcome::Conflict { why, both } => (why, both),
        other => panic!("expected a conflict, got {other:?}"),
    }
}

/// Whether `outer` holds every block of `inner`.
fn holds_all(outer: &str, inner: &str) -> bool {
    let outer = blocks(outer);
    blocks(inner).iter().all(|b| holds(&outer, b))
}

// ── Byte equality first ─────────────────────────────────────────────────────────

#[test]
fn equal_sides_are_the_same_even_without_a_base() {
    assert_eq!(merge_text(None, "A.\n", "A.\n"), TextOutcome::Same);
    assert_eq!(merge_text(Some("B.\n"), "A.\n", "A.\n"), TextOutcome::Same);
}

#[test]
fn a_side_equal_to_the_base_takes_the_other() {
    assert_eq!(
        merge_text(Some("A.\n"), "A.\n", "B.\n"),
        TextOutcome::Take(Side::Other)
    );
    assert_eq!(
        merge_text(Some("A.\n"), "B.\n", "A.\n"),
        TextOutcome::Take(Side::Mine)
    );
}

#[test]
fn a_side_that_only_respelled_the_base_merges_to_the_other_change() {
    // Mine differs from the base in bytes only (no final line break): its blocks are
    // the base's, so the other side's edit is the one change.
    let base = text(&["One.", "Two."]);
    let mine = "One.\n\nTwo.";
    let other = text(&["One.", "Two, rewritten."]);
    let out = merged(merge_text(Some(&base), mine, &other));
    assert!(same_list(&blocks(&out), &blocks(&other)));
}

/// A paragraph a side typed with its accents apart is stored composed when the merge
/// writes it afresh, and kept as its bytes when it is mine's: either way the merge is a
/// merge, whichever side typed it, and the two directions hold the same text.
#[test]
fn a_paragraph_typed_with_its_accents_apart_merges_from_either_side() {
    let base = text(&["Alpha.", "Beta.", "Gamma."]);
    let mine = text(&["Alpha, mine.", "Beta.", "Gamma."]);
    let other = text(&["Alpha.", "Beta.", "Gamma e\u{301}te\u{301}."]);
    let forward = merged(merge_text(Some(&base), &mine, &other));
    let backward = merged(merge_text(Some(&base), &other, &mine));
    let wanted = text(&["Alpha, mine.", "Beta.", "Gamma \u{e9}t\u{e9}."]);
    assert_eq!(forward, wanted, "written afresh, composed");
    assert_eq!(
        backward,
        text(&["Alpha, mine.", "Beta.", "Gamma e\u{301}te\u{301}."]),
        "mine's own bytes"
    );
    assert!(same_list(
        &blocks(&forward).iter().map(as_stored).collect::<Vec<_>>(),
        &blocks(&backward).iter().map(as_stored).collect::<Vec<_>>()
    ));
    // "Both" holds each side's paragraphs once, not the whole text twice.
    let both = keep_both(Some(&base), &mine, &other);
    assert_eq!(blocks(&both).len(), 5, "{both:?}");
}

/// A block as a write stores it afresh: its runs of one style merged, then composed,
/// in the writer's own order. A letter and its mark sent as two runs are one letter.
#[test]
fn a_block_is_stored_afresh_as_the_writer_stores_it() {
    use skrib_format::convert::DjotInlineStyle;
    let run = |text: &str| ProseRun::Text {
        text: text.into(),
        style: DjotInlineStyle::default(),
    };
    let sent = ProseBlock::Paragraph(vec![run("Gamma e"), run("\u{301}t\u{e9}.")]);
    assert_eq!(
        as_stored(&sent),
        ProseBlock::Paragraph(vec![run("Gamma \u{e9}t\u{e9}.")])
    );
    let written =
        skrib_format::prose_blocks::write_blocks("", std::slice::from_ref(&sent)).expect("written");
    assert_eq!(blocks(&written), vec![as_stored(&sent)]);
}

#[test]
fn no_base_is_a_conflict_holding_both() {
    let (why, both) = conflict_of(merge_text(None, "Mine.\n", "Theirs.\n"));
    assert_eq!(why, TextConflict::NoBase);
    assert!(holds_all(&both, "Mine.\n"));
    assert!(holds_all(&both, "Theirs.\n"));
}

// ── Paragraph edits ─────────────────────────────────────────────────────────────

#[test]
fn edits_to_different_paragraphs_merge_and_keep_mine_bytes() {
    // The first paragraph is spelled unusually in mine (a soft break, runs of spaces):
    // the same block as the base's and the other's one-line spelling, so the merge keeps
    // mine's bytes for it rather than rewriting it.
    let base = text(&["An  unusual spelling,   kept.", "Two.", "Three.", "Four."]);
    let mine = text(&[
        "An  unusual\nspelling,   kept.",
        "Two, mine.",
        "Three.",
        "Four.",
    ]);
    let other = text(&[
        "An  unusual spelling,   kept.",
        "Two.",
        "Three.",
        "Four, theirs.",
    ]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(
        out,
        "An  unusual\nspelling,   kept.\n\nTwo, mine.\n\nThree.\n\nFour, theirs.\n"
    );
}

#[test]
fn edits_to_neighbouring_paragraphs_merge() {
    let base = text(&["One.", "Two.", "Three."]);
    let mine = text(&["One, mine.", "Two.", "Three."]);
    let other = text(&["One.", "Two, theirs.", "Three."]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(out, text(&["One, mine.", "Two, theirs.", "Three."]));
}

#[test]
fn one_paragraph_edited_differently_is_a_conflict() {
    let base = text(&["One.", "Two."]);
    let mine = text(&["One, mine.", "Two."]);
    let other = text(&["One, theirs.", "Two."]);
    let (why, both) = conflict_of(merge_text(Some(&base), &mine, &other));
    assert_eq!(why, TextConflict::SameRegion);
    assert_eq!(both, text(&["One, mine.", "One, theirs.", "Two."]));
}

#[test]
fn one_paragraph_edited_alike_is_taken_once() {
    let base = text(&["One.", "Two.", "Three."]);
    let mine = text(&["One, again.", "Two.", "Three."]);
    let other = text(&["One, again.", "Two.", "Three, theirs."]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(out, text(&["One, again.", "Two.", "Three, theirs."]));
}

#[test]
fn a_paragraph_split_on_one_side_merges_with_an_edit_elsewhere() {
    let base = text(&["One and two.", "Three."]);
    let mine = text(&["One", "and two.", "Three."]);
    let other = text(&["One and two.", "Three, theirs."]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(out, text(&["One", "and two.", "Three, theirs."]));
}

#[test]
fn a_split_against_an_insertion_beside_it_is_a_conflict() {
    // Where the other's new paragraph goes relative to the two halves is not known.
    let base = text(&["One and two.", "Three."]);
    let mine = text(&["One", "and two.", "Three."]);
    let other = text(&["One and two.", "New.", "Three."]);
    let (why, _) = conflict_of(merge_text(Some(&base), &mine, &other));
    assert_eq!(why, TextConflict::SameRegion);
}

// ── Insertions ──────────────────────────────────────────────────────────────────

#[test]
fn different_insertions_at_one_gap_are_a_conflict() {
    let base = text(&["One.", "Two."]);
    let mine = text(&["One.", "Mine.", "Two."]);
    let other = text(&["One.", "Theirs.", "Two."]);
    let (why, both) = conflict_of(merge_text(Some(&base), &mine, &other));
    assert_eq!(why, TextConflict::SameRegion);
    assert_eq!(both, text(&["One.", "Mine.", "Theirs.", "Two."]));
}

#[test]
fn the_same_insertion_at_one_gap_is_taken_once() {
    let base = text(&["One.", "Two.", "Three."]);
    let mine = text(&["One.", "New.", "Two.", "Three."]);
    let other = text(&["One.", "New.", "Two.", "Three, theirs."]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(out, text(&["One.", "New.", "Two.", "Three, theirs."]));
}

#[test]
fn insertions_at_different_gaps_merge_in_order() {
    let base = text(&["One.", "Two.", "Three."]);
    let mine = text(&["Mine first.", "One.", "Two.", "Three."]);
    let other = text(&["One.", "Two.", "Theirs.", "Three.", "Theirs last."]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(
        out,
        text(&[
            "Mine first.",
            "One.",
            "Two.",
            "Theirs.",
            "Three.",
            "Theirs last."
        ])
    );
}

#[test]
fn an_insertion_beside_an_edited_paragraph_merges() {
    let base = text(&["One.", "Two."]);
    let mine = text(&["One, mine.", "Two."]);
    let other = text(&["One.", "Theirs.", "Two."]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(out, text(&["One, mine.", "Theirs.", "Two."]));
}

// ── Deletions ───────────────────────────────────────────────────────────────────

#[test]
fn a_deletion_against_an_edit_of_that_paragraph_is_a_conflict() {
    let base = text(&["One.", "Two.", "Three."]);
    let mine = text(&["One.", "Three."]);
    let other = text(&["One.", "Two, theirs.", "Three."]);
    let (why, both) = conflict_of(merge_text(Some(&base), &mine, &other));
    assert_eq!(why, TextConflict::SameRegion);
    assert!(holds_all(&both, &other));
    // Swapped, the same.
    let (why, _) = conflict_of(merge_text(Some(&base), &other, &mine));
    assert_eq!(why, TextConflict::SameRegion);
}

#[test]
fn a_deletion_of_an_untouched_paragraph_is_kept() {
    let base = text(&["One.", "Two.", "Three."]);
    let mine = text(&["One.", "Three."]);
    let other = text(&["One.", "Two.", "Three, theirs."]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(out, text(&["One.", "Three, theirs."]));
}

#[test]
fn the_same_deletion_on_both_sides_is_one_deletion() {
    let base = text(&["One.", "Two.", "Three.", "Four."]);
    let mine = text(&["One.", "Three.", "Four."]);
    // The other side deleted "Two." too, and put a new paragraph first.
    let other = text(&["Start.", "One.", "Three.", "Four."]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(out, text(&["Start.", "One.", "Three.", "Four."]));
}

#[test]
fn a_deletion_overlapping_a_smaller_one_merges() {
    let base = text(&["One.", "Two.", "Three.", "Four."]);
    let mine = text(&["One.", "Four."]);
    let other = text(&["One.", "Two.", "Four."]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(out, text(&["One.", "Four."]));
}

#[test]
fn an_insertion_inside_a_deleted_passage_is_a_conflict() {
    let base = text(&["One.", "Two.", "Three.", "Four."]);
    let mine = text(&["One.", "Four."]);
    let other = text(&["One.", "Two.", "Theirs.", "Three.", "Four."]);
    let (why, both) = conflict_of(merge_text(Some(&base), &mine, &other));
    assert_eq!(why, TextConflict::SameRegion);
    assert!(holds_all(&both, &other));
}

#[test]
fn emptying_the_text_against_an_edit_is_a_conflict() {
    let base = text(&["One.", "Two."]);
    let other = text(&["One.", "Two, theirs."]);
    let (why, both) = conflict_of(merge_text(Some(&base), "", &other));
    assert_eq!(why, TextConflict::SameRegion);
    assert_eq!(both, other);
    let (why, _) = conflict_of(merge_text(Some(&base), &other, ""));
    assert_eq!(why, TextConflict::SameRegion);
}

#[test]
fn emptying_the_text_against_an_addition_at_its_end_is_a_conflict() {
    let base = text(&["One.", "Two."]);
    let other = text(&["One.", "Two.", "Three."]);
    let (why, _) = conflict_of(merge_text(Some(&base), "\n", &other));
    assert_eq!(why, TextConflict::SameRegion);
}

#[test]
fn emptying_the_text_against_a_respelling_takes_the_empty_text() {
    let base = text(&["One.", "Two."]);
    let other = "One.\n\nTwo.";
    let out = merged(merge_text(Some(&base), "", other));
    assert_eq!(out, "");
}

// ── Moves ───────────────────────────────────────────────────────────────────────

#[test]
fn a_move_against_a_deletion_is_a_conflict() {
    let base = text(&["One.", "Two.", "Three."]);
    let mine = text(&["Two.", "Three.", "One."]);
    let other = text(&["Two.", "Three."]);
    let (why, both) = conflict_of(merge_text(Some(&base), &mine, &other));
    assert_eq!(why, TextConflict::SameRegion);
    assert!(holds_all(&both, &mine));
    let (why, _) = conflict_of(merge_text(Some(&base), &other, &mine));
    assert_eq!(why, TextConflict::SameRegion);
}

#[test]
fn a_move_against_an_edit_is_a_conflict() {
    let base = text(&["One.", "Two.", "Three."]);
    let mine = text(&["Two.", "Three.", "One."]);
    let other = text(&["One, theirs.", "Two.", "Three."]);
    let (why, _) = conflict_of(merge_text(Some(&base), &mine, &other));
    assert_eq!(why, TextConflict::SameRegion);
}

#[test]
fn one_paragraph_moved_to_two_places_is_a_conflict() {
    let base = text(&["One.", "Two.", "Three.", "Four."]);
    let mine = text(&["Two.", "Three.", "Four.", "One."]);
    let other = text(&["Two.", "One.", "Three.", "Four."]);
    let (why, both) = conflict_of(merge_text(Some(&base), &mine, &other));
    assert_eq!(why, TextConflict::SameRegion);
    assert!(holds_all(&both, &mine));
}

#[test]
fn a_move_against_an_edit_elsewhere_merges() {
    let base = text(&["One.", "Two.", "Three."]);
    let mine = text(&["Two.", "One.", "Three."]);
    let other = text(&["One.", "Two.", "Three, theirs."]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(out, text(&["Two.", "One.", "Three, theirs."]));
}

// ── Locked blocks ───────────────────────────────────────────────────────────────

const LIST: &str = "- apples\n- pears";
const TABLE: &str = "| a | b |\n|---|---|\n| 1 | 2 |";

#[test]
fn a_list_changed_on_both_sides_is_a_conflict() {
    let base = text(&["One.", LIST, "Two."]);
    let mine = text(&["One.", "- apples\n- pears\n- plums", "Two."]);
    let other = text(&["One.", "- apples\n- figs", "Two."]);
    let (why, both) = conflict_of(merge_text(Some(&base), &mine, &other));
    assert_eq!(why, TextConflict::SameRegion);
    // The two lists stand side by side in "Both", which reads them as one list: the
    // fallback keeps every byte of both texts instead.
    assert!(both.contains("- plums") && both.contains("- figs"));
}

#[test]
fn a_list_changed_alike_on_both_sides_is_taken_once() {
    let base = text(&["One.", LIST, "Two."]);
    let mine = text(&["One.", "- apples\n- plums", "Two."]);
    let other = text(&["One.", "- apples\n- plums", "Two, theirs."]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(out, text(&["One.", "- apples\n- plums", "Two, theirs."]));
}

#[test]
fn a_list_and_a_table_changed_on_different_sides_merge() {
    let base = text(&["One.", LIST, "Two.", TABLE]);
    let mine = text(&["One.", "- apples\n- plums", "Two.", TABLE]);
    let other = text(&["One.", LIST, "Two.", "| a | b |\n|---|---|\n| 1 | 3 |"]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(
        out,
        text(&[
            "One.",
            "- apples\n- plums",
            "Two.",
            "| a | b |\n|---|---|\n| 1 | 3 |"
        ])
    );
}

#[test]
fn a_table_changed_on_both_sides_is_a_conflict() {
    let base = text(&["One.", TABLE]);
    let mine = text(&["One.", "| a | b |\n|---|---|\n| 1 | 4 |"]);
    let other = text(&["One.", "| a | b |\n|---|---|\n| 5 | 2 |"]);
    let (why, both) = conflict_of(merge_text(Some(&base), &mine, &other));
    assert_eq!(why, TextConflict::SameRegion);
    assert!(holds_all(&both, &mine) && holds_all(&both, &other));
}

#[test]
fn a_merge_that_would_run_two_lists_together_is_not_mergeable() {
    // Mine deletes the paragraph after a list; the other turns the paragraph after that
    // into a second list. Each alone is fine, but the merged blocks are two lists with
    // nothing between them, which Djot reads as one list.
    let base = text(&["- a", "Middle.", "Tail."]);
    let mine = text(&["- a", "Tail."]);
    let other = text(&["- a", "Middle.", "- b"]);
    let (why, both) = conflict_of(merge_text(Some(&base), &mine, &other));
    assert_eq!(why, TextConflict::NotMergeable);
    assert!(both.contains("Middle.") && both.contains("Tail.") && both.contains("- b"));
}

// ── Footnotes ───────────────────────────────────────────────────────────────────

#[test]
fn a_footnote_label_added_on_both_sides_is_a_conflict() {
    let base = text(&["One.", "Two."]);
    let mine = text(&["One.[^n1]", "Two."]);
    let other = text(&["One.", "Two.[^n1]"]);
    let (why, both) = conflict_of(merge_text(Some(&base), &mine, &other));
    assert_eq!(why, TextConflict::FootnoteLabels);
    assert!(holds_all(&both, &mine) && holds_all(&both, &other));
}

#[test]
fn footnote_labels_added_apart_merge() {
    let base = text(&["One.[^n1]", "Two."]);
    let mine = text(&["One.[^n1]", "Two.[^n2]"]);
    let other = text(&["One.[^n1] And more.[^n3]", "Two."]);
    let out = merged(merge_text(Some(&base), &mine, &other));
    assert_eq!(out, text(&["One.[^n1] And more.[^n3]", "Two.[^n2]"]));
}

#[test]
fn a_label_both_kept_from_the_base_is_no_collision() {
    let base = text(&["One.[^n1]", "Two."]);
    let mine = text(&["One.[^n1] Mine.", "Two."]);
    let other = text(&["One.[^n1]", "Two, theirs."]);
    merged(merge_text(Some(&base), &mine, &other));
}

#[test]
fn footnote_labels_are_found_in_references_and_definitions() {
    let labels = footnote_labels("A[^x] and \\[^not] and `[^code]`.\n\n[^def]: body\n[^\n");
    let expected: BTreeSet<&str> = ["x", "code", "def"].into_iter().collect();
    assert_eq!(labels, expected);
}

// ── Texts that do not read as blocks ────────────────────────────────────────────

fn too_deep() -> String {
    format!("{}deep\n", "> ".repeat(200))
}

#[test]
fn an_unreadable_side_is_not_mergeable_and_both_keeps_every_byte() {
    let base = text(&["One."]);
    let deep = too_deep();
    let other = text(&["One, theirs."]);
    let (why, both) = conflict_of(merge_text(Some(&base), &deep, &other));
    assert_eq!(why, TextConflict::NotMergeable);
    assert_eq!(both, format!("{deep}\n{other}"));
}

#[test]
fn an_unreadable_base_is_not_mergeable() {
    let deep = too_deep();
    let mine = text(&["One."]);
    let other = text(&["Two."]);
    let (why, both) = conflict_of(merge_text(Some(&deep), &mine, &other));
    assert_eq!(why, TextConflict::NotMergeable);
    assert_eq!(both, text(&["One.", "Two."]));
}

// ── keep_both ───────────────────────────────────────────────────────────────────

#[test]
fn keep_both_puts_the_others_blocks_after_their_predecessor() {
    let mine = text(&["One.", "Mine.", "Two.", "Three."]);
    let other = text(&["Start.", "One.", "Two.", "Theirs.", "Three."]);
    assert_eq!(
        keep_both(None, &mine, &other),
        text(&["Start.", "One.", "Mine.", "Two.", "Theirs.", "Three."])
    );
}

#[test]
fn keep_both_keeps_mine_bytes() {
    let mine = "Odd\n  spelling.\n\nTwo.\n";
    let other = text(&["Odd spelling.", "Theirs."]);
    let both = keep_both(None, mine, &other);
    assert!(both.starts_with("Odd\n  spelling."), "{both}");
    assert!(both.contains("Theirs."));
}

#[test]
fn keep_both_falls_back_to_both_texts_when_lists_would_join() {
    let mine = "- a\n";
    let other = "- b\n";
    assert_eq!(keep_both(None, mine, other), "- a\n\n- b\n");
}

#[test]
fn keep_both_with_an_empty_side_is_the_other() {
    assert_eq!(keep_both(None, "", "One.\n"), "One.\n");
    assert_eq!(keep_both(None, "One.\n", ""), "One.\n");
}

#[test]
fn one_after_the_other_always_leaves_a_blank_line() {
    assert_eq!(one_after_the_other("a", "b"), "a\n\nb");
    assert_eq!(one_after_the_other("a\n", "b"), "a\n\nb");
    assert_eq!(one_after_the_other("a\n\n", "b"), "a\n\nb");
    assert_eq!(one_after_the_other("  ", "b"), "  b");
}

// ── Properties ──────────────────────────────────────────────────────────────────

/// One random edit of a list of paragraphs.
#[derive(Debug, Clone)]
enum Op {
    /// Replace the paragraph at (index modulo length) with a pool paragraph.
    Replace(usize, usize),
    /// Insert a pool paragraph at (index modulo length + 1).
    Insert(usize, usize),
    /// Delete the paragraph at (index modulo length).
    Delete(usize),
}

/// New paragraphs come from a small pool, so that both sides sometimes make the same
/// change and sometimes put the same paragraph at two places. Some are typed with
/// their accents apart, as a keyboard may give them.
fn pool(k: usize) -> String {
    if k >= 4 {
        format!("New e\u{301}te\u{301} {k}.")
    } else {
        format!("New {k}.")
    }
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (any::<usize>(), 0..6usize).prop_map(|(i, k)| Op::Replace(i, k)),
        (any::<usize>(), 0..6usize).prop_map(|(i, k)| Op::Insert(i, k)),
        any::<usize>().prop_map(Op::Delete),
    ]
}

fn apply(base: &[String], ops: &[Op]) -> Vec<String> {
    let mut out = base.to_vec();
    for op in ops {
        match *op {
            Op::Replace(i, k) if !out.is_empty() => {
                let at = i % out.len();
                out[at] = pool(k);
            }
            Op::Insert(i, k) => {
                let at = i % (out.len() + 1);
                out.insert(at, pool(k));
            }
            Op::Delete(i) if !out.is_empty() => {
                out.remove(i % out.len());
            }
            _ => {}
        }
    }
    out
}

fn as_text(paragraphs: &[String]) -> String {
    let refs: Vec<&str> = paragraphs.iter().map(String::as_str).collect();
    text(&refs)
}

/// A base of distinct short paragraphs and two edited copies of it.
fn three() -> impl Strategy<Value = (String, String, String)> {
    (
        0..8usize,
        prop::collection::vec(op(), 0..5),
        prop::collection::vec(op(), 0..5),
    )
        .prop_map(|(n, ours, theirs)| {
            let base: Vec<String> = (0..n).map(|i| format!("Base {i}.")).collect();
            (
                as_text(&base),
                as_text(&apply(&base, &ours)),
                as_text(&apply(&base, &theirs)),
            )
        })
}

/// The class of an outcome, as seen from the other side when `swapped`.
fn class(outcome: &TextOutcome, swapped: bool) -> String {
    match outcome {
        TextOutcome::Same => "same".into(),
        TextOutcome::Take(side) => {
            let side = if swapped { side.opposite() } else { *side };
            format!("take {side:?}")
        }
        TextOutcome::Merged { .. } => "merged".into(),
        TextOutcome::Conflict { why, .. } => format!("conflict {why:?}"),
    }
}

/// The text an outcome stores.
fn stored(outcome: &TextOutcome, mine: &str, other: &str) -> String {
    match outcome {
        TextOutcome::Same | TextOutcome::Take(Side::Mine) => mine.to_string(),
        TextOutcome::Take(Side::Other) => other.to_string(),
        TextOutcome::Merged { text } => text.clone(),
        TextOutcome::Conflict { both, .. } => both.clone(),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn equal_sides_are_the_same((base, a, _b) in three()) {
        prop_assert_eq!(merge_text(Some(&base), &a, &a), TextOutcome::Same);
    }

    #[test]
    fn only_mine_changed_takes_mine((base, a, _b) in three()) {
        let expected = if a == base { TextOutcome::Same } else { TextOutcome::Take(Side::Mine) };
        prop_assert_eq!(merge_text(Some(&base), &a, &base), expected);
    }

    #[test]
    fn only_the_other_changed_takes_the_other((base, a, _b) in three()) {
        let expected = if a == base { TextOutcome::Same } else { TextOutcome::Take(Side::Other) };
        prop_assert_eq!(merge_text(Some(&base), &base, &a), expected);
    }

    #[test]
    fn swapping_the_sides_changes_nothing((base, a, b) in three()) {
        let forward = merge_text(Some(&base), &a, &b);
        let backward = merge_text(Some(&base), &b, &a);
        prop_assert_eq!(class(&forward, false), class(&backward, true));
        if let (TextOutcome::Merged { text: x }, TextOutcome::Merged { text: y }) =
            (&forward, &backward)
        {
            let stored = |t: &str| blocks(t).iter().map(as_stored).collect::<Vec<_>>();
            prop_assert!(same_list(&stored(x), &stored(y)), "{x:?} against {y:?}");
        }
    }

    #[test]
    fn nothing_is_lost((base, a, b) in three()) {
        let outcome = merge_text(Some(&base), &a, &b);
        let (base_blocks, mine, other) = (blocks(&base), blocks(&a), blocks(&b));
        match &outcome {
            TextOutcome::Merged { text } => {
                let out = blocks(text);
                for block in mine.iter().chain(&other) {
                    if !holds(&base_blocks, block) {
                        prop_assert!(holds(&out, block), "{block:?} lost from {text:?}");
                    }
                }
                for block in &base_blocks {
                    if holds(&mine, block) && holds(&other, block) {
                        prop_assert!(holds(&out, block), "kept {block:?} lost from {text:?}");
                    }
                }
            }
            TextOutcome::Conflict { both, .. } => {
                let out = blocks(both);
                for block in mine.iter().chain(&other) {
                    prop_assert!(holds(&out, block), "{block:?} lost from {both:?}");
                }
            }
            TextOutcome::Same | TextOutcome::Take(_) => {}
        }
    }

    #[test]
    fn merging_a_merge_again_loses_nothing((base, a, b) in three()) {
        let TextOutcome::Merged { text } = merge_text(Some(&base), &a, &b) else {
            return Ok(());
        };
        let base_blocks = blocks(&base);
        for side in [&a, &b] {
            let again = merge_text(Some(&base), &text, side);
            let out = blocks(&stored(&again, &text, side));
            for block in blocks(&text).iter().chain(&blocks(side)) {
                if !holds(&base_blocks, block) {
                    prop_assert!(holds(&out, block), "{block:?} lost by {again:?}");
                }
            }
        }
    }

    #[test]
    fn keep_both_holds_every_block((_base, a, b) in three()) {
        let both = keep_both(None, &a, &b);
        let out = blocks(&both);
        for block in blocks(&a).iter().chain(&blocks(&b)) {
            prop_assert!(holds(&out, block));
        }
    }
}
