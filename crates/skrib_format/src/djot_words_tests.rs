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

/// Code going on over a line break holds the lines after it as text as they stand.
/// Read alone, such a line is a picture, an attribute, a symbol or a footnote's mark,
/// which show nothing, so the paragraph is read whole: one entry, every word of it.
#[test]
fn code_going_on_over_a_line_break_keeps_what_its_lines_alone_would_not_show() {
    let cases: &[(&str, &[&str])] = &[
        // Code nothing closes runs to the end of the paragraph.
        ("lamp\n`\n![night](u)\n", &["lamp  ![night](u)"]),
        ("> lamp\n> `\n> ![night](u)\n", &["lamp  ![night](u)"]),
        ("a `1\n2\n3\n4\n![p](u)\n", &["a 1 2 3 4 ![p](u)"]),
        // Closed on the next line, after marks of every kind.
        (
            "a `b\n{#lamp} :night: word[^n]` c\n",
            &["a b {#lamp} :night: word[^n] c"],
        ),
        // In a heading and in a list item, whose next item is read as before.
        ("# A `title\n{.c} goes` on\n", &["A title {.c} goes on"]),
        (
            "- item `one\n  ![p](u)` two\n- next\n",
            &["item one ![p](u) two", "next"],
        ),
        // What the line alone would not show need hold no letter.
        (
            "a `b\n![\u{1f600}](\u{1f319})`\n",
            &["a b ![\u{1f600}](\u{1f319})"],
        ),
        // A hard break inside the code is the paragraph's line break all the same.
        ("a `b\\\n![p](u)`\n", &["a b ![p](u)"]),
        // Only the paragraph that needs it: those around it keep a line to an entry.
        (
            "one\\\ntwo\n\na `b\n![p](u)`\n\n```\nraw `\n```\nlast `x\n![q](u)\n",
            &["one", "two", "a b ![p](u)", "raw `", "last x ![q](u)"],
        ),
    ];
    for (block, words) in cases {
        assert_eq!(&block_words(block).expect("words"), words, "{block:?}");
    }
}

/// Code is not the only thing that goes on over a line break and changes how the next
/// line reads: a formula does, and a comment, by taking the mark that would have
/// opened code there. Whatever does, the paragraph read whole is what is compared.
#[test]
fn what_shifts_the_marks_of_a_later_line_is_found_by_reading_the_paragraph_whole() {
    // The formula ends at the first mark of the second line, so `{#lamp}` is code.
    // Alone, that line reads ` word ` as code and `{#lamp}` as an attribute.
    assert_eq!(
        block_words("$`a\nb` word `{#lamp}` x\n").expect("words"),
        ["word {#lamp} x"]
    );
    // The comment ends on the second line, past its first mark.
    assert_eq!(
        block_words("a {% x\n` %} `{#lamp}` `\n").expect("words"),
        ["a  {#lamp}"]
    );
}

/// A paragraph whose lines alone show every word it shows whole keeps a line to an
/// entry, as before: code closed on its own line or holding no mark, emphasis and
/// quotation marks closed on another line, a hard break, a picture described over two
/// lines (which read alone are text, and more than the paragraph shows).
#[test]
fn a_paragraph_whose_lines_alone_show_every_word_keeps_a_line_to_an_entry() {
    let cases: &[(&str, &[&str])] = &[
        ("a `b\nc` d\n", &["a b", "c d"]),
        (
            "use `code` here\nand a ![picture](u) there\n",
            &["use code here", "and a  there"],
        ),
        ("_one\ntwo_\n", &["_one", "two_"]),
        ("one\\\ntwo\\\nthree\n", &["one", "two", "three"]),
        (
            "\"one\ntwo\" -- three...\n",
            &["\u{201c}one", "two\u{201d} \u{2013} three\u{2026}"],
        ),
        ("![a\npicture](u) after\n", &["![a", "picture](u) after"]),
        // Quotation marks turned another way by the line alone are no other words.
        (
            "'one\ntwo' and \"three\nfour\"\n",
            &[
                "\u{2019}one",
                "two\u{2019} and \u{201c}three",
                "four\u{201d}",
            ],
        ),
        (
            "one ``two\n`{=html} three`` four\n",
            &["one two", "{=html} three`` four"],
        ),
    ];
    for (block, words) in cases {
        assert_eq!(&block_words(block).expect("words"), words, "{block:?}");
    }
}

/// A paragraph that cannot be read whole (its lines, a space apart, are past what the
/// inline pass can be given) has nothing to say that its lines read alone show every
/// word: they are kept as written. The paragraphs of one line around it are read.
#[test]
fn a_paragraph_that_cannot_be_read_whole_keeps_its_lines_as_written() {
    let lines = 12_000;
    let block = format!("::: x\n_read_\n\n{}\n_read_ too\n", "*a*[\n".repeat(lines));
    let whole = format!("x {}\n", "*a*[ ".repeat(lines));
    assert!(
        crate::djot_depth::check(&whole).is_err(),
        "the fixture must be refused when its lines are a space apart"
    );
    assert!(
        crate::djot_depth::check("x *a*[\n").is_ok(),
        "and accepted a line at a time"
    );
    let words = block_words(&block).expect("words");
    assert_eq!(words.len(), lines + 2);
    assert_eq!(words[0], "read");
    assert!(words[1..=lines].iter().all(|line| line == "*a*["));
    assert_eq!(words[lines + 1], "read too");
}
