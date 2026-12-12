// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What [`storable_djot`] must be true of for every text an editor can hand it, not
//! for the cases the other tests name: what it gives is a text a load accepts, the
//! same text as was written unless it says otherwise, and storing it again gives the
//! same bytes.
//!
//! The texts are lines built from pieces chosen for where they land: every character
//! Djot gives a meaning to, letters in both forms, a character composing must leave
//! alone, links found by a definition and by a heading, and quotations nested past
//! what a load accepts.

use proptest::prelude::*;

use super::*;
use skribisto_model::text_form::composed;

const PIECES: &[&str] = &[
    "lamp",
    "night",
    " ",
    "\u{e9}t\u{e9}",
    "e\u{301}te\u{301}",
    "a\u{302}\u{301}",
    // Marks of several classes, in the order they are stored in and in others.
    "e\u{326}\u{301}",
    "e\u{301}\u{326}",
    "o\u{31b}\u{323}\u{302}",
    "\u{1ebf}\u{323}",
    "\u{2126}",
    "\u{f900}",
    "*",
    "_",
    "{*",
    "*}",
    "`",
    "``",
    "[",
    "]",
    "(",
    ")",
    "{",
    "}",
    "\\",
    "#",
    "|",
    "^",
    "~",
    "=",
    "<",
    ">",
    "\"",
    "...",
    "--",
    "$`",
    "![",
    "](u)",
    "[^n]",
    "://",
    ":a:",
    "\t",
    "\u{a0}",
    "{.c}",
    "{=",
    "=}",
    "%",
    "[e\u{301}te\u{301}][]",
    "[\u{e9}t\u{e9}][]",
    "[lamp][e\u{301}]",
    "[night](e\u{301})",
    "`e\u{301}`",
];

/// What a line of pieces can open with, the pieces then being its text.
const STARTS: &[&str] = &[
    "", "", "", "", "# ", "## ", "- ", "+ ", "1. ", "> ", "> > ", ": ", "  ", "| ", "[^n]: ",
];

/// Lines that are markup whole, with no word of the text in them.
const MARKUP_LINES: &[&str] = &["```", "* * *", "[e\u{301}]: u", "{.c}", "::: x", ":::"];

fn a_line() -> impl Strategy<Value = String> {
    prop_oneof![
        12 => (
            proptest::sample::select(STARTS),
            proptest::collection::vec(proptest::sample::select(PIECES), 0..6),
        )
            .prop_map(|(start, pieces)| format!("{start}{}", pieces.concat())),
        3 => proptest::sample::select(MARKUP_LINES).prop_map(str::to_string),
        // A quotation, or a list, nested past what a load accepts.
        1 => (97usize..130, proptest::sample::select(vec!["> ", "- "]))
            .prop_map(|(depth, mark)| format!("{}lamp e\u{301}te\u{301}", mark.repeat(depth))),
    ]
}

fn a_text() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        (
            a_line(),
            proptest::sample::select(vec!["\n", "\n", "\n\n", "\r\n"]),
        ),
        0..8,
    )
    .prop_map(|lines| {
        lines
            .into_iter()
            .map(|(line, end)| format!("{line}{end}"))
            .collect()
    })
}

/// How many times each word the pieces are made of stands in `text`, composed.
fn words_of(text: &str) -> [usize; 3] {
    let text = composed(text);
    ["lamp", "night", "\u{e9}t\u{e9}"].map(|word| text.matches(word).count())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 3000, ..ProptestConfig::default() })]

    #[test]
    fn a_text_given_for_storing_is_stored_as_a_load_accepts_and_settles(djot in a_text()) {
        let stored = match storable_djot(djot.clone()) {
            Ok(stored) => stored,
            Err(e) => return Err(TestCaseError::fail(format!("not stored at all: {e}"))),
        };
        prop_assert!(
            crate::djot_depth::check(&stored.djot).is_ok(),
            "a load refuses what was stored: {:?}",
            stored.djot
        );
        prop_assert_eq!(
            stored.flattened,
            crate::djot_depth::admit(djot.clone()).is_err(),
            "said to be stored otherwise than written when a load refuses it, and only then"
        );

        // The same text, unless said otherwise.
        if !stored.flattened {
            let was = djot_plain_text(&djot).expect("a text a load accepts is read");
            let is = djot_plain_text(&stored.djot).expect("what was stored is read");
            prop_assert_eq!(
                composed(&was.0),
                composed(&is.0),
                "stored as {:?}",
                stored.djot
            );
            prop_assert_eq!(was.1.len(), is.1.len(), "stored as {:?}", stored.djot);
            prop_assert_eq!(
                link_targets(&djot),
                link_targets(&stored.djot),
                "stored as {:?}",
                stored.djot
            );
        } else {
            // Its words, at the least: none is dropped with the formatting. Counted in
            // the Djot itself, since a block stored as written may hold a word where
            // the plain text shows none (in math, say), and block by block: a formula
            // is no word, nor is the label a picture or a link is found by, so a block
            // holding either may lose what stands in it when it is stored as its
            // words. Every other block keeps every word, whatever the rest holds.
            djot_plain_text(&stored.djot).expect("what was stored is read");
            let kept = words_of(&stored.djot);
            let mut owed = [0usize; 3];
            for range in crate::djot_words::top_blocks(&djot) {
                let block = &djot[range];
                if !block.contains("$`") && !block.contains("][") {
                    for (owed, has) in owed.iter_mut().zip(words_of(block)) {
                        *owed += has;
                    }
                }
            }
            prop_assert!(
                kept.iter().zip(owed).all(|(kept, owed)| *kept >= owed),
                "{:?} kept of {:?} owed, stored as {:?}",
                kept,
                owed,
                stored.djot
            );
        }
        // No text given here holds the character a document shows a picture by: none
        // is stored.
        prop_assert!(!stored.djot.contains(OBJECT_ANCHOR), "{:?}", stored.djot);

        // Stored again, by an editor that read it back: the same bytes, and nothing
        // more to say.
        let again = storable_djot(stored.djot.clone()).expect("stored again");
        prop_assert_eq!(&again.djot, &stored.djot, "a second store");
        prop_assert!(!again.flattened);
        prop_assert_eq!(
            &stored_whatever_it_holds(stored.djot.clone()).djot,
            &stored.djot,
            "the rule of a join"
        );
    }
}
