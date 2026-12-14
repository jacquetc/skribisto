// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What [`storable_djot`] must be true of for every text an editor can hand it, not
//! for the cases the other tests name: what it gives is a text a load accepts, the
//! same text as was written unless it says otherwise, and storing it again gives the
//! same bytes.
//!
//! The texts are lines built from pieces chosen for where they land: every character
//! Djot gives a meaning to, letters in both forms, a character composing must leave
//! alone, links found by a definition and by a heading, a picture, and quotations
//! nested past what a load accepts, alone and inside a block that holds every other
//! line with it, link definitions whose address goes on over the next line, code going
//! on over a line break with marks on the line after it, a mark a line break cuts from
//! what would close it, a mark written across two cells of a table, and a definition
//! in a refused block that a kept block's link is found by.
//!
//! A word is owed where the parser reads it as text. What a link's definition holds is
//! its label and its address, on its first line and on every line the address goes on
//! over; what a picture holds is its description and its address. Neither is a word of
//! the text: no document shows it, and a text stored as its words leaves it out
//! ([`crate::djot_words`] gives the rule). So what is owed is counted in the text the
//! parser reads, not in the characters written (`text_read`), in every block, and so
//! is what was kept.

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
    // A picture, whose description is no word of the text.
    "![lamp](u)",
    // A link and a picture found by a definition another block may hold.
    "[night][n]",
    "![lamp][n]",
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
        // A link's definition and the line after it: indented by a space, that line is
        // the rest of the address, whatever it holds, and otherwise (a tab, nothing) it
        // is a paragraph of the text. Outside every container and in a quotation.
        2 => (
            proptest::sample::select(vec!["", "> "]),
            proptest::sample::select(vec!["e\u{301}", "lamp", "n"]),
            proptest::sample::select(vec![" u", ""]),
            proptest::sample::select(vec![" ", "  ", "   ", "\t", ""]),
            proptest::collection::vec(proptest::sample::select(PIECES), 1..4),
        )
            .prop_map(|(quote, label, address, indent, pieces)| {
                format!("{quote}[{label}]:{address}\n{quote}{indent}{}", pieces.concat())
            }),
        // Code going on over a line break, and on the next line what reads as a mark
        // when the line is read alone and is text as it stands inside the code.
        2 => (
            proptest::sample::select(vec!["", "> "]),
            proptest::collection::vec(proptest::sample::select(PIECES), 0..3),
            proptest::sample::select(vec!["`", "``", "$`", "{% "]),
            proptest::sample::select(vec![
                "![lamp](u)",
                "{#night}",
                "night{.lamp}",
                ":lamp:",
                "night[^lamp]",
                "`night`{=lamp}",
                "` %} `{#lamp}` `",
                "lamp` night `{#lamp}` night",
            ]),
            proptest::collection::vec(proptest::sample::select(PIECES), 0..3),
        )
            .prop_map(|(quote, before, opening, marks, after)| {
                format!(
                    "{quote}{}{opening}\n{quote}{marks}{}",
                    before.concat(),
                    after.concat()
                )
            }),
        // A paragraph of three lines: code opened on the first, closed on the second
        // after what reads alone as a mark, and then a mark the next line break cuts
        // from what would close it. The break ends a footnote's label, where a space
        // would not, and an attribute set opening a line belongs to nothing before it.
        4 => (
            proptest::sample::select(vec!["", "> "]),
            proptest::sample::select(vec!["`", "lamp `", "night ``", ""]),
            proptest::sample::select(vec![
                "![lamp](u)` word[^",
                "{#lamp}` night[^",
                "![lamp](u)`` lamp[^",
                "![lamp](u)` night",
                "night[^",
                "lamp {.c",
                "[lamp](u",
                "[night][e\u{301}",
                "![lamp",
            ]),
            proptest::sample::select(vec![
                "night]",
                "lamp] night",
                "{.c} night",
                "{#lamp} night",
                ".d} lamp",
                "rl) night",
                "] lamp",
                "night](u) lamp",
            ]),
        )
            .prop_map(|(quote, first, second, third)| {
                format!("{quote}{first}\n{quote}{second}\n{quote}{third}")
            }),
        // A table's row, with a mark opened in one cell and closed in the next: each
        // cell is read alone, so it is no mark and every character of it is text.
        1 => (
            proptest::sample::select(vec!["", "> ", "- "]),
            proptest::sample::select(vec![
                "| [lamp | night](u) |",
                "| ![lamp | b](night) | c |",
                "| a{% lamp | night %} | c |",
                "| a[^lamp | night] | c |",
                "| `lamp | night` | _lamp_ |",
                "| _lamp | night_ | {#lamp | .c} |",
                "| lamp | [night](u) |\n|---|---|\n| ![lamp | e\u{301}te\u{301}](u) |",
            ]),
        )
            .prop_map(|(mark, row)| format!("{mark}{row}")),
        // A block a load refuses that holds a link's definition: a div closed again,
        // so that the blocks around it are kept as written and go on finding it.
        1 => (
            97usize..110,
            proptest::sample::select(vec!["e\u{301}", "n", "lamp"]),
            proptest::sample::select(vec![" u", " u\n v", ""]),
        )
            .prop_map(|(depth, label, address)| {
                format!(
                    "::: x\n{}lamp e\u{301}te\u{301}\n[{label}]:{address}\n:::",
                    "> ".repeat(depth)
                )
            }),
    ]
}

/// Lines, and one time in four the same lines inside a div nothing closes: one block
/// then holds them all, so a single line a load refuses has the whole text stored as
/// its words, every other line with it.
fn a_text() -> impl Strategy<Value = String> {
    (
        proptest::sample::select(vec!["", "", "", "::: x\n"]),
        proptest::collection::vec(
            (
                a_line(),
                proptest::sample::select(vec!["\n", "\n", "\n\n", "\r\n"]),
            ),
            0..8,
        ),
    )
        .prop_map(|(opening, lines)| {
            let lines: String = lines
                .into_iter()
                .map(|(line, end)| format!("{line}{end}"))
                .collect();
            format!("{opening}{lines}")
        })
}

/// How many times each word the pieces are made of stands in `text`, composed.
fn words_of(text: &str) -> [usize; 3] {
    let text = composed(text);
    ["lamp", "night", "\u{e9}t\u{e9}"].map(|word| text.matches(word).count())
}

/// What the parser reads as text in each of `djot`'s blocks outside every container
/// ([`crate::djot_words::top_blocks`]), a space after each run of it, and nothing of
/// what stands in the text without being a word of it:
///
/// * a link's definition: its label and its address, on its first line and on every
///   line the address goes on over;
/// * a picture: the description written for it goes with it, and a document shows
///   one character in its place, which is never stored as text;
/// * raw inline content, which is another format's and which no document shows;
/// * a formula, which no document shows as text either;
/// * what a mark carries beside its text, which the parser never gives as text: an
///   attribute, a comment, an address, a label, a symbol's name.
///
/// The parser is given the text whole, refused or not: what is generated here is a few
/// short lines nested a hundred and some levels at the most, far under what it reads
/// on a test's thread ([`crate::djot_depth`] gives the measure).
fn text_read(djot: &str) -> Vec<String> {
    use jotdown::{Container, Event};
    let no_words = |container: &Container<'_>| {
        matches!(
            container,
            Container::LinkDefinition { .. }
                | Container::Image(..)
                | Container::RawInline { .. }
                | Container::Math { .. }
        )
    };
    let blocks = crate::djot_words::top_blocks(djot);
    let mut read = vec![String::new(); blocks.len()];
    let mut apart = 0usize;
    for (event, range) in jotdown::Parser::new(djot).into_offset_iter() {
        match event {
            Event::Start(container, _) if no_words(&container) => apart += 1,
            Event::End(container) if no_words(&container) => apart = apart.saturating_sub(1),
            Event::Str(text) if apart == 0 => {
                let block = blocks.partition_point(|block| block.end <= range.start);
                let read = read.get_mut(block).expect("a text is in one of the blocks");
                read.push_str(&text);
                read.push(' ');
            }
            _ => {}
        }
    }
    read
}

/// How many times each word is owed by what `djot` is stored as, when that is not the
/// text as written: where the parser reads it as text ([`text_read`]), in every block,
/// whatever else the block holds.
fn words_owed(djot: &str) -> [usize; 3] {
    words_read(djot)
}

/// How many times each word stands in the text the parser reads in `djot`.
fn words_read(djot: &str) -> [usize; 3] {
    let mut read = [0usize; 3];
    for block in text_read(djot) {
        for (read, has) in read.iter_mut().zip(words_of(&block)) {
            *read += has;
        }
    }
    read
}

/// What each link and picture of `djot` found by a definition finds, in order, with
/// where it starts: its kind and its address. One found by a heading's text is left
/// out, since the heading of a refused block is stored as its words and is no
/// heading any more.
fn found_by_definition(djot: &str) -> Vec<(usize, String)> {
    use jotdown::{Container, Event, LinkType, SpanLinkType};
    let by_heading = links_found_by_a_heading(djot);
    jotdown::Parser::new(djot)
        .into_offset_iter()
        .filter_map(|(event, range)| match event {
            Event::Start(Container::Link(address, LinkType::Span(SpanLinkType::Reference)), _)
                if !by_heading.contains(&range.start) =>
            {
                Some((range.start, format!("link {}", composed(&address))))
            }
            Event::Start(Container::Image(address, SpanLinkType::Reference), _) => {
                Some((range.start, format!("picture {}", composed(&address))))
            }
            _ => None,
        })
        .collect()
}

/// What must be true of `djot` once [`storable_djot`] has stored it: see the module.
fn stored_as_promised(djot: &str) -> std::result::Result<(), TestCaseError> {
    let stored = match storable_djot(djot.to_string()) {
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
        crate::djot_depth::admit(djot.to_string()).is_err(),
        "said to be stored otherwise than written when a load refuses it, and only then"
    );

    // The same text, unless said otherwise.
    if !stored.flattened {
        let was = djot_plain_text(djot).expect("a text a load accepts is read");
        let is = djot_plain_text(&stored.djot).expect("what was stored is read");
        prop_assert_eq!(
            composed(&was.0),
            composed(&is.0),
            "stored as {:?}",
            stored.djot
        );
        prop_assert_eq!(was.1.len(), is.1.len(), "stored as {:?}", stored.djot);
        prop_assert_eq!(
            link_targets(djot),
            link_targets(&stored.djot),
            "stored as {:?}",
            stored.djot
        );
    } else {
        // Its words, at the least: none is dropped with the formatting. Both counts
        // are of the text the parser reads, so that a word in an address or in a
        // picture's description, kept with a block stored as written, stands for
        // none that was lost.
        djot_plain_text(&stored.djot).expect("what was stored is read");
        let kept = words_read(&stored.djot);
        let owed = words_owed(djot);
        prop_assert!(
            kept.iter().zip(owed).all(|(kept, owed)| *kept >= owed),
            "{:?} kept of {:?} owed, stored as {:?}",
            kept,
            owed,
            stored.djot
        );

        // The rest of the text is stored unchanged, and reads unchanged: a link or a
        // picture of a block kept as written finds the address it found, the
        // definition that gives it standing in a refused block or not.
        let typed = typed_text_in_nfc(djot.to_string());
        if stored_by_block(&typed).is_some() {
            let kept_as_written: Vec<_> = crate::djot_words::top_blocks(&typed)
                .into_iter()
                .filter(|block| crate::djot_depth::admit(typed[block.clone()].to_string()).is_ok())
                .collect();
            let found: Vec<String> = found_by_definition(&typed)
                .into_iter()
                .filter(|(at, _)| kept_as_written.iter().any(|block| block.contains(at)))
                .map(|(_, found)| found)
                .collect();
            let finds: Vec<String> = found_by_definition(&stored.djot)
                .into_iter()
                .map(|(_, found)| found)
                .collect();
            prop_assert_eq!(found, finds, "stored as {:?}", stored.djot);
        }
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
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 3000, ..ProptestConfig::default() })]

    #[test]
    fn a_text_given_for_storing_is_stored_as_a_load_accepts_and_settles(djot in a_text()) {
        stored_as_promised(&djot)?;
    }
}

/// A quotation nested one level past what a load accepts, holding `lamp été` typed
/// with combining accents.
fn refused_line() -> String {
    format!("{}lamp e\u{301}te\u{301}", "> ".repeat(97))
}

/// The case the property was once failed by, as it was found: 3000 cases of a full run
/// gave it once. A div nothing closes holds a quotation a load refuses, then a link's
/// definition, then a line indented by two spaces. That line is the rest of the
/// definition's address (`u[night](é)`), not a link in a paragraph, so `night` was
/// never a word of the text: the parser reads `lamp été` and nothing else, and that is
/// what is stored. The count of what is owed took the address for a word.
#[test]
fn the_rest_of_a_definitions_address_is_no_word_owed_by_a_refused_block() {
    let djot = format!(
        "::: x\n{}\n[e\u{301}]: u\n  [night](e\u{301})\n",
        refused_line()
    );
    assert_eq!(
        djot,
        "::: x\n> > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > > lamp e\u{301}te\u{301}\n[e\u{301}]: u\n  [night](e\u{301})\n",
        "the text as the failed case gave it"
    );
    assert_eq!(text_read(&djot), ["lamp e\u{301}te\u{301} "]);
    assert_eq!(words_owed(&djot), [1, 0, 1], "lamp and été, and no night");

    let stored = storable_djot(djot.clone()).expect("stored");
    assert_eq!(stored.djot, "lamp \u{e9}t\u{e9}");
    assert!(stored.flattened, "and said to be stored as its words");
    stored_as_promised(&djot).expect("what is promised of every text");

    // One level less and a load accepts it: stored as written, and the document it
    // opens as shows the same words, with no night among them.
    let accepted = djot.replacen("> ", "", 2);
    assert!(crate::djot_depth::check(&accepted).is_ok());
    let (shown, _) = djot_plain_text(&accepted).expect("read");
    assert_eq!(shown, "lamp e\u{301}te\u{301}");
    stored_as_promised(&accepted).expect("what is promised of every text");
}

/// Every way a line can follow a link's definition inside a block a load refuses: as
/// the rest of its address (indented by a space, whatever the line holds, in a
/// quotation or a list item as outside), or as text (a tab, no indentation, a blank
/// line first). What is stored holds every word the parser reads as text and none of
/// an address, and what is owed counts the same words.
#[test]
fn a_line_after_a_definition_is_owed_when_it_is_text_and_only_then() {
    let deep = refused_line();
    // (what follows the refused line inside the div, the words stored, night owed)
    let cases: &[(&str, &str, usize)] = &[
        // The rest of the address.
        ("[n]: u\n night\n", "lamp \u{e9}t\u{e9}", 0),
        ("[n]: u\n  [night](u)\n", "lamp \u{e9}t\u{e9}", 0),
        ("[n]: u\n   > night\n", "lamp \u{e9}t\u{e9}", 0),
        ("[n]: u\n  # night\n", "lamp \u{e9}t\u{e9}", 0),
        ("[n]: u\n  night\n  night\n", "lamp \u{e9}t\u{e9}", 0),
        ("[n]:\n night\n", "lamp \u{e9}t\u{e9}", 0),
        ("[n]: u\r\n night\r\n", "lamp \u{e9}t\u{e9}", 0),
        ("> [n]: u\n>  night\n", "lamp \u{e9}t\u{e9}", 0),
        ("> [n]: u\n  night\n", "lamp \u{e9}t\u{e9}", 0),
        ("- [n]: u\n   night\n", "lamp \u{e9}t\u{e9}", 0),
        // The label and the address on the definition's own line.
        ("[night]: night\n", "lamp \u{e9}t\u{e9}", 0),
        ("[night]:night\n", "lamp \u{e9}t\u{e9}", 0),
        // Text: the definition ended on its own line.
        ("[n]: u\nnight\n", "lamp \u{e9}t\u{e9}\n\nnight", 1),
        ("[n]: u\n\tnight\n", "lamp \u{e9}t\u{e9}\n\nnight", 1),
        ("[n]: u\n\n  night\n", "lamp \u{e9}t\u{e9}\n\nnight", 1),
        ("[n]: u\n night\nnight\n", "lamp \u{e9}t\u{e9}\n\nnight", 1),
        ("> [n]: u\n> night\n", "lamp \u{e9}t\u{e9}\n\nnight", 1),
        // The quotation's paragraph goes on through a line of text, and a definition
        // ends it.
        ("night\n[n]: u\n night\n", "lamp \u{e9}t\u{e9} night", 1),
        // No definition at all: a paragraph of the div goes on through the line that
        // looks like one, and holds it as it stands.
        (
            "\nnight\n[n]: u\n night\n",
            "lamp \u{e9}t\u{e9}\n\nnight \\[n\\]: u night",
            2,
        ),
    ];
    for (rest, words, night) in cases {
        let djot = format!("::: x\n{deep}\n{rest}");
        let stored = storable_djot(djot.clone()).expect("stored");
        assert!(stored.flattened, "{rest:?}");
        assert_eq!(&stored.djot, words, "{rest:?}");
        assert_eq!(words_owed(&djot), [1, *night, 1], "owed by {rest:?}");
        stored_as_promised(&djot).unwrap_or_else(|e| panic!("{rest:?}: {e}"));

        // Outside the div, a definition opening those lines opens a block of its own,
        // which a load accepts: stored as written, definition and all.
        let apart = format!("{deep}\n{rest}");
        let stored = storable_djot(apart.clone()).expect("stored");
        assert!(stored.flattened, "{rest:?}");
        if rest.starts_with('[') {
            assert!(stored.djot.ends_with(rest), "{rest:?} in {:?}", stored.djot);
        }
        stored_as_promised(&apart).unwrap_or_else(|e| panic!("apart, {rest:?}: {e}"));
    }
}

/// What is owed is the text the parser reads, and all of it: a definition, a picture,
/// raw content and an attribute are left out, and nothing around them is. A word on
/// the line before a definition, on the line after it, and on a line that only looks
/// like one is owed.
#[test]
fn what_is_owed_is_the_text_the_parser_reads_and_all_of_it() {
    // A paragraph going on is no definition: every line of it is text.
    assert_eq!(words_owed("lamp\n[night]: u\n night\n"), [1, 2, 0]);
    // A definition between two paragraphs takes neither.
    assert_eq!(words_owed("lamp\n\n[n]: u\n lamp\nnight\n"), [1, 1, 0]);
    // Two definitions in one block, a paragraph after each.
    assert_eq!(
        words_owed("::: x\n[n]: lamp\nnight\n\n[m]: u\n lamp\nnight lamp\n"),
        [1, 2, 0]
    );
    // A definition in each of two blocks.
    assert_eq!(
        words_owed("[n]: u\n lamp\n\nlamp\n\n[m]: u\n night\n\nnight\n"),
        [1, 1, 0]
    );
    // Nothing after the last one, and no line ending.
    assert_eq!(words_owed("night\n\n[n]: u\n lamp"), [0, 1, 0]);
    // No block is left out whole: beside a formula, and in a link found by a label,
    // the text is owed, and the formula and the label are not.
    assert_eq!(words_owed("lamp $`night`\n\n[lamp][night]\n"), [2, 0, 0]);
    // A picture's description and address are not owed, and the words around it are.
    assert_eq!(words_owed("lamp ![night](night) lamp\n"), [2, 0, 0]);
    // What only looks like a picture is text.
    assert_eq!(
        words_owed("![[night](lamp)\n\n!\\[night](lamp)\n"),
        [1, 2, 0]
    );
    // A link's text is owed, and its address is not.
    assert_eq!(words_owed("[night](lamp) <lamp://night>\n"), [1, 2, 0]);
    // An attribute, on a line of its own or after a word, is no text.
    assert_eq!(words_owed("{#lamp}\nnight\n\nnight{#lamp}\n"), [0, 2, 0]);
    // Code is text as it stands, and raw content for another format is not.
    assert_eq!(
        words_owed("`lamp` `lamp`{=night}\n\n```\nnight\n```\n"),
        [1, 1, 0]
    );
    // Every kind of block that holds text: a heading, a quotation, a list item, a
    // table and its caption, a footnote.
    assert_eq!(
        words_owed("# lamp\n\n> lamp\n\n- lamp\n\n| lamp |\n^ lamp\n\n[^n]: lamp\n"),
        [6, 0, 0]
    );
}

/// A picture in a block a load refuses goes with the block's formatting, its
/// description with it: a document shows one character for it, never the description,
/// and that character is not stored as text. The second case found once the property
/// looked where a definition's address goes on: `![\[night](é)`, counted as owing
/// `night`. What only looks like a picture keeps every word.
#[test]
fn a_pictures_description_is_no_word_owed_by_a_refused_block() {
    let deep = refused_line();
    // (what follows the refused line inside the div, the words stored, night owed)
    let cases: &[(&str, &str, usize)] = &[
        ("![\\[night](e\u{301})\n", "lamp \u{e9}t\u{e9}", 0),
        ("![night](u)\n", "lamp \u{e9}t\u{e9}", 0),
        ("\n![night](u)\n", "lamp \u{e9}t\u{e9}", 0),
        (
            "\nnight ![night](night) night\n",
            "lamp \u{e9}t\u{e9}\n\nnight  night",
            2,
        ),
        // No picture: `![` is text before a link, and an escaped `[` opens nothing.
        ("\n![[night](u)\n", "lamp \u{e9}t\u{e9}\n\n!\\[night", 1),
        (
            "\n!\\[night](u)\n",
            "lamp \u{e9}t\u{e9}\n\n!\\[night\\]\\(u\\)",
            1,
        ),
        ("\n[\\[night](u)\n", "lamp \u{e9}t\u{e9}\n\n\\[night", 1),
    ];
    for (rest, words, night) in cases {
        let djot = format!("::: x\n{deep}\n{rest}");
        let stored = storable_djot(djot.clone()).expect("stored");
        assert!(stored.flattened, "{rest:?}");
        assert_eq!(&stored.djot, words, "{rest:?}");
        assert_eq!(words_owed(&djot), [1, *night, 1], "owed by {rest:?}");
        stored_as_promised(&djot).unwrap_or_else(|e| panic!("{rest:?}: {e}"));

        // In a block of its own, which a load accepts, the picture is stored as
        // written.
        let apart = format!("{deep}\n\n{}", rest.trim_start());
        let stored = storable_djot(apart.clone()).expect("stored");
        assert!(stored.flattened, "{rest:?}");
        assert!(
            stored.djot.ends_with(rest.trim_start()),
            "{rest:?} in {:?}",
            stored.djot
        );
        stored_as_promised(&apart).unwrap_or_else(|e| panic!("apart, {rest:?}: {e}"));
    }
}

/// Code going on over a line break, in a block a load refuses: the line after it is
/// text as it stands, and a word of the text, where the same line read alone is a
/// picture or an attribute and shows nothing. The first case is the one this property
/// found once it looked inside one block: the quotation's paragraph goes on through
/// two lines, the first opening code nothing closes, and `![lamp](u)` was dropped as
/// the picture it is not. What is stored is what a document shows: the break inside
/// the code ends a paragraph, and the code is the characters written.
#[test]
fn code_going_on_over_a_line_break_keeps_its_words_in_a_refused_block() {
    let deep = refused_line();
    // (what follows the refused line inside the div, what is stored)
    let cases: &[(&str, &str)] = &[
        (
            "> `\n> ![lamp](u)\n",
            "lamp \u{e9}t\u{e9}\n\n!\\[lamp\\]\\(u\\)",
        ),
        (
            "\nnight `\n{#lamp} :lamp: night[^lamp]\n",
            "lamp \u{e9}t\u{e9}\n\nnight\n\n\\{#lamp\\} \\:lamp\\: night\\[\\^lamp\\]",
        ),
        (
            "\n- lamp `\n  ![night](u)` lamp\n",
            "lamp \u{e9}t\u{e9}\n\nlamp\n\n!\\[night\\]\\(u\\) lamp",
        ),
        // A formula going on over the line break ends at the next line's first mark,
        // and the code after it holds `{#lamp}`.
        (
            "\n$`a\nb` night `{#lamp}` night\n",
            "lamp \u{e9}t\u{e9}\n\nnight \\{#lamp\\} night",
        ),
        // Code closed on its own line changes nothing of the next: a picture there is
        // a picture, and goes with the formatting.
        (
            "\nnight `lamp`\n![lamp](u) night\n",
            "lamp \u{e9}t\u{e9}\n\nnight lamp  night",
        ),
        // Code is stored as typed: its dashes, its quotation marks, its dots, and a
        // backslash ending one of its lines.
        (
            "\nrun `rm\\\n--force \"x\" ...` now\n",
            "lamp \u{e9}t\u{e9}\n\nrun rm\\\\\n\n\\-\\-force \\\"x\\\" \\.\\.\\. now",
        ),
    ];
    for (rest, words) in cases {
        let djot = format!("::: x\n{deep}\n{rest}");
        let stored = storable_djot(djot.clone()).expect("stored");
        assert!(stored.flattened, "{rest:?}");
        assert_eq!(&stored.djot, words, "{rest:?}");
        stored_as_promised(&djot).unwrap_or_else(|e| panic!("{rest:?}: {e}"));
        // An editor storing the same text is held to the same rule: the block is
        // stored by its words, and the document is not asked for the whole text's.
        let kept = format!("kept\n\n{djot}");
        let by_block = djot_for_storing(kept, || panic!("not asked")).expect("stored");
        assert_eq!(by_block.djot, format!("kept\n\n{words}\n"), "{rest:?}");
    }
    // What is owed in the first case: `lamp` twice, the second in the code.
    assert_eq!(
        words_owed(&format!("::: x\n{deep}\n> `\n> ![lamp](u)\n")),
        [2, 0, 1]
    );
}

/// What a refused block is stored as shows what a document shows for the same block
/// one level less deep, which a load accepts: the same words, as many times.
fn assert_stored_as_shown(rest: &str) {
    let refused = format!("::: x\n{}\n{rest}", refused_line());
    let accepted = refused.replacen("> ", "", 2);
    assert!(crate::djot_depth::check(&accepted).is_ok());
    let stored = storable_djot(refused.clone()).expect("stored");
    assert!(stored.flattened, "{rest:?}");
    let (shown, _) = djot_plain_text(&accepted).expect("read");
    let (is, _) = djot_plain_text(&stored.djot).expect("read");
    let words = |text: &str| -> Vec<String> {
        composed(text)
            .replace([OBJECT_ANCHOR, '|'], " ")
            .split_whitespace()
            .map(str::to_string)
            .collect()
    };
    assert_eq!(
        words(&is),
        words(&shown),
        "{rest:?} stored as {:?}",
        stored.djot
    );
    stored_as_promised(&refused).unwrap_or_else(|e| panic!("{rest:?}: {e}"));
}

/// A line break is read as the break it is, not as a space: a footnote's label is
/// ended by it, so what follows is text. Stored with a space for the break, the
/// paragraph read as code, a word and a footnote's mark, and `night` was not stored.
/// The other breaks a space is not: before an attribute set opening a line, and
/// inside a link's address or label.
#[test]
fn a_line_break_a_space_is_not_keeps_the_words_after_it() {
    let deep = refused_line();
    let djot = format!("::: x\n{deep}\n\n`\n![lamp](u)` word[^\nnight]\n");
    let stored = storable_djot(djot.clone()).expect("stored");
    assert_eq!(
        stored.djot,
        "lamp \u{e9}t\u{e9}\n\n!\\[lamp\\]\\(u\\) word\\[\\^ night\\]"
    );
    assert_eq!(words_owed(&djot), [2, 1, 1]);
    stored_as_promised(&djot).expect("what is promised of every text");
    for rest in [
        "\n`\n![lamp](u)` word[^\nnight]\n",
        "\nlamp[^\nnight] lamp\n",
        "\nlamp `x\n![night](u)` {.c\nlamp} night\n",
        "\nlamp\n{.c} night\n",
        "\nlamp\n{#night} lamp `\n{#lamp}\n",
        "\nlamp [night](u\nrl) lamp\n",
        "\nlamp [night][a\nb] lamp\n",
        "\n> lamp [night](u\n> rl) lamp `\n> ![night](u)\n",
        "\n- lamp[^\n  night] `\n  :lamp:\n",
    ] {
        assert_stored_as_shown(rest);
    }
}

/// A mark written across two cells of a table's row is no mark: the document reads
/// each cell alone. Read as one paragraph, the row was a link, a picture, a comment
/// or a footnote's mark, and the words in it were not stored.
#[test]
fn a_mark_across_two_cells_of_a_row_keeps_its_words() {
    let deep = refused_line();
    // (the row, the words stored for it)
    let cases: &[(&str, &str)] = &[
        (
            "| [lamp | b](night) |",
            "\\| \\[lamp \\| b\\]\\(night\\) \\|",
        ),
        (
            "| ![lamp | b](night) | c |",
            "\\| !\\[lamp \\| b\\]\\(night\\) \\| c \\|",
        ),
        (
            "| a{% lamp | night %} | c |",
            "\\| a\\{% lamp \\| night %\\} \\| c \\|",
        ),
        (
            "| a[^lamp | night] | c |",
            "\\| a\\[\\^lamp \\| night\\] \\| c \\|",
        ),
        // A mark inside one cell is read, and a picture there goes with the formatting.
        (
            "| _lamp_ | [night](u) | ![lamp](u) |",
            "\\| lamp \\| night \\|  \\|",
        ),
    ];
    for (row, words) in cases {
        let djot = format!("::: x\n{deep}\n\n{row}\n");
        let stored = storable_djot(djot.clone()).expect("stored");
        assert!(stored.flattened, "{row:?}");
        assert_eq!(
            stored.djot,
            format!("lamp \u{e9}t\u{e9}\n\n{words}"),
            "{row:?}"
        );
        assert_stored_as_shown(&format!("\n{row}\n"));
        // In a list item beside the refused line, through an editor's store.
        let item = format!("kept\n\n- item\n\n  {row}\n\n  {deep}\n");
        let by_block = djot_for_storing(item, || panic!("not asked")).expect("stored");
        assert_eq!(
            by_block.djot,
            format!("kept\n\nitem\n\n{words}\n\nlamp \u{e9}t\u{e9}\n"),
            "{row:?}"
        );
    }
}

/// A link or a picture of a block kept as written goes on finding its address when
/// the definition that gives it stands in a block a load refuses: the definition is
/// stored after the block's words, as a definition still. Without it the kept block
/// was the same bytes, and its link led nowhere.
#[test]
fn a_definition_in_a_refused_block_is_kept_for_the_links_it_gives_an_address() {
    let deep = refused_line();
    let djot = format!(
        "[lamp][e] and ![night][e]\n\n::: x\n{deep}\n> [e]: http://u\n>  /v\n:::\n\nlast [lamp][e]\n"
    );
    let stored = storable_djot(djot.clone()).expect("stored");
    assert!(stored.flattened);
    assert_eq!(
        stored.djot,
        "[lamp][e] and ![night][e]\n\nlamp \u{e9}t\u{e9}\n\n[e]: http://u\n /v\n\nlast [lamp][e]\n"
    );
    let finds = |djot: &str| -> Vec<String> {
        found_by_definition(djot)
            .into_iter()
            .map(|(_, found)| found)
            .collect()
    };
    assert_eq!(
        finds(&stored.djot),
        ["link http://u/v", "picture http://u/v", "link http://u/v"]
    );
    assert_eq!(finds(&stored.djot), finds(&djot));
    assert_eq!(link_targets(&stored.djot), link_targets(&djot));
    stored_as_promised(&djot).expect("what is promised of every text");
    // The same through an editor's store, and stored again it is stored as it is.
    let by_block = djot_for_storing(djot.clone(), || panic!("not asked")).expect("stored");
    assert_eq!(by_block.djot, stored.djot);
    let again = storable_djot(stored.djot.clone()).expect("stored");
    assert_eq!((again.djot, again.flattened), (stored.djot.clone(), false));

    // Two definitions of one label, the first in a kept block: the link finds what it
    // found, whichever that was.
    let twice = format!("[lamp][e]\n\n[e]: first\n\n::: x\n{deep}\n[e]: second\n:::\n");
    let stored = storable_djot(twice.clone()).expect("stored");
    assert_eq!(finds(&stored.djot), finds(&twice));
    assert!(stored.djot.contains("[e]: first") && stored.djot.contains("[e]: second"));
    // And the first in the refused block.
    let twice = format!("::: x\n{deep}\n[e]: first\n:::\n\n[lamp][e]\n\n[e]: second\n");
    let stored = storable_djot(twice.clone()).expect("stored");
    assert_eq!(finds(&stored.djot), finds(&twice));

    // A refused block that holds only a definition leaves it, and no words.
    let only = format!("[lamp][e]\n\n{}[e]: u\n", "> ".repeat(97));
    let stored = storable_djot(only.clone()).expect("stored");
    assert_eq!(stored.djot, "[lamp][e]\n\n[e]: u\n");
    assert_eq!(finds(&stored.djot), finds(&only));

    // An address that goes on over a line holding a no-break space and nothing else
    // keeps it: the case the property found, the address stored without the space.
    let spaced = format!("[night][n]\n\n> [n]: u\n>  \u{a0}\n{deep}\n");
    let stored = storable_djot(spaced.clone()).expect("stored");
    assert_eq!(
        stored.djot,
        "[night][n]\n\nlamp \u{e9}t\u{e9}\n\n[n]: u\n \u{a0}\n"
    );
    assert_eq!(finds(&stored.djot), ["link u\u{a0}"]);
    assert_eq!(finds(&stored.djot), finds(&spaced));

    // What is not kept: a link found by a heading's text, when the heading stands in
    // the refused block. The heading is stored as its words and is no heading any
    // more, so the link, the same bytes, finds nothing. No definition could say
    // where it led.
    let by_heading = format!("[Title][]\n\n::: x\n{deep}\n# Title\n:::\n");
    assert_eq!(
        link_targets(&by_heading),
        [("Span(Reference)".to_string(), "#Title".to_string())]
    );
    let stored = storable_djot(by_heading).expect("stored");
    assert_eq!(stored.djot, "[Title][]\n\nlamp \u{e9}t\u{e9}\n\nTitle\n");
    assert_eq!(
        link_targets(&stored.djot),
        [("Span(Unresolved)".to_string(), "Title".to_string())]
    );

    // A text with no block kept is its words alone: there is no link left to find
    // anything, and no definition is written.
    let alone = format!("::: x\n{deep}\n[lamp][e]\n\n[e]: u\n");
    assert_eq!(
        storable_djot(alone).expect("stored").djot,
        "lamp \u{e9}t\u{e9} lamp"
    );
}
