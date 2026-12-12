// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

use super::*;

fn pieces(text: &str) -> Vec<&str> {
    top_blocks(text).into_iter().map(|r| &text[r]).collect()
}

/// A text is cut where a block starts outside every container, and nowhere else: a
/// quotation's lazy line, a div's blank lines and a code block's stay inside.
#[test]
fn a_text_is_cut_at_each_block_outside_every_container() {
    let text = "\nPara one\nand its second line.\n\n- a\n- b\n\n  still b\n\n> q\n> more\nlazy\n\n\
                ::: note\ninside\n\nstill inside\n:::\n\n```\ncode\n\nmore code\n```\n# Title\n\nlast";
    assert_eq!(
        pieces(text),
        [
            "\nPara one\nand its second line.\n\n",
            "- a\n",
            "- b\n\n  still b\n\n",
            "> q\n> more\nlazy\n\n",
            "::: note\ninside\n\nstill inside\n:::\n\n",
            "```\ncode\n\nmore code\n```\n",
            "# Title\n\n",
            "last",
        ]
    );
    assert_eq!(pieces(text).concat(), text, "nothing is left out");
    assert_eq!(pieces(""), [""]);
    assert_eq!(pieces("\n\n"), ["\n\n"]);
}

/// What a div or a code block leaves open holds everything after it: one piece.
#[test]
fn what_is_left_open_holds_the_rest_of_the_text() {
    assert_eq!(
        pieces("A.\n\n::: x\nin\n\n- item\n\nmore"),
        ["A.\n\n", "::: x\nin\n\n- item\n\nmore"]
    );
    assert_eq!(
        pieces("```\ncode\n\n# not a heading\n"),
        ["```\ncode\n\n# not a heading\n"]
    );
}

/// The words of a block are what follows the markers on each line, with the inline
/// Djot read: no marker, no emphasis mark, every word.
#[test]
fn the_words_of_a_block_are_read_past_its_markers() {
    let deep = format!(
        "{}the _deepest_ [words](https://example.org)\nand a *lazy* line\n",
        "> ".repeat(200)
    );
    assert_eq!(
        block_words(&deep).expect("words"),
        ["the deepest words", "and a lazy line"]
    );
    // A code block's lines are text as they stand, and its fences hold no words.
    let code = "- item\n\n  ```rust\n  let x = *1*;\n\n  x\n  ```\n";
    assert_eq!(
        block_words(code).expect("words"),
        ["item", "let x = *1*;", "x"]
    );
    // A table's ruler holds none either, and a caption is words.
    let table = "| a | _b_ |\n|---|:-:|\n| c | d |\n^ The caption\n";
    assert_eq!(
        block_words(table).expect("words"),
        ["| a | b |", "| c | d |", "The caption"]
    );
    // A heading's marks are not words, and a hard break ends a line.
    assert_eq!(block_words("## A _title_\n").expect("words"), ["A title"]);
    assert_eq!(block_words("one\\\ntwo\n").expect("words"), ["one", "two"]);
    // Words that would read as a marker on a line of their own stay words.
    assert_eq!(
        block_words("> a paragraph\n> - not an item\n> # not a heading\n").expect("words"),
        ["a paragraph", "- not an item", "# not a heading"]
    );
}

/// A line the inline pass cannot be given is kept as it is written.
#[test]
fn a_line_the_parser_cannot_be_given_keeps_its_text() {
    let slow = "[".repeat(400_000);
    assert!(
        crate::djot_depth::check(&slow).is_err(),
        "the fixture must be refused"
    );
    assert_eq!(
        block_words(&slow).expect("words"),
        std::slice::from_ref(&slow)
    );
}

/// Past the depth the scan follows, the words cannot be told from the markers.
#[test]
fn a_block_nested_past_the_scan_gives_no_words() {
    let deeper = format!("{}words\n", "> ".repeat(MAX_SCAN_DEPTH + 1));
    assert_eq!(block_words(&deeper), None);
    let at = format!("{}words\n", "> ".repeat(MAX_SCAN_DEPTH));
    assert_eq!(block_words(&at).expect("words"), ["words"]);
}
