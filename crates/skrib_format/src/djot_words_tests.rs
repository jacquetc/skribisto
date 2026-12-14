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
    // The paragraph's line break is a space, as a document shows it: one entry.
    assert_eq!(
        block_words(&deep).expect("words"),
        ["the deepest words and a lazy line"]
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
        ["a paragraph - not an item # not a heading"]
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

/// What a document shows for `djot`, a line to an entry: the rule a block's words
/// are held to. The break a document shows inside a paragraph is a line of its own.
fn document_shows(djot: &str) -> Vec<String> {
    let doc = TextDocument::new();
    doc.set_djot(djot).expect("set").wait().expect("read");
    doc.to_plain_text()
        .expect("text")
        .replace(crate::convert::OBJECT_ANCHOR, "")
        .split(['\n', '\u{2028}'])
        .map(|line| crate::convert::trim_djot_whitespace(line).to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

/// The words of `block` are what a document shows for it, and are `words`: both are
/// asked, so that neither the reader nor the list of cases can drift from the rule.
/// For a block of paragraphs, headings and quotations only: a document shows a table
/// and a caption otherwise than as their words.
fn assert_words(block: &str, words: &[&str]) {
    assert_eq!(block_words(block).expect("words"), words, "{block:?}");
    assert_eq!(document_shows(block), words, "the document, for {block:?}");
}

/// Code going on over a line break holds the lines after it as text as they stand.
/// Read alone, such a line is a picture, an attribute, a symbol or a footnote's mark,
/// which show nothing; read in its paragraph it is the characters written, on a line
/// of its own, as the document shows the break inside the code.
#[test]
fn code_going_on_over_a_line_break_is_the_characters_written() {
    // Code nothing closes runs to the end of the paragraph.
    assert_words("lamp\n`\n![night](u)\n", &["lamp", "![night](u)"]);
    assert_words("> lamp\n> `\n> ![night](u)\n", &["lamp", "![night](u)"]);
    assert_words(
        "a `1\n2\n3\n4\n![p](u)\n",
        &["a 1", "2", "3", "4", "![p](u)"],
    );
    // Closed on the next line, after marks of every kind.
    assert_words(
        "a `b\n{#lamp} :night: word[^n]` c\n",
        &["a b", "{#lamp} :night: word[^n] c"],
    );
    // In a heading and in a list item, whose next item is read as before.
    assert_words("# A `title\n{.c} goes` on\n", &["A title", "{.c} goes on"]);
    assert_words(
        "- item `one\n  ![p](u)` two\n- next\n",
        &["item one", "![p](u) two", "next"],
    );
    // No letter is needed for it to be text.
    assert_words(
        "a `b\n![\u{1f600}](\u{1f319})`\n",
        &["a b", "![\u{1f600}](\u{1f319})"],
    );
    assert_words("a `\n{} ![]() [^-]\n", &["a", "{} ![]() [^-]"]);
    assert_words("a `\n:-: :+: {#-}\n", &["a", ":-: :+: {#-}"]);
    // A backslash ending a line of code is a character of the code, not a hard break.
    assert_words("a `b\\\n![p](u)`\n", &["a b\\", "![p](u)"]);
    assert_words("a `x\\\n{#y} z\\\nw` v\n", &["a x\\", "{#y} z\\", "w v"]);
    // Dashes, quotation marks and dots in code are the ones typed.
    assert_words("run `rm\n--force x` now\n", &["run rm", "--force x now"]);
    assert_words(
        "say `echo\n\"it's\" ...` ok\n",
        &["say echo", "\"it's\" ... ok"],
    );
    // Code of two marks holds a single one, and what looks like a raw format.
    assert_words(
        "one ``two\n`{=html} three`` four\n",
        &["one two", "`{=html} three four"],
    );
    // The paragraphs around such a one are read as they always were.
    assert_words(
        "one\\\ntwo\n\na `b\n![p](u)`\n\n```\nraw `\n```\nlast `x\n![q](u)\n",
        &["one", "two", "a b", "![p](u)", "raw `", "last x", "![q](u)"],
    );
}

/// A formula and a comment going on over a line break take the mark that would have
/// opened code on the next line, so what stands after it is read otherwise than the
/// line alone would be.
#[test]
fn a_formula_or_a_comment_over_a_line_break_shifts_the_marks_after_it() {
    // The formula ends at the first mark of the second line, so `{#lamp}` is code.
    assert_words("$`a\nb` word `{#lamp}` x\n", &["word {#lamp} x"]);
    // The comment ends on the second line, past its first mark.
    assert_words("a {% x\n` %} `{#lamp}` `\n", &["a  {#lamp}"]);
}

/// A line break the parser does not read as a space is not written as one. A
/// footnote's label is ended by the break, where a space would not end it, so the
/// words after the break are text; an attribute set opening a line belongs to nothing
/// before the break, where after a space it would belong to the word before; a link's
/// address is put together across the break. Each was a word lost, or a mark gained,
/// when the paragraph was read with a space for each of its breaks.
#[test]
fn a_line_break_is_read_as_the_break_it_is() {
    // The label is not one: `night` is text, and so is what looked like its opening.
    assert_words(
        "`\n![lamp](u)` word[^\nnight]\n",
        &["![lamp](u) word[^ night]"],
    );
    assert_words("day[^\nnight] lamp\n", &["day[^ night] lamp"]);
    // A label closed on its own line is a footnote's mark, and shows nothing.
    assert_words("day[^night]\nlamp\n", &["day lamp"]);
    // An attribute set opening a line, after a break.
    assert_words("word\n{.c} night\n", &["word  night"]);
    // An address and a label over a break are an address and a label.
    assert_words("word [lamp](u\nrl) night\n", &["word lamp night"]);
    assert_words("word [lamp][a\nb] night\n", &["word lamp night"]);
    // A backslash ending the paragraph is no hard break: there is no next line.
    assert_words("day\\\n", &["day\\"]);
}

/// A paragraph's line break is a space when the document shows it as one, and the
/// paragraph is then one entry; a hard break ends an entry. Marks closed on another
/// line are marks: emphasis, quotation marks, a picture described over two lines, a
/// comment and an attribute set written over two, which show nothing.
#[test]
fn a_paragraph_is_read_whole_with_its_breaks() {
    assert_words("_one\ntwo_\n", &["one two"]);
    assert_words(
        "use `code` here\nand a ![picture](u) there\n",
        &["use code here and a  there"],
    );
    assert_words("one\\\ntwo\\\nthree\n", &["one", "two", "three"]);
    assert_words(
        "\"one\ntwo\" -- three...\n",
        &["\u{201c}one two\u{201d} \u{2013} three\u{2026}"],
    );
    assert_words(
        "'one\ntwo' and \"three\nfour\"\n",
        &["\u{2018}one two\u{2019} and \u{201c}three four\u{201d}"],
    );
    assert_words("a `b\nc` d\n", &["a b", "c d"]);
    assert_words("![a\npicture](u) after\n", &["after"]);
    assert_words("{% a\nb %} c\n", &["c"]);
    assert_words("word{#a\n.b} c\n", &["word c"]);
    assert_words("## A _title_\n## goes on\n", &["A title goes on"]);
    // A no-break space is a character of the text, not the white space around it.
    assert_words("one\n\u{a0}\ntwo\u{a0}\n", &["one \u{a0} two\u{a0}"]);
}

/// A table's row is read cell by cell, as the document reads it: a mark opened in one
/// cell and closed in the next is no mark, and every character of both cells is
/// text. Read as one paragraph, each of these rows was a link, a picture, a comment or
/// a footnote's mark, and the words in it were not stored.
#[test]
fn a_table_row_is_read_cell_by_cell() {
    let cases: &[(&str, &[&str])] = &[
        ("| [a | b](night) |\n", &["| [a | b](night) |"]),
        (
            "| ![day | b](night) | c |\n",
            &["| ![day | b](night) | c |"],
        ),
        (
            "| a{% day | night %} | c |\n",
            &["| a{% day | night %} | c |"],
        ),
        ("| a[^day | night] | c |\n", &["| a[^day | night] | c |"]),
        // A mark inside one cell is read, and a `|` inside code is no end of a cell.
        (
            "| _a_ | [b](u) | `c | d` |\n|---|:-:|--|\n| ![p](u) |  | e{.c} |\n",
            &["| a | b | c | d |", "|  |  | e |"],
        ),
        // In a list item beside other words.
        (
            "- item\n\n  | ![day | b](night) | c |\n",
            &["item", "| ![day | b](night) | c |"],
        ),
        // The caption is read whole, like a paragraph.
        (
            "| a |\n^ The `caption\n  goes` on\n",
            &["| a |", "The caption", "goes on"],
        ),
    ];
    for (block, words) in cases {
        assert_eq!(&block_words(block).expect("words"), words, "{block:?}");
        // Every cell is what a document shows for it alone.
        for row in block.lines().filter(|line| line.trim().starts_with('|')) {
            let row = row.trim();
            if row.chars().all(|c| matches!(c, '|' | ':' | '-' | ' ')) {
                continue;
            }
            let cells: Vec<String> = crate::djot_inline::row_cells(row.as_bytes(), 0..row.len())
                .into_iter()
                .map(|cell| document_shows(&format!("{}\n", &row[cell])).join(" "))
                .collect();
            let shown = format!("| {} |", cells.join(" | "));
            assert!(words.contains(&shown.as_str()), "{shown:?} of {words:?}");
        }
    }
}

/// A leaf the document cannot be asked about (its lines are past what the inline pass
/// can be given, even joined as a load joins them) is kept as it is written. The
/// leaves around it are read all the same.
#[test]
fn a_paragraph_that_cannot_be_read_keeps_its_lines_as_written() {
    let lines = 12_000;
    let paragraph = "*a*[\n".repeat(lines);
    let block = format!("::: x\n_read_\n\n{paragraph}\n_read_ too\n\n| _a_ | b |\n");
    assert!(
        crate::djot_depth::admit(format!("x {paragraph}")).is_err(),
        "the fixture must be refused, joined or not"
    );
    assert!(
        crate::djot_depth::check("x *a*[\n").is_ok(),
        "and accepted a line at a time"
    );
    let words = block_words(&block).expect("words");
    assert_eq!(words.len(), lines + 3);
    assert_eq!(words[0], "read");
    assert!(words[1..=lines].iter().all(|line| line == "*a*["));
    assert_eq!(words[lines + 1], "read too");
    assert_eq!(words[lines + 2], "| a | b |");
}

/// A block's link definitions are read with its words, each as it is written outside
/// every container, the lines its address goes on over with it.
#[test]
fn a_blocks_link_definitions_are_read_as_written() {
    // The last address goes on over a line that holds a no-break space and nothing
    // else: a character of the address, which trimming the line would take.
    let block = "::: x\n> [e]: u\n>  v\n> word\n\n  [f]:\n   w\n[^n]: no definition of a link\n\n\
                 para\n[g]: text\n\n```\n[h]: code\n```\n> [i]: u\n>  \u{a0}\n";
    let read = block_read(block, &[]).expect("read");
    assert_eq!(
        read.definitions,
        ["[e]: u\n v", "[f]:\n w", "[i]: u\n \u{a0}"]
    );
    assert_eq!(
        read.words,
        [
            "word",
            "no definition of a link",
            "para [g]: text",
            "[h]: code"
        ]
    );
    // Each reads outside every container as it read inside.
    use jotdown::{Container, Event};
    let defined = |djot: &str| -> Vec<(String, String)> {
        let mut found = Vec::new();
        let mut open: Option<(String, String)> = None;
        for event in jotdown::Parser::new(djot) {
            match event {
                Event::Start(Container::LinkDefinition { label }, _) => {
                    open = Some((label.to_string(), String::new()));
                }
                Event::Str(text) => {
                    if let Some((_, address)) = open.as_mut() {
                        address.push_str(&text);
                    }
                }
                Event::End(Container::LinkDefinition { .. }) => found.extend(open.take()),
                _ => {}
            }
        }
        found
    };
    assert_eq!(defined(&read.definitions.join("\n\n")), defined(block));
    assert_eq!(
        defined(block),
        [
            ("e".to_string(), "uv".to_string()),
            ("f".to_string(), "w".to_string()),
            ("i".to_string(), "u\u{a0}".to_string())
        ]
    );
}
