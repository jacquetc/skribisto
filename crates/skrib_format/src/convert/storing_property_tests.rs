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
//! what would close it, a mark written across two cells of a table, a definition in a
//! refused block that a kept block's link is found by (under attribute lines, or with
//! an address going on past what a paragraph may hold open), and what else a refused
//! block holds that is no plain paragraph: footnotes of every shape, code blocks and
//! raw blocks with their indentation, rows of dashes and colons that are no ruler, a
//! caption, a heading a link and a picture are found by, a footnote opening with an
//! attribute line, a heading whose first line holds no text after a footnote, and a
//! table whose caption and cells are typed with combining accents.
//!
//! When a text is stored otherwise than written, its words are held to what was
//! written exactly, not only counted: the text read outside every footnote, each
//! footnote's own, and each code block and raw block, in order and to the character
//! (`reading`). It is stored block by block whenever a block is kept, which nothing
//! a refused block holds may make it give up, and then every link and picture of a
//! kept block finds what it found, with its attributes, but for the one stated limit
//! (a link found by a heading that stands in a refused block).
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
    // A picture found by a heading's text, and links and pictures whose text is not
    // their label, typed with combining accents: their text is composed, their label
    // only with a heading that finds them.
    "![lamp][e\u{301}te\u{301}]",
    "![e\u{301}te\u{301}][]",
    "[night e\u{301}te\u{301}][n]",
    "![e\u{301}te\u{301}][n]{.c}",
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
        // A heading and a picture or a link found by its text, and a link whose label
        // is written apart from its text, all typed with combining accents: each is
        // composed with what it is one spelling with, and the text around it too.
        1 => proptest::sample::select(vec![
            "# Un e\u{301}te\u{301}\n\nVoir ![lampe][Un e\u{301}te\u{301}] et e\u{301}te\u{301}.",
            "# Un e\u{301}te\u{301}\n\nVoir ![Un e\u{301}te\u{301}][] et e\u{301}te\u{301}.",
            "# Un e\u{301}te\u{301}\n\nVoir [le lien e\u{301}te\u{301}][Un e\u{301}te\u{301}].",
            "Voir [le lien e\u{301}te\u{301}][label]{.c} et e\u{301}te\u{301}.\n\n[label]: u",
            "Voir ![lampe e\u{301}te\u{301}][e\u{301}] et [e\u{301}][].\n\n[e\u{301}]: u",
        ])
        .prop_map(str::to_string),
        // A heading typed with combining accents and named by its automatic id: by an
        // inline link, a picture, a definition; an id given to another element that
        // the heading's comes to equal once composed; two headings meeting in one form;
        // a definition whose address is a heading's id beside a link found by that
        // heading.
        2 => proptest::sample::select(vec![
            "# Un e\u{301}te\u{301}\n\n[voir](#Un-e\u{301}te\u{301}) et e\u{301}te\u{301}",
            "# Un e\u{301}te\u{301}\n\n![voir](#Un-e\u{301}te\u{301})",
            "[voir]: #Un-e\u{301}te\u{301}\n\n[voir][]\n\n# Un e\u{301}te\u{301}",
            "# e\u{301}\n\n[go](#\u{e9})\n\n{id=\"\u{e9}\"}\n# Other",
            "# e\u{301}\n\n[go](#\u{e9})",
            "{id=\"\u{e9}\"}\n# Other\n\n# e\u{301}\n\n[go](#\u{e9})",
            "# e\u{301}\n\n[go](#e\u{301}) e\u{301}\n\n# \u{e9}",
            "[other]: #Un-e\u{301}te\u{301}\n\n# Un e\u{301}te\u{301}\n\n[Un e\u{301}te\u{301}][]\n\net e\u{301}te\u{301}.",
            "{#Un}\n# Un e\u{301}te\u{301}\n\n[voir](#Un) [l\u{e0}](#Un-e\u{301}te\u{301})",
            "{.c}\n[Un e\u{301}te\u{301}]: u\n\n# Un e\u{301}te\u{301}\n\n[Un e\u{301}te\u{301}][] e\u{301}te\u{301}",
            // A definition's label and a heading's text both, the definition naming that
            // heading and giving the link its class.
            "{.c}\n[e\u{301}]: #e\u{301}\n\n# e\u{301}\n\n[e\u{301}][] ![lamp][e\u{301}] e\u{301}te\u{301}",
            // The same with a `[` in the label: escaped or not where it is defined.
            "{.c}\n[e\u{301}[x]: #e\u{301}x\n\n# e\u{301}[x\n\n[e\u{301}\\[x][] e\u{301}te\u{301}",
            "> {.c}\n> [e\u{301}\\[x]: #e\u{301}x\n\n# e\u{301}\\\\[x\n\n![e\u{301}][e\u{301}\\[x]",
        ])
        .prop_map(str::to_string),
        // A table whose caption comes after cells, all of it typed with combining
        // accents: the parser gives the caption first, and composing must not leave
        // the cells as typed.
        1 => proptest::sample::select(vec![
            "| e\u{301}te\u{301} | lamp |\n^ e\u{301}te\u{301}",
            "| lamp |\n|---|\n| e\u{301}te\u{301} |\n^ night e\u{301}te\u{301}\n  e\u{301}te\u{301}",
        ])
        .prop_map(str::to_string),
        // A refused block holding a definition whose address goes on over more lines
        // than a paragraph may hold open, which a kept block's link is found by: an
        // address is no inline text, so it never has the store give the kept blocks up.
        1 => (97usize..100, proptest::sample::select(vec!["`", "[", "_"])).prop_map(
            |(depth, opening)| {
                format!(
                    "[lamp][n] night\n\n::: x\n{}lamp\n[n]: {opening}\n{}:::",
                    "> ".repeat(depth),
                    " x\n".repeat(513)
                )
            }
        ),
        // What a refused block holds that is no plain paragraph and is stored as what
        // it is, between two blocks kept as written that cite it, are found by it, or
        // would be read into it: a footnote (of several paragraphs, holding code or
        // another footnote, empty, defined twice, in a quotation), a definition under
        // an attribute line or with an address over several lines, a code block and a
        // raw block with their indentation, rows of dashes and colons that are no
        // ruler, a caption, a heading a link and a picture are found by. One time in
        // three the same stands apart from the refused block, kept as written.
        3 => (
            proptest::sample::select(vec![
                "lamp[^n] [night][n]",
                "![lamp][Title] [Title][] night[^n]",
                "night ![lamp][n]",
            ]),
            97usize..100,
            proptest::sample::select(vec![
                "[^n]: night lamp",
                "[^n]: night _lamp_\n\n  second `e\u{301}te\u{301}`\n\n  ```\n    lamp\n   night\n  ```",
                "[^n]: lamp\n\n  [^m]: night inside\n\n  e\u{301}te\u{301} again",
                "[^n]:",
                "> [^n]: lamp\n> night",
                "[^n]: one lamp\n\n[^n]: two night",
                "[^n]: ```\n  lamp\n   night\n  ```",
                "[^n]: {.c}\n  night",
                "[^n]: night\n\n  lamp\n# \n`\n![lamp](u)",
                "{.c}\n[^n]: lamp",
                "{.c}\n[n]: u",
                "{.c}\n{#d}\n[n]: u\n v",
                "{.c}\n\n[n]: u",
                "[n]: `\n x\n x",
                "| : |\n| :: |\n| -:- |",
                "| lamp |\n| - | : |\n| night |\n|:-|",
                "| lamp |\n^ night caption",
                "``` =html\n<b>night</b>\n```",
                "```\n    lamp  \n  night\n```",
                "  ~~~ x\n    lamp\n night\n\t``` \n  ~~~",
                "- item\n\n  ```\n    lamp\n  ```",
                "# Title",
                "{#Title}\n> [^n]: the note",
                "{#Title}\n- lamp",
                "{.kept}\n``` =html\n<b>night</b>\n```",
                "{#id}\n{.c}\n```\nlamp\n```",
                "{#Title}\n\nlamp",
                "{#Title}\nlamp",
                "[^n]: {.c}",
                "- ```\n  lamp",
                "[^n]: ```\n      e\u{301}te\u{301}",
            ]),
            proptest::sample::select(vec![
                "::: x\nDEEP\nHELD\n:::",
                "::: x\nDEEP\nHELD\n:::",
                "DEEP\n\nHELD",
                // Inside the refused block, a block of its own.
                "::: x\nDEEP\n\nHELD\n:::",
                // What is held directly above the refused block, a line of it, or a
                // block of its own that the div's fence ends.
                "HELD\nDEEP",
                "HELD\n::: x\nDEEP\n:::",
                // An attribute line directly above the refused block.
                "{#Title}\nDEEP\n\nHELD\n\n# Title",
            ]),
            proptest::sample::select(vec!["  lamp[^n]", "night [night][n]", "\te\u{301}te\u{301}", ""]),
        )
            .prop_map(|(before, depth, held, shape, after)| {
                let deep = format!("{}lamp e\u{301}te\u{301}", "> ".repeat(depth));
                let block = shape.replace("DEEP", &deep).replace("HELD", held);
                format!("{before}\n\n{block}\n\n{after}")
            }),
    ]
}

/// Lines, and one time in four the same lines inside a div nothing closes: one block
/// then holds them all, so a single line a load refuses has the whole text stored as
/// its words, every other line with it. One time in eight, they follow a blank line and
/// an attribute line, both in the text's first piece.
fn a_text() -> impl Strategy<Value = String> {
    (
        // Eight for the odds of one in four and one in eight, in an order that leaves
        // the failures saved for this property the texts they were saved for.
        proptest::sample::select(vec!["", "", "", "", "", "\n{.c}\n", "::: x\n", "::: x\n"]),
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

/// What the parser reads in `djot`, for holding what is stored to what was written.
#[derive(Debug, Default, PartialEq, Eq)]
struct Reading {
    /// The text read outside every footnote, in order, composed, without its
    /// whitespace and without `|`: a line break of a paragraph is stored as a space,
    /// and a row of a table as a paragraph that keeps its `|`.
    text: String,
    /// Each footnote in the order they open: its label, and the text read in it and
    /// in no footnote inside it, as `text` is.
    notes: Vec<(String, String)>,
    /// The attributes the parser gives each footnote, in the same order.
    note_attributes: Vec<String>,
    /// Each code block and raw block that holds something: its language, or `=` and
    /// its format, and its lines to the character.
    code: Vec<(String, String)>,
    /// The attributes the parser gives each of those, in the same order.
    code_attributes: Vec<String>,
}

/// Where each line of `djot` holds its containers' markers before a leaf's text, as
/// the scan reads them: from the line's start to where the leaf's text starts.
fn markers(djot: &str) -> Vec<std::ops::Range<usize>> {
    use crate::djot_nesting::{Inline, Nesting};
    let mut nesting = Nesting::default();
    let mut markers = Vec::new();
    let mut start = 0;
    for line in djot.split_inclusive('\n') {
        if let Inline::Starts { from, .. } | Inline::Continues { from, .. } =
            nesting.read_line(line, 1024).inline
            && from > 0
        {
            markers.push(start..start + from);
        }
        start += line.len();
    }
    markers
}

/// [`Reading`] of `djot`: the text [`text_read`] counts words in, with the characters
/// the parser gives as events of their own (a quotation mark, a dash, an ellipsis, a
/// space that does not break) as the characters a document shows for them. A table's
/// caption is read where it is written, after the rows: the parser gives it first.
///
/// A picture's description is no text, but for what a document shows of it: a
/// document reads a description until the first picture inside it ends, and shows the
/// rest of it as text (`![a ![lamp](v) night](u)` shows `￼ night`). The words of a
/// refused block are what a document shows, so they hold it too.
///
/// Text the parser takes from a line's container markers is left out: after an
/// attribute set, a comment that does not close reads the next line ahead from the
/// source, its markers with it (`> lamp⏎> {.c}{% ⏎> x` shows `> `, alone or at the
/// start of the text after it, `> night`). That is a marker,
/// not a character of the text, and a refused block is read leaf by leaf past its
/// markers ([`crate::djot_words`]), so it is not stored.
fn reading(djot: &str) -> Reading {
    use jotdown::{Container, Event};
    let no_words = |container: &Container<'_>| {
        matches!(
            container,
            Container::LinkDefinition { .. } | Container::RawInline { .. } | Container::Math { .. }
        )
    };
    let mut reading = Reading::default();
    let mut apart = 0usize;
    // Whether a document reads what comes as a picture's description: from a
    // picture's start to the end of the next picture to end, nested or not.
    let mut in_a_picture = false;
    // The footnotes open, innermost last, and the captions being read.
    let mut notes: Vec<usize> = Vec::new();
    let mut captions: Vec<String> = Vec::new();
    let mut in_caption = false;
    let mut code: Option<(String, String)> = None;
    let mut code_attributes = String::new();
    let markers = markers(djot);
    for (event, range) in jotdown::Parser::new(djot).into_offset_iter() {
        let text = match event {
            Event::Start(Container::Image(..), _) => {
                in_a_picture = true;
                continue;
            }
            Event::End(Container::Image(..)) => {
                in_a_picture = false;
                continue;
            }
            Event::Start(Container::Footnote { label }, attributes) => {
                reading.note_attributes.push(format!("{attributes:?}"));
                notes.push(reading.notes.len());
                reading.notes.push((label.to_string(), String::new()));
                continue;
            }
            Event::End(Container::Footnote { .. }) => {
                notes.pop();
                continue;
            }
            Event::Start(Container::Table, _) => {
                captions.push(String::new());
                continue;
            }
            Event::Start(Container::Caption, _) => {
                in_caption = true;
                continue;
            }
            Event::End(Container::Caption) => {
                in_caption = false;
                continue;
            }
            Event::Start(Container::CodeBlock { language }, attributes) => {
                code = Some((language.to_string(), String::new()));
                code_attributes = format!("{attributes:?}");
                continue;
            }
            Event::Start(Container::RawBlock { format }, attributes) => {
                code = Some((format!("={format}"), String::new()));
                code_attributes = format!("{attributes:?}");
                continue;
            }
            Event::End(Container::CodeBlock { .. } | Container::RawBlock { .. }) => {
                if let Some(code) = code.take().filter(|(_, lines)| !lines.trim().is_empty()) {
                    reading.code.push(code);
                    reading
                        .code_attributes
                        .push(std::mem::take(&mut code_attributes));
                }
                continue;
            }
            Event::Start(container, _) if no_words(&container) => {
                apart += 1;
                continue;
            }
            Event::End(container) if no_words(&container) => {
                apart = apart.saturating_sub(1);
                continue;
            }
            Event::End(Container::Table) => captions.pop().unwrap_or_default(),
            _ if apart > 0 || in_a_picture => continue,
            // What the parser read ahead from the source, a line's markers with it:
            // what stands past the markers is text.
            Event::Str(text)
                if code.is_none()
                    && let Some(marker) =
                        markers.iter().find(|marker| marker.contains(&range.start))
                    && *text == djot[range.clone()] =>
            {
                djot[marker.end.min(range.end)..range.end].to_string()
            }
            Event::Str(text) => {
                if let Some((_, lines)) = code.as_mut() {
                    lines.push_str(&text);
                }
                text.to_string()
            }
            Event::LeftSingleQuote => "\u{2018}".to_string(),
            Event::RightSingleQuote => "\u{2019}".to_string(),
            Event::LeftDoubleQuote => "\u{201c}".to_string(),
            Event::RightDoubleQuote => "\u{201d}".to_string(),
            Event::Ellipsis => "\u{2026}".to_string(),
            Event::EnDash => "\u{2013}".to_string(),
            Event::EmDash => "\u{2014}".to_string(),
            _ => continue,
        };
        let text: String = composed(&text)
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '|')
            .collect();
        if in_caption {
            if let Some(caption) = captions.last_mut() {
                caption.push_str(&text);
            }
            continue;
        }
        match notes.last() {
            Some(&note) => reading.notes[note].1.push_str(&text),
            None => reading.text.push_str(&text),
        }
    }
    reading
}

/// A link or a picture written by reference: where it starts, what it finds (its
/// kind and its address), the attributes it has, its definition's among them, and
/// whether it is found by a heading's text: its label no definition's, as the parser
/// resolves it (see [`resolved_with_addresses_blanked`]).
struct Reference {
    at: usize,
    /// Its address as the parser gives it, in the form it was typed in.
    address: String,
    finds: String,
    attributes: String,
    by_heading: bool,
}

/// Each link and picture of `djot` written by reference, in order.
fn found_by_reference(djot: &str) -> Vec<Reference> {
    use jotdown::{Container, Event, LinkType, SpanLinkType};
    // Each one found: the address it resolves to, when the parser resolves it.
    let mut found: Vec<(Reference, Option<String>)> = Vec::new();
    for (event, range) in jotdown::Parser::new(djot).into_offset_iter() {
        let (kind, address, how, attributes) = match event {
            Event::Start(
                Container::Link(
                    address,
                    LinkType::Span(how @ (SpanLinkType::Reference | SpanLinkType::Unresolved)),
                ),
                attributes,
            ) => ("link", address, how, attributes),
            Event::Start(
                Container::Image(
                    address,
                    how @ (SpanLinkType::Reference | SpanLinkType::Unresolved),
                ),
                attributes,
            ) => ("picture", address, how, attributes),
            _ => continue,
        };
        found.push((
            Reference {
                at: range.start,
                address: address.to_string(),
                finds: format!("{kind} {}", composed(&address)),
                attributes: format!("{attributes:?}"),
                by_heading: false,
            },
            (how == SpanLinkType::Reference).then(|| address.to_string()),
        ));
    }
    // Read again with every definition's address made another, byte for byte in place:
    // what still resolves to the same `#id` there was found by a heading's text, as the
    // parser resolves a label (a definition first).
    let blanked = resolved_with_addresses_blanked(djot);
    found
        .into_iter()
        .map(|(reference, resolved)| Reference {
            by_heading: resolved
                .filter(|address| address.starts_with('#'))
                .is_some_and(|address| blanked.get(&reference.at) == Some(&Some(address))),
            ..reference
        })
        .collect()
}

/// What each link and picture of `djot` written by reference resolves to, by where
/// it starts, once every definition's address is made one no heading has (each of its
/// bytes but whitespace a U+0001, so that every offset stays). Where the store changes
/// only the `#` an address starts with, all of it is changed here.
fn resolved_with_addresses_blanked(djot: &str) -> std::collections::HashMap<usize, Option<String>> {
    use jotdown::{Container, Event, LinkType, SpanLinkType};
    let mut bytes = djot.as_bytes().to_vec();
    let mut in_definition = false;
    for (event, range) in jotdown::Parser::new(djot).into_offset_iter() {
        match event {
            Event::Start(Container::LinkDefinition { .. }, _) => in_definition = true,
            Event::End(Container::LinkDefinition { .. }) => in_definition = false,
            Event::Str(_) if in_definition => bytes[range]
                .iter_mut()
                .filter(|byte| !byte.is_ascii_whitespace())
                .for_each(|byte| *byte = 1),
            _ => {}
        }
    }
    let blanked = String::from_utf8(bytes).expect("whole characters replaced by ASCII");
    jotdown::Parser::new(&blanked)
        .into_offset_iter()
        .filter_map(|(event, range)| match event {
            Event::Start(Container::Link(address, LinkType::Span(how)), _)
            | Event::Start(Container::Image(address, how), _) => match how {
                SpanLinkType::Reference => Some((range.start, Some(address.to_string()))),
                SpanLinkType::Unresolved => Some((range.start, None)),
                SpanLinkType::Inline => None,
            },
            _ => None,
        })
        .collect()
}

/// Each element of `djot` that has an id, in order: its place among the elements the
/// parser opens, and its id (a heading's, automatic or given, or one an attribute
/// gives any other element). A section's is its heading's, and is not counted twice.
fn id_elements(djot: &str) -> Vec<(usize, String)> {
    use jotdown::{Container, Event};
    let mut ids = Vec::new();
    let mut opened = 0usize;
    for event in jotdown::Parser::new(djot) {
        if let Event::Start(container, attributes) = event {
            match container {
                Container::Section { .. } => {}
                Container::Heading { id, .. } => ids.push((opened, id.to_string())),
                _ => {
                    if let Some(id) = attributes.get_value("id") {
                        ids.push((opened, id.to_string()));
                    }
                }
            }
            opened += 1;
        }
    }
    ids
}

/// What every link, picture and definition of `djot` finds, in order, read here on
/// its own: an address `#id` finds the first element with exactly that id, told by
/// its place among the elements opened, and how many have it; any other address is
/// itself, byte for byte. No form is folded into another. A link or a picture is told
/// with its attributes, its definition's among them.
fn what_links_find(djot: &str) -> Vec<String> {
    use jotdown::{Container, Event};
    let ids = id_elements(djot);
    let finds = |address: &str| match address.strip_prefix('#') {
        Some(fragment) if ids.iter().any(|(_, id)| id == fragment) => {
            let named: Vec<usize> = ids
                .iter()
                .filter(|(_, id)| id == fragment)
                .map(|(at, _)| *at)
                .collect();
            format!("element {} of {}", named[0], named.len())
        }
        _ => format!("{address:?}"),
    };
    let mut found = Vec::new();
    let mut definition: Option<String> = None;
    for event in jotdown::Parser::new(djot) {
        match event {
            Event::Start(Container::Link(address, kind), attributes) => {
                found.push(format!("link {kind:?} {} {attributes:?}", finds(&address)));
            }
            Event::Start(Container::Image(address, kind), attributes) => {
                found.push(format!(
                    "picture {kind:?} {} {attributes:?}",
                    finds(&address)
                ));
            }
            Event::Start(Container::LinkDefinition { .. }, _) => definition = Some(String::new()),
            Event::Str(text) => {
                if let Some(address) = definition.as_mut() {
                    address.push_str(&text);
                }
            }
            Event::End(Container::LinkDefinition { .. }) => {
                if let Some(address) = definition.take() {
                    found.push(format!("definition {}", finds(&address)));
                }
            }
            _ => {}
        }
    }
    found
}

/// Whether composing `text` into `candidate` changes something no composing of
/// addresses could keep, read here on its own: two elements come to share an id or
/// stop sharing one, a heading's automatic id becomes other than its own composed
/// (two headings meeting in one form, one of them numbered), or a link, a picture or
/// a definition that found nothing comes to find something. Only that is a reason to
/// give up.
fn a_reason_to_give_up(text: &str, candidate: &str) -> bool {
    use jotdown::{Container, Event, LinkType, SpanLinkType};
    let was = id_elements(text);
    let is = id_elements(candidate);
    if was.len() != is.len() {
        return true;
    }
    for i in 0..was.len() {
        if composed(&was[i].1) != is[i].1 {
            return true;
        }
        for j in i + 1..was.len() {
            if (was[i].1 == was[j].1) != (is[i].1 == is[j].1) {
                return true;
            }
        }
    }
    let resolved = |djot: &str| -> Vec<bool> {
        jotdown::Parser::new(djot)
            .filter_map(|event| match event {
                Event::Start(Container::Link(_, LinkType::Span(how)), _)
                | Event::Start(Container::Image(_, how), _) => {
                    (how != SpanLinkType::Inline).then_some(how == SpanLinkType::Reference)
                }
                _ => None,
            })
            .collect()
    };
    let comes_to_find = what_links_find(text)
        .into_iter()
        .zip(what_links_find(candidate))
        // An address `#id` that named nothing (written as itself) comes to name an
        // element. Any other address finding something else is no reason.
        .any(|(was, is)| was.contains(" \"#") && is.contains(" element "));
    comes_to_find
        || resolved(text)
            .into_iter()
            .zip(resolved(candidate))
            .any(|(was, is)| !was && is)
}

/// The first text the parser reads in `djot` that is not composed, outside what is
/// kept as it was typed: code, raw content, math, a definition, an autolink, and a
/// link or a picture whose text is its label (`[text][]`) and that no heading finds.
/// What closes a link or a picture found by a heading, its label among it, is read
/// too. Read here on its own, apart from the store's own reading.
fn uncomposed_text(djot: &str) -> Option<String> {
    use jotdown::{Container, Event, LinkType, SpanLinkType};
    use skribisto_model::text_form::is_composed;
    let by_heading: std::collections::HashSet<usize> = found_by_reference(djot)
        .into_iter()
        .filter(|reference| reference.by_heading)
        .map(|reference| reference.at)
        .collect();
    // What is kept as typed, by where it starts and ends, and the text read.
    let mut kept: Vec<std::ops::Range<usize>> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut texts: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for (event, range) in jotdown::Parser::new(djot).into_offset_iter() {
        match event {
            Event::Start(
                Container::Verbatim
                | Container::Math { .. }
                | Container::RawInline { .. }
                | Container::CodeBlock { .. }
                | Container::RawBlock { .. }
                | Container::LinkDefinition { .. }
                | Container::Link(_, LinkType::AutoLink | LinkType::Email)
                | Container::Link(
                    _,
                    LinkType::Span(SpanLinkType::Reference | SpanLinkType::Unresolved),
                )
                | Container::Image(_, SpanLinkType::Reference | SpanLinkType::Unresolved),
                _,
            ) => open.push(range.start),
            Event::End(
                Container::Link(
                    _,
                    LinkType::Span(SpanLinkType::Reference | SpanLinkType::Unresolved),
                )
                | Container::Image(_, SpanLinkType::Reference | SpanLinkType::Unresolved),
            ) => {
                if let Some(start) = open.pop() {
                    if by_heading.contains(&start) {
                        texts.push((range.clone(), djot[range.clone()].to_string()));
                    } else if djot[range.clone()].starts_with("][]") {
                        kept.push(start..range.end);
                    }
                }
            }
            Event::End(
                Container::Verbatim
                | Container::Math { .. }
                | Container::RawInline { .. }
                | Container::CodeBlock { .. }
                | Container::RawBlock { .. }
                | Container::LinkDefinition { .. }
                | Container::Link(_, LinkType::AutoLink | LinkType::Email),
            ) => {
                if let Some(start) = open.pop() {
                    kept.push(start..range.end);
                }
            }
            Event::Str(text) => texts.push((range, text.to_string())),
            _ => {}
        }
    }
    texts
        .into_iter()
        .find(|(range, text)| {
            !is_composed(text)
                && !kept
                    .iter()
                    .any(|kept| kept.start <= range.start && range.end <= kept.end)
        })
        .map(|(_, text)| text)
}

/// Each heading of `djot`, in order: its id as the parser makes it, in the form it
/// was typed in, and where it starts. Ids are told apart as the parser tells them: two
/// forms of one letter are two ids.
fn headings_at(djot: &str) -> Vec<(String, usize)> {
    use jotdown::{Container, Event};
    jotdown::Parser::new(djot)
        .into_offset_iter()
        .filter_map(|(event, range)| match event {
            Event::Start(Container::Heading { id, .. }, _) => Some((id.to_string(), range.start)),
            _ => None,
        })
        .collect()
}

/// What each link and picture of `djot` found by a definition finds, in order, with
/// where it starts: its kind and its address. One found by a heading's text is left
/// out, since the heading of a refused block is stored as its words and is no heading
/// any more ([`found_by_reference`] gives those), and so is one that finds nothing.
fn found_by_definition(djot: &str) -> Vec<(usize, String)> {
    use jotdown::{Container, Event, LinkType, SpanLinkType};
    let by_heading: std::collections::HashSet<usize> = found_by_reference(djot)
        .into_iter()
        .filter(|reference| reference.by_heading)
        .map(|reference| reference.at)
        .collect();
    jotdown::Parser::new(djot)
        .into_offset_iter()
        .filter_map(|(event, range)| match event {
            Event::Start(Container::Link(address, LinkType::Span(SpanLinkType::Reference)), _)
                if !by_heading.contains(&range.start) =>
            {
                Some((range.start, format!("link {}", composed(&address))))
            }
            Event::Start(Container::Image(address, SpanLinkType::Reference), _)
                if !by_heading.contains(&range.start) =>
            {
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

    // The composition step, on the text given when a load accepts it and on what is
    // stored: what every link, picture and definition finds is the same after it,
    // read by element and never by addresses folded to one form; composition is given
    // up only for a reason no composing of addresses could keep (`a_reason_to_give_up`),
    // and never because the text would read otherwise; and where it is not given up,
    // every text the parser reads is composed but what is kept as typed.
    let composition = |text: &str| -> std::result::Result<(), TestCaseError> {
        let out = typed_text_in_nfc(text.to_string());
        prop_assert_eq!(
            what_links_find(text),
            what_links_find(&out),
            "composed as {:?}",
            out
        );
        let candidate = composed_where_text(text);
        if out == text && candidate != text {
            prop_assert!(
                a_reason_to_give_up(text, &candidate),
                "composition given up for no reason: {:?}, would be {:?}",
                text,
                candidate
            );
            let read = |text: &str| {
                djot_plain_text(text)
                    .map(|(text, _)| composed(&text).into_owned())
                    .ok()
            };
            prop_assert_eq!(read(text), read(&candidate), "given up: {:?}", text);
        } else if let Some(typed) = uncomposed_text(&out) {
            prop_assert!(false, "{:?} left as typed in {:?}", typed, out);
        }
        Ok(())
    };
    if crate::djot_depth::check(djot).is_ok() {
        composition(djot)?;
    }
    composition(&stored.djot)?;
    prop_assert_eq!(
        typed_text_in_nfc(stored.djot.clone()),
        stored.djot.clone(),
        "what is stored is in the form it is stored in"
    );

    // No element is given attributes it did not have, wherever they are written, and
    // no set is left given to nothing that was given to an element.
    let owners = |djot: &str| {
        let mut owners: std::collections::HashMap<(String, &'static str), usize> =
            Default::default();
        // A set given to nothing counts too: an attribute line left standing alone
        // where it was given to an element would be one.
        for owner in attribute_owners(djot) {
            *owners.entry(owner).or_default() += 1;
        }
        owners
    };
    let was_owned = owners(djot);
    for (owner, count) in owners(&stored.djot) {
        prop_assert!(
            was_owned.get(&owner).copied().unwrap_or_default() >= count,
            "{:?} given to more than it was: {:?}",
            owner,
            stored.djot
        );
    }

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
        // The same elements, so what each link finds is told by element: a heading
        // composed may take another number (`#été-1`), and be the same heading.
        prop_assert_eq!(
            what_links_find(djot),
            what_links_find(&stored.djot),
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

        // The rest of the text is stored unchanged, and reads unchanged. A text with
        // a block a load accepts is stored block by block: nothing generated here is
        // refused for what its blocks add up to, so nothing lets the store give that
        // up, a definition copied from a refused block least of all.
        let typed = typed_text_in_nfc(djot.to_string());
        let kept_as_written: Vec<(std::ops::Range<usize>, String)> =
            crate::djot_words::top_blocks(&typed)
                .into_iter()
                .filter_map(|block| {
                    let kept = crate::djot_depth::admit(typed[block.clone()].to_string()).ok()?;
                    Some((block, kept))
                })
                .collect();
        // An attribute line that is a block of its own is the next block's, and goes
        // with it when that one is refused: it is kept as written only when what it
        // is given to is, or when nothing follows it.
        let blocks = crate::djot_words::top_blocks(&typed);
        let refused_next = |from: usize| {
            blocks[from + 1..]
                .iter()
                .find(|block| crate::djot_words::attribute_line(&typed[(*block).clone()]).is_none())
                .is_some_and(|block| {
                    crate::djot_depth::admit(typed[block.clone()].to_string()).is_err()
                })
        };
        let by_block = kept_as_written.iter().any(|(block, kept)| {
            let at = blocks
                .iter()
                .position(|b| b == block)
                .expect("one of the blocks");
            !trim_djot_whitespace(kept).is_empty()
                && !(crate::djot_words::attribute_line(&typed[block.clone()]).is_some()
                    && refused_next(at))
        });
        prop_assert_eq!(
            stored_by_block(&typed).is_some(),
            by_block,
            "stored block by block when a block is kept, and only then: {:?}",
            stored.djot
        );
        // The words, all of them and no other, in the order they were written:
        // outside every footnote, and footnote by footnote, each still the footnote
        // of its label. And each code block and raw block as it was typed, to the
        // space. Block by block or not: with no block kept, the text is stored as
        // one refused block is.
        let was = reading(&typed);
        let is = reading(&stored.djot);
        prop_assert_eq!(&was.text, &is.text, "stored as {:?}", stored.djot);
        prop_assert_eq!(&was.notes, &is.notes, "stored as {:?}", stored.djot);
        prop_assert_eq!(
            &was.note_attributes,
            &is.note_attributes,
            "stored as {:?}",
            stored.djot
        );
        prop_assert_eq!(&was.code, &is.code, "stored as {:?}", stored.djot);
        prop_assert_eq!(
            &was.code_attributes,
            &is.code_attributes,
            "stored as {:?}",
            stored.djot
        );
        if by_block {
            // A link or a picture of a block kept as written finds the address it
            // found and has the attributes it had, the definition that gives them
            // standing in a refused block or not. One found by a heading's text
            // finds what the kept blocks let it find: the heading when it is kept,
            // and nothing when it stands in a refused block, where it is stored as
            // its words and is no heading any more.
            // The kept blocks alone, a line between them that closes whatever the
            // one before leaves open, as the words of a refused block do.
            let alone: Vec<&str> = kept_as_written
                .iter()
                .map(|(_, kept)| kept.as_str())
                .collect();
            // Kept blocks that stand next to each other in the text stand so in what
            // is stored, byte for byte, and are read so here: only where a refused
            // block stood between two does a line close what the first leaves open.
            // (The parser's first pass carries an attribute set past the block it
            // stands above, so a line between two that stood together changes what
            // they read as.)
            let mut alone_text = String::new();
            for (at, ((block, _), kept)) in kept_as_written.iter().zip(&alone).enumerate() {
                alone_text.push_str(kept);
                let together = kept_as_written
                    .get(at + 1)
                    .is_some_and(|(next, _)| next.start == block.end);
                if at + 1 < alone.len() && !together {
                    alone_text.push_str("\n\n* * *\n\n");
                }
            }
            let alone = found_by_reference(&alone_text);
            let kept: Vec<Reference> = found_by_reference(&typed)
                .into_iter()
                .filter(|reference| {
                    kept_as_written
                        .iter()
                        .any(|(block, _)| block.contains(&reference.at))
                })
                .collect();
            prop_assert_eq!(kept.len(), alone.len(), "the kept blocks read alone");
            // What each finds is told by element, not by address: the headings left
            // in what is stored are the kept blocks' headings, in order, whatever
            // number composing gives their ids. A heading's id is matched exactly,
            // the first that has it, as a load resolves it.
            let headings = headings_at(&typed);
            let in_kept = |at: usize| kept_as_written.iter().any(|(block, _)| block.contains(&at));
            let kept_headings: Vec<usize> = headings
                .iter()
                .map(|(_, at)| *at)
                .filter(|at| in_kept(*at))
                .collect();
            let alone_headings = headings_at(&alone_text);
            prop_assert_eq!(kept_headings.len(), alone_headings.len());
            let stored_headings = headings_at(&stored.djot);
            prop_assert_eq!(kept_headings.len(), stored_headings.len());
            let heading = |address: &str, headings: &[(String, usize)]| {
                let id = address.strip_prefix('#')?;
                headings.iter().position(|(heading, _)| heading == id)
            };
            // One exemption, and only where it applies: when a heading stands in a
            // refused block, a link that names it (by its text or by its id as an
            // address), or whose address `#id` names no kept heading, finds what the
            // kept blocks alone let it find. That heading is stored as its words and
            // is no heading any more, and the ids it took (its own, and the automatic
            // one the parser reserves for it even when it is given another) are free.
            let refused_heading = kept_headings.len() < headings.len();
            // One found by a definition keeps the address it gives, wherever the
            // definition stands: it names a kept heading, or nothing any more.
            let left_to_find = |whole: &Reference, alone: &Reference| {
                let left = if whole.by_heading { alone } else { whole };
                match heading(&left.address, &alone_headings) {
                    Some(kept) => format!("heading {kept}"),
                    None => left.finds.clone(),
                }
            };
            let mut found: Vec<(String, String)> = Vec::new();
            for (whole, alone) in kept.into_iter().zip(alone) {
                let finds = match heading(&whole.address, &headings) {
                    Some(at) => match kept_headings
                        .iter()
                        .position(|&kept| kept == headings[at].1)
                    {
                        Some(kept) => format!("heading {kept}"),
                        None => left_to_find(&whole, &alone),
                    },
                    None if refused_heading && whole.address.starts_with('#') => {
                        left_to_find(&whole, &alone)
                    }
                    None => whole.finds.clone(),
                };
                found.push((finds, whole.attributes));
            }
            let finds: Vec<(String, String)> = found_by_reference(&stored.djot)
                .into_iter()
                .map(|reference| {
                    let finds = match heading(&reference.address, &stored_headings) {
                        Some(kept) => format!("heading {kept}"),
                        None => reference.finds,
                    };
                    (finds, reference.attributes)
                })
                .collect();
            prop_assert_eq!(found, finds, "stored as {:?}", stored.djot);
        } else {
            // No block is kept, so no link is left, and no definition is written.
            prop_assert!(
                found_by_reference(&stored.djot).is_empty(),
                "{:?}",
                stored.djot
            );
            prop_assert!(
                !jotdown::Parser::new(&stored.djot).any(|event| matches!(
                    event,
                    jotdown::Event::Start(jotdown::Container::LinkDefinition { .. }, _)
                )),
                "{:?}",
                stored.djot
            );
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

    // A text with no block kept is its words alone: there is no link left to find
    // anything, and no definition is written.
    let alone = format!("::: x\n{deep}\n[lamp][e]\n\n[e]: u\n");
    assert_eq!(
        storable_djot(alone).expect("stored").djot,
        "lamp \u{e9}t\u{e9} lamp"
    );
}

/// The one thing a refused block takes from a block kept as written: a link or a
/// picture found by a heading's text, when the heading stands in the refused block.
/// The heading is stored as its words and is no heading any more, so the link, the
/// same bytes, finds nothing; no definition could say where it led. Its words are
/// kept, and the heading's. The property holds every other link to what it found.
#[test]
fn a_link_or_a_picture_found_by_a_heading_in_a_refused_block_finds_nothing() {
    let deep = refused_line();
    // A link.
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
    // A picture found by a heading's text has the same limit, and no other link or
    // picture has: one found by a heading that is kept goes on finding it.
    let by_heading = format!("![lamp][Title] [Kept][]\n\n::: x\n{deep}\n# Title\n:::\n\n# Kept\n");
    assert_eq!(
        link_targets(&by_heading),
        [
            ("image Reference".to_string(), "#Title".to_string()),
            ("Span(Reference)".to_string(), "#Kept".to_string())
        ]
    );
    let stored = storable_djot(by_heading.clone()).expect("stored");
    assert_eq!(
        stored.djot,
        "![lamp][Title] [Kept][]\n\nlamp \u{e9}t\u{e9}\n\nTitle\n\n# Kept\n"
    );
    assert_eq!(
        link_targets(&stored.djot),
        [
            ("image Unresolved".to_string(), "Title".to_string()),
            ("Span(Reference)".to_string(), "#Kept".to_string())
        ]
    );
    stored_as_promised(&by_heading).expect("what is promised of every text");

    stored_as_promised(&format!("[Title][]\n\n::: x\n{deep}\n# Title\n:::\n"))
        .expect("what is promised of every text");
    // An attribute line given to a heading kept as written stays on it, and the
    // picture finds the heading by the id that line gives it, before and after. The
    // case the property found at 150,000 cases, in its own reading of the kept blocks.
    let named = format!(
        "{deep}\n`\n{{#night}}\n# Un e\u{301}te\u{301}\n\nVoir ![lampe][Un e\u{301}te\u{301}] et e\u{301}te\u{301}.\n"
    );
    stored_as_promised(&named).expect("what is promised of every text");
    // An address with the refused heading's id, and one with the automatic id the
    // parser reserved for a refused heading given another: each names the kept
    // heading of that text once the refused one is words. The two cases the
    // property found at 150,000 cases.
    for refused in ["# Un", "{#autre}\n# Un"] {
        let djot = format!("::: x\n{refused}\n\n{deep}\n:::\n[voir]: #Un\n\n[voir][]\n\n# Un\n");
        let stored = storable_djot(djot.clone()).expect("stored");
        assert!(
            stored.djot.ends_with("[voir]: #Un\n\n[voir][]\n\n# Un\n"),
            "{:?}",
            stored.djot
        );
        let finds = &link_finds(&stored.djot)[0].1;
        assert!(
            finds.starts_with("element ") && finds.ends_with(" of 1"),
            "{finds:?}"
        );
        stored_as_promised(&djot).expect("what is promised of every text");
    }
    // A heading whose id is typed with combining accents: the limit is told by the
    // heading, whatever form its id is in. The case the property found at 150,000
    // cases.
    stored_as_promised(&format!(
        "::: x\n# `e\u{301}`\n{deep}\n:::\n[lamp][e\u{301}]\n"
    ))
    .expect("what is promised of every text");

    // A heading of the same text kept as written after it: the link found that one
    // under the id the refused heading left it, and finds it still, under the id it
    // has once the refused one is no heading. The case the property found.
    let after = format!("![lamp][Title]\n\n::: x\n{deep}\n# Title\n:::\n\n# Title\n");
    assert_eq!(
        link_targets(&after),
        [("image Reference".to_string(), "#Title-1".to_string())]
    );
    let stored = storable_djot(after.clone()).expect("stored");
    assert_eq!(
        stored.djot,
        "![lamp][Title]\n\nlamp \u{e9}t\u{e9}\n\nTitle\n\n# Title\n"
    );
    assert_eq!(
        link_targets(&stored.djot),
        [("image Reference".to_string(), "#Title".to_string())]
    );
    stored_as_promised(&after).expect("what is promised of every text");
}

/// `djot`, which a load refuses in part, as it is stored block by block: `stored`,
/// through either store, with all that is promised of every text.
fn assert_stored_by_block(djot: &str, stored: &str) {
    let by_block = storable_djot(djot.to_string()).expect("stored");
    assert!(by_block.flattened);
    assert_eq!(by_block.djot, stored, "{djot:?}");
    let by_editor = djot_for_storing(djot.to_string(), || panic!("not asked")).expect("stored");
    assert_eq!(by_editor.djot, stored);
    stored_as_promised(djot).expect("what is promised of every text");
}

/// A footnote defined in a refused block stays the footnote of its label, so the
/// mark that cites it in a block kept as written goes on finding it, and its words
/// stay in the footnote instead of joining the text. Once it was stored as a plain
/// paragraph: the mark, the same bytes, cited nothing.
#[test]
fn a_footnote_in_a_refused_block_stays_the_footnote_of_its_label() {
    let deep = refused_line();
    let words = "lamp \u{e9}t\u{e9}";
    let note = |text: &str| (String::from("n"), text.to_string());

    let djot = format!("See the note[^n].\n\n::: x\n{deep}\n[^n]: night lamp\n:::\n");
    let stored = format!("See the note[^n].\n\n{words}\n\n[^n]: night lamp\n");
    assert_stored_by_block(&djot, &stored);
    assert_eq!(reading(&stored).notes, [note("nightlamp")]);
    assert_eq!(reading(&stored).text, "Seethenote.lamp\u{e9}t\u{e9}");

    // One of several paragraphs, holding a list, code typed with its indentation
    // and another footnote: its paragraphs stay in it, each its words, the code
    // stays code, and the footnote inside it stands after it.
    let djot = format!(
        "See[^n].\n\n::: x\n{deep}\n[^n]: night _lamp_\n\n  second `par`\n\n  ```\n        code\n   x\n  ```\n\n  - item\n    more\n\n  [^m]: inner\n\n  back\n\nout\n:::\n\n  indented\n"
    );
    let stored = format!(
        "See[^n].\n\n{words}\n\n[^n]: night lamp\n\n     second par\n\n     ```\n        code\n     x\n     ```\n\n     item more\n\n     back\n\n[^m]: inner\n\nout\n\n  indented\n"
    );
    assert_stored_by_block(&djot, &stored);
    assert_eq!(
        reading(&stored).notes,
        [
            note("nightlampsecondparcodexitemmoreback"),
            (String::from("m"), String::from("inner"))
        ]
    );
    assert_eq!(reading(&stored).code, reading(&djot).code);
    assert_eq!(
        reading(&stored).code,
        [(String::new(), String::from("   code\nx\n"))]
    );

    // A footnote that is itself the refused block: its words, still in it.
    let djot = format!("See[^n].\n\n[^n]: {deep}\n\n  kept?\n\n  after\n");
    let stored = format!("See[^n].\n\n[^n]: {words}\n\n     kept?\n\n     after\n");
    assert_stored_by_block(&djot, &stored);

    // A label defined twice is defined twice, a footnote nothing cites is a
    // footnote, and the attribute line above one stays above it.
    let djot = format!(
        "See[^n].\n\n::: x\n{deep}\n{{.c}}\n[^n]: one\n\n[^n]: two\n\n[^o]: uncited\n:::\n"
    );
    let stored =
        format!("See[^n].\n\n{words}\n\n{{.c}}\n[^n]: one\n\n[^n]: two\n\n[^o]: uncited\n");
    assert_stored_by_block(&djot, &stored);

    // One whose first line is an attribute line: the footnote opens all the same,
    // and holds what is indented after it. The case the property found at 150,000
    // cases: the footnote was lost, and what it held was stored outside it.
    let djot = format!("See[^n].\n\n::: x\n[^n]: {{.c}}\n  night\n{deep}\n:::\n");
    // The attribute line is given to the paragraph after it, which is stored as
    // itself, so it stays above it, inside the footnote.
    let stored = format!("See[^n].\n\n[^n]: {{.c}}\n     night\n\n{words}\n");
    assert_stored_by_block(&djot, &stored);
    assert_eq!(reading(&stored).notes, [note("night")]);
    let djot = format!("See[^n].\n\n::: x\n[^n]: {{.c}}\n{deep}\n:::\n");
    assert_stored_by_block(&djot, &format!("See[^n].\n\n[^n]:\n\n{words}\n"));

    // A heading after it whose first line holds no text: its lines are its own,
    // outside the footnote. The case the property found at 150,000 cases, a second
    // time: they were read into the footnote's last paragraph.
    let djot =
        format!("See[^n].\n\n::: x\n{deep}\n[^n]: night\n\n  lamp\n# \n`\n![lamp](u)\n:::\n");
    let stored = format!("See[^n].\n\n{words}\n\n[^n]: night\n\n     lamp\n\n!\\[lamp\\]\\(u\\)\n");
    assert_stored_by_block(&djot, &stored);
    assert_eq!(reading(&stored).notes, [note("nightlamp")]);

    // In a quotation, going on over a line that does not state the quotation again.
    let djot = format!("See[^n].\n\n::: x\n{deep}\n\n> [^n]: night\nlamp\n:::\n");
    let stored = format!("See[^n].\n\n{words}\n\n[^n]: night lamp\n");
    assert_stored_by_block(&djot, &stored);

    // Code on the footnote's own line is indented by the space between the two,
    // which the parser takes off its lines: what is left is what is stored.
    let djot = format!("See[^n].\n\n::: x\n{deep}\n[^n]: ```\n       lamp\n  night\n  ```\n:::\n");
    let stored =
        format!("See[^n].\n\n{words}\n\n[^n]:\n     ```\n      lamp\n     night\n     ```\n");
    assert_stored_by_block(&djot, &stored);
    assert_eq!(
        reading(&stored).code,
        [(String::new(), String::from(" lamp\nnight\n"))]
    );

    // With no block kept, the text is stored as that one refused block is: the
    // footnote stays one, and its words stay out of the text a reader is shown.
    let alone = format!("::: x\n{deep}\n[^n]: night lamp\n");
    let stored = storable_djot(alone.clone()).expect("stored");
    assert_eq!(stored.djot, format!("{words}\n\n[^n]: night lamp"));
    assert_eq!(reading(&stored.djot).notes, [note("nightlamp")]);
    assert_eq!(reading(&stored.djot).text, "lamp\u{e9}t\u{e9}");
    stored_as_promised(&alone).expect("what is promised of every text");
}

/// A footnote goes on through a blank line to any line indented after it. A block
/// kept as written that starts indented, after a refused block whose last piece is
/// a footnote, would be read into the footnote: a comment on a line of its own, which
/// is nothing in a document, ends the footnote first.
#[test]
fn a_block_kept_as_written_is_not_read_into_a_footnote_written_before_it() {
    let deep = refused_line();
    let words = "lamp \u{e9}t\u{e9}";
    let djot = format!("See[^n].\n\n::: x\n{deep}\n[^n]: night\n:::\n\n  after\n");
    let stored = format!("See[^n].\n\n{words}\n\n[^n]: night\n\n{{% %}}\n\n  after\n");
    assert_stored_by_block(&djot, &stored);
    assert_eq!(
        reading(&stored).notes,
        [(String::from("n"), String::from("night"))]
    );
    assert_eq!(reading(&stored).text, "See.lamp\u{e9}t\u{e9}after");
    assert_eq!(
        djot_plain_text(&stored).expect("read").0,
        format!("See\u{fffc}.\n{words}\nafter\nnight")
    );
    // An empty footnote all the same, and a tab.
    let djot = format!("See[^n].\n\n::: x\n{deep}\n[^n]:\n:::\n\n\tafter\n");
    let stored = format!("See[^n].\n\n{words}\n\n[^n]:\n\n{{% %}}\n\n\tafter\n");
    assert_stored_by_block(&djot, &stored);
    assert_eq!(reading(&stored).notes, [(String::from("n"), String::new())]);
    // Nothing is added where nothing would be read into it: a block that is not
    // indented, words or a definition after the footnote.
    for (rest, written) in [
        ("[^n]: night\n:::\n\nafter\n", "[^n]: night\n\nafter\n"),
        (
            "[^n]: night\n\nwords\n:::\n\n  after\n",
            "[^n]: night\n\nwords\n\n  after\n",
        ),
        (
            "[^n]: night\n\n[e]: u\n:::\n\n  after\n",
            "[^n]: night\n\n[e]: u\n\n  after\n",
        ),
    ] {
        assert_stored_by_block(
            &format!("See[^n].\n\n::: x\n{deep}\n{rest}"),
            &format!("See[^n].\n\n{words}\n\n{written}"),
        );
    }
}

/// A definition's address is no inline text to a load, however long and whatever it
/// holds: the parser reads it verbatim (`jotdown`'s `Container::LinkDefinition`), and
/// so does the check. A definition copied from a refused block never has the store
/// give up the blocks it keeps. The two texts a review gave as doing so, as it gave
/// them, are stored block by block, the kept paragraph as written and its link
/// finding what it found.
#[test]
fn a_definition_of_any_address_leaves_the_kept_blocks_as_written() {
    // As the review gave them: a quotation of nothing nested 97 deep in a div
    // nothing closes, then a definition holding a backtick and 513 lines of the
    // address, or (inside the quotation) 400,000 `[`.
    let empty = format!("{}>", "> ".repeat(96));
    let ticks = format!("`\n{}", " x\n".repeat(513));
    let brackets = "[".repeat(400_000);
    for (djot, definition) in [
        (
            format!("[lamp][e] stays.\n\n::: x\n{empty}\n[e]: {ticks}"),
            format!("[e]: {}", ticks.trim_end()),
        ),
        (
            format!("[lamp][e] stays.\n\n::: x\n{empty} [e]: {brackets}\n"),
            format!("[e]: {brackets}"),
        ),
    ] {
        assert!(crate::djot_depth::check(&djot).is_err());
        let stored = storable_djot(djot.clone()).expect("stored");
        assert!(stored.flattened);
        assert_eq!(stored.djot, format!("[lamp][e] stays.\n\n{definition}\n"));
        assert_eq!(link_targets(&stored.djot), link_targets(&djot));
    }
    let deep = refused_line();
    for address in [format!("`\n{}", " x\n".repeat(513)), "[".repeat(400_000)] {
        let definition = format!("[e]: {}", address.trim_end());
        assert!(crate::djot_depth::check(&definition).is_ok());
        let djot = format!("[lamp][e] stays.\n\n::: x\n{deep}\n{definition}\n:::\n");
        let stored = storable_djot(djot.clone()).expect("stored");
        assert_eq!(
            stored.djot,
            format!("[lamp][e] stays.\n\nlamp \u{e9}t\u{e9}\n\n{definition}\n")
        );
        assert!(stored_by_block(&djot).is_some());
        assert_eq!(link_targets(&stored.djot), link_targets(&djot));
        assert_eq!(found_by_definition(&stored.djot).len(), 1);
    }
}

/// A row of a table is its ruler, which shows nothing, only when every cell of it
/// is dashes with a colon or a dash at either end: the parser's rule. A row of
/// colons and dashes that is no ruler is a row of text, and was once dropped.
#[test]
fn a_row_of_dashes_and_colons_is_left_out_only_when_it_is_a_ruler() {
    let deep = refused_line();
    let words = "lamp \u{e9}t\u{e9}";
    let djot = format!(
        "::: x\n{deep}\n| : |\n| -:- |\n| -- | : |\n| - |\n| :-: | --- | -: | :- |\n:::\n\nkept\n"
    );
    // `--` in a row of text is a dash, as anywhere in a paragraph.
    assert_eq!(reading(&djot).text, "lamp\u{e9}t\u{e9}:-:-\u{2013}:kept");
    assert_stored_by_block(
        &djot,
        &format!("{words}\n\n\\| : \\|\n\n\\| -:- \\|\n\n\\| \u{2013} \\| : \\|\n\nkept\n"),
    );
}

/// What is written for another format is no text of this one, and no document shows
/// it: a raw block of a refused block is stored as the raw block it is, outside
/// every container, and not as paragraphs a reader would be shown.
#[test]
fn a_raw_block_in_a_refused_block_stays_a_raw_block() {
    let deep = refused_line();
    let words = "lamp \u{e9}t\u{e9}";
    let djot = format!("::: x\n{deep}\n> ``` =html\n>   <b>night</b>\n> ```\n:::\n\nkept\n");
    let stored = format!("{words}\n\n``` =html\n  <b>night</b>\n```\n\nkept\n");
    assert_stored_by_block(&djot, &stored);
    assert_eq!(
        reading(&stored).code,
        [(String::from("=html"), String::from("  <b>night</b>"))]
    );
    assert_eq!(
        djot_plain_text(&stored).expect("read").0,
        format!("{words}\nkept")
    );
}

/// Code is stored as it was typed: a code block of a refused block stays a code
/// block, with its language, and each line keeps the spaces before and after it but
/// those the fence's own indentation takes off, as the parser reads it. A paragraph
/// would keep none of them. Its fence is longer than any the lines hold.
#[test]
fn a_code_block_in_a_refused_block_keeps_its_lines_as_typed() {
    let deep = refused_line();
    let words = "lamp \u{e9}t\u{e9}";
    let djot = format!(
        "::: x\n{deep}\n  ~~~ rust\n      fn lamp() {{}}  \n night\n\n\t``` \n  ~~~\n\n- item\n\n  ```\n    in the item\n  ```\n:::\n\nkept\n"
    );
    let stored = format!(
        "{words}\n\n```` rust\n    fn lamp() {{}}  \nnight\n\n``` \n````\n\nitem\n\n```\n  in the item\n```\n\nkept\n"
    );
    assert_stored_by_block(&djot, &stored);
    assert_eq!(reading(&stored).code, reading(&djot).code);
    assert_eq!(
        reading(&stored).code,
        [
            (
                String::from("rust"),
                String::from("    fn lamp() {}  \nnight\n\n``` \n")
            ),
            (String::new(), String::from("  in the item\n")),
        ]
    );
    // A code block nothing closes ends with what holds it, and one that holds
    // nothing is nothing of the writer's.
    let djot = format!("::: x\n{deep}\n> ```\n>   lamp\n\n```\n```\n:::\n\nkept\n");
    assert_stored_by_block(&djot, &format!("{words}\n\n```\n  lamp\n```\n\nkept\n"));
}

/// An attribute line directly above a definition is the definition's, and every link
/// found by it has those attributes: it is kept above the definition. One with a
/// line between it and the definition belongs to nothing, as it did.
#[test]
fn an_attribute_line_above_a_definition_is_kept_with_it() {
    let deep = refused_line();
    let words = "lamp \u{e9}t\u{e9}";
    let attributes = |djot: &str| -> Vec<String> {
        found_by_reference(djot)
            .into_iter()
            .map(|reference| reference.attributes)
            .collect()
    };
    let djot = format!(
        "[lamp][e] [night][f]\n\n::: x\n{deep}\n{{.hidden}}\n{{#d}}\n[e]: http://u\n\n{{.lost}}\n\n[f]: v\n:::\n"
    );
    let stored = format!(
        "[lamp][e] [night][f]\n\n{words}\n\n{{.hidden}}\n{{#d}}\n[e]: http://u\n\n[f]: v\n"
    );
    assert_stored_by_block(&djot, &stored);
    assert_eq!(attributes(&stored), attributes(&djot));
    assert_eq!(attributes(&stored).len(), 2);
    assert!(attributes(&stored)[0].contains("hidden") && attributes(&stored)[0].contains('d'));
    assert!(!attributes(&stored)[1].contains("lost"));
    // In a quotation, the attribute line and the definition are the quotation's.
    let djot = format!("[lamp][e]\n\n::: x\n{deep}\n\n> {{.hidden}}\n> [e]: u\n:::\n");
    assert_stored_by_block(
        &djot,
        &format!("[lamp][e]\n\n{words}\n\n{{.hidden}}\n[e]: u\n"),
    );
    // Above a quotation, the attribute line is the quotation's and, by the parser's
    // rule, the definition's too that opens on the quotation's first line: it stands
    // until a line holds something else.
    let djot = format!("[lamp][e]\n\n::: x\n{deep}\n\n{{.hidden}}\n> [e]: u\n:::\n");
    assert_stored_by_block(
        &djot,
        &format!("[lamp][e]\n\n{words}\n\n{{.hidden}}\n[e]: u\n"),
    );
    assert_eq!(
        attributes(&djot),
        attributes("{.hidden}\n[e]: u\n\n[lamp][e]\n")
    );
    assert_eq!(
        attributes(&djot),
        attributes("[lamp][e]\n\n{.hidden}\n[e]: u\n")
    );
    // A paragraph of the quotation between the two leaves the definition none.
    let djot = format!("[lamp][e]\n\n::: x\n{deep}\n\n{{.lost}}\n> night\n>\n> [e]: u\n:::\n");
    assert_stored_by_block(&djot, &format!("[lamp][e]\n\n{words}\n\nnight\n\n[e]: u\n"));
    assert_eq!(attributes(&djot), ["{}"]);
}

/// A table's caption is stored with the words of a refused block, although a
/// document shows none: it is the writer's, and words are never dropped.
#[test]
fn a_tables_caption_in_a_refused_block_is_stored_as_words() {
    let deep = refused_line();
    let djot = format!("kept\n\n::: x\n{deep}\n| a |\n^ The _caption_\n  goes on\n:::\n");
    assert_stored_by_block(
        &djot,
        "kept\n\nlamp \u{e9}t\u{e9}\n\n\\| a \\|\n\nThe caption goes on\n",
    );
    assert!(
        !djot_plain_text("| a |\n^ The caption\n")
            .expect("read")
            .0
            .contains("caption")
    );
}

/// A fence of colons closes the outermost div it is long enough for, and every div
/// inside it: the parser's rule, which the cut into blocks follows. Here `::::`
/// closes the div of three colons that holds everything, so the `:::::` after it
/// opens a new div outside every container, which is kept as written. It looks like
/// a closing fence left behind, and is not one.
#[test]
fn a_fence_that_closes_an_outer_div_ends_the_block_where_the_parser_ends_it() {
    let deep = refused_line();
    let djot = format!("::: x\n{deep}\n::::: a\n:::: b\nday `\n{{#night}}\n::::\n:::::\nafter\n");
    let blocks: Vec<&str> = crate::djot_words::top_blocks(&djot)
        .into_iter()
        .map(|block| &djot[block])
        .collect();
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[1], ":::::\nafter\n");
    // The parser's own reading: three divs closed, then one opened.
    use jotdown::{Container, Event};
    let divs: Vec<String> = jotdown::Parser::new(&djot)
        .filter_map(|event| match event {
            Event::Start(Container::Div { class }, _) => Some(format!("open {class}")),
            Event::End(Container::Div { class }) => Some(format!("close {class}")),
            _ => None,
        })
        .collect();
    assert_eq!(
        divs,
        [
            "open x", "open a", "open b", "close b", "close a", "close x", "open ", "close "
        ]
    );
    assert_stored_by_block(
        &djot,
        "lamp \u{e9}t\u{e9}\n\nday\n\n\\{#night\\}\n\n:::::\nafter\n",
    );
}

/// After an attribute set, a comment that does not close over a line break has the
/// parser read the next line ahead from the source, the quotation's marker with it:
/// a document shows `> ` there. That is a marker, not a character of the text, and a
/// refused block's leaves are read past their markers, so it is not stored. The case
/// the property found once it held the words to what was written exactly; the
/// property leaves out what the parser takes from a line's markers, and nothing else.
#[test]
fn a_marker_the_parser_reads_ahead_as_text_is_not_stored() {
    let shallow = "> lamp\n> {.c}{% \n> :lamp:\n";
    assert_eq!(
        djot_plain_text(shallow).expect("read").0,
        "lamp {%  > ",
        "the document shows the marker"
    );
    assert_eq!(markers(shallow), [0..2, 7..9, 17..19]);
    assert_eq!(reading(shallow).text, "lamp{%");
    let djot = format!("{}\n> {{.c}}{{% \n> :lamp:\n", refused_line());
    let stored = storable_djot(djot.clone()).expect("stored");
    assert_eq!(stored.djot, "lamp \u{e9}t\u{e9} \\{%");
    stored_as_promised(&djot).expect("what is promised of every text");
    // The marker read ahead with the text after it, in one piece of the parser's:
    // the text is kept, and the marker is not.
    let joined = "# \n> {.c}{% \n> night[^lamp]\n";
    assert_eq!(
        djot_plain_text(joined).expect("read").0,
        "\n{%  > night\u{fffc}"
    );
    assert_eq!(reading(joined).text, "{%night");
    let djot = format!(
        "::: x\n# \n> {{.c}}{{% \n> night[^lamp]\n{}\n",
        refused_line()
    );
    stored_as_promised(&djot).expect("what is promised of every text");
    // The same comment with no attribute set before it reads no marker.
    let plain = "> lamp\n> {% \n> night\n";
    assert_eq!(djot_plain_text(plain).expect("read").0, "lamp {%  night");
    assert_eq!(reading(plain).text, "lamp{%night");
}

/// A document shows the rest of a picture's description as text once a picture
/// inside it has ended: the parser's events put it in the picture, and the document
/// does not. The words of a refused block are what a document shows, so they hold it;
/// the property reads it so too. The case the property found at 150,000 cases, once
/// it held the words to what was written exactly.
#[test]
fn a_picture_in_a_pictures_description_shows_the_rest_of_it() {
    for (djot, shown, read) in [
        ("![![lamp](v) night](u)\n", "\u{fffc} night", "night"),
        ("![![lamp](v)$`x` night](u)\n", "\u{fffc} night", "night"),
        ("![a ![lamp](v)](u)\n", "\u{fffc}", ""),
        ("![a ![lamp](v) night](u)\n", "\u{fffc} night", "night"),
        ("![a ![b ![c](d) e](f) g](u)\n", "\u{fffc} e g", "eg"),
        ("![a [b](c) night](u)\n", "\u{fffc}", ""),
        ("![lamp night](u)\n", "\u{fffc}", ""),
    ] {
        assert_eq!(djot_plain_text(djot).expect("read").0, shown, "{djot:?}");
        assert_eq!(reading(djot).text, read, "{djot:?}");
    }
    let djot = format!(
        "::: x\n![![lamp][n]$`\n`lamp](u)\n[lamp][n] night\n\n{}\n",
        refused_line()
    );
    let stored = storable_djot(djot.clone()).expect("stored");
    assert_eq!(stored.djot, "lamp lamp night\n\nlamp \u{e9}t\u{e9}");
    stored_as_promised(&djot).expect("what is promised of every text");
    let djot = format!(
        "::: x\n![lamp![lamp][n]$`\n`lamp](u)\n[lamp][n] night\n\n{}\n",
        refused_line()
    );
    stored_as_promised(&djot).expect("what is promised of every text");
}

/// Each block attribute set of `djot` and what the parser gives it to: the kind of
/// the element that opens with it, or `nothing` for a set given to nothing. A link's
/// definition shows nothing, and what its attributes do is give them to the links
/// and the pictures it finds: it is left out, and so are they, which
/// [`found_by_reference`] compares.
fn attribute_owners(djot: &str) -> Vec<(String, &'static str)> {
    use jotdown::{Container, Event};
    jotdown::Parser::new(djot)
        .filter_map(|event| match event {
            Event::Start(
                Container::Link(..) | Container::Image(..) | Container::LinkDefinition { .. },
                _,
            ) => None,
            Event::Start(container, attributes) if !attributes.is_empty() => Some((
                format!("{attributes:?}"),
                match container {
                    Container::Paragraph => "paragraph",
                    Container::CodeBlock { .. } => "code",
                    Container::RawBlock { .. } => "raw",
                    Container::Footnote { .. } => "footnote",
                    Container::Blockquote => "quotation",
                    Container::Div { .. } => "div",
                    Container::List { .. } => "list",
                    Container::ListItem | Container::TaskListItem { .. } => "item",
                    Container::Section { .. } => "section",
                    Container::Heading { .. } => "heading",
                    Container::Table => "table",
                    _ => "other",
                },
            )),
            // A set of comments alone gives nothing: the store writes one to end a
            // footnote or code.
            Event::Attributes(attributes)
                if (&attributes)
                    .into_iter()
                    .any(|(kind, _)| !matches!(kind, jotdown::AttributeKind::Comment)) =>
            {
                Some((format!("{attributes:?}"), "nothing"))
            }
            _ => None,
        })
        .collect()
}

/// One rule decides where a block attribute line of a refused block goes: where the
/// parser gives it, when that element is stored as itself (a paragraph, a code
/// block, a raw block, a footnote, a definition), and nowhere otherwise. Every kind
/// of element the store writes, under an attribute line at every place one can
/// stand: above the refused block, above its first block, above a later one, above a
/// container that is flattened, two in a row, and one a blank line gives to nothing.
/// Each is held to the parser's own reading of the same text three levels shallower,
/// which a load accepts, and stored block by block (beside a kept block) and whole
/// (in a div nothing closes, no block kept).
#[test]
fn an_attribute_line_goes_where_the_parser_gives_it_or_nowhere() {
    let deep = refused_line();
    let kinds = [
        ("paragraph", "lamp"),
        ("code", "```\nx\n```"),
        ("raw", "``` =html\n<b>x</b>\n```"),
        ("footnote", "[^n]: note"),
        ("definition", "[e]: u"),
    ];
    // (where the attribute lines stand, the text with `K` for the element, `KI` for
    // it in a list's item and `KQ` in a quotation, each of its lines marked so)
    let places = [
        ("above the refused block, a quotation", "{#a}\nDEEP\n\nK"),
        (
            "above the refused block, a div",
            "{#a}\n::: x\nK\n\nDEEP\n:::",
        ),
        ("above the refused block, a list", "{#a}\n- KI\n\n  DEEP"),
        ("two above the refused block", "{#a}\n{.b}\nDEEP\n\nK"),
        (
            "above the refused block, then a blank line",
            "{#a}\n\nDEEP\n\nK",
        ),
        ("above its first block", "::: x\n{#a}\nK\n\nDEEP\n:::"),
        ("above a later block", "::: x\nDEEP\n\n{#a}\nK\n:::"),
        (
            "above a quotation that is flattened",
            "::: x\nDEEP\n\n{#a}\n> KQ\n:::",
        ),
        (
            "above a list that is flattened",
            "::: x\nDEEP\n\n{#a}\n- KI\n:::",
        ),
        ("two in a row", "::: x\nDEEP\n\n{#a}\n{.b}\nK\n:::"),
        ("then a blank line", "::: x\nDEEP\n\n{#a}\n\nK\n:::"),
    ];
    let mut cells = 0;
    for (kind, element) in kinds {
        for (place, shape) in places {
            let body = shape
                .replace("DEEP", &deep)
                .replace("KI", &element.replace('\n', "\n  "))
                .replace("KQ", &element.replace('\n', "\n> "))
                .replace('K', element);
            for (whole, djot) in [
                (false, format!("[lamp][e] [see](#a)\n\n{body}\n")),
                (true, format!("::: z\n{body}\n")),
            ] {
                // Three levels shallower: within what a load accepts in every shape,
                // two divs around the quotation included.
                let shallow = djot.replacen("> ", "", 3);
                assert!(
                    crate::djot_depth::check(&shallow).is_ok(),
                    "{kind}, {place}"
                );
                assert!(crate::djot_depth::check(&djot).is_err(), "{kind}, {place}");
                let stored = storable_djot(djot.clone()).expect("stored").djot;
                let was = attribute_owners(&shallow);
                let is = attribute_owners(&stored);
                let what = format!("{kind}, {place}, whole {whole}: {stored:?}");
                for (attributes, owner) in &was {
                    let survives = matches!(*owner, "paragraph" | "code" | "raw" | "footnote");
                    if survives {
                        assert!(is.contains(&(attributes.clone(), *owner)), "{what}");
                    } else {
                        assert!(
                            is.iter()
                                .all(|(is, owner)| is != attributes || *owner == "nothing"),
                            "{what}"
                        );
                    }
                }
                // Nothing is given attributes it did not have.
                for (attributes, owner) in &is {
                    assert!(
                        *owner == "nothing" || was.contains(&(attributes.clone(), *owner)),
                        "{what}"
                    );
                }
                // A link found by a definition has the attributes it had. With no
                // block kept, there is no link left.
                if !whole {
                    let links = |djot: &str| -> Vec<(String, String)> {
                        found_by_reference(djot)
                            .into_iter()
                            .map(|reference| (reference.finds, reference.attributes))
                            .collect()
                    };
                    assert_eq!(links(&stored), links(&shallow), "{what}");
                }
                stored_as_promised(&djot).unwrap_or_else(|e| panic!("{what}: {e}"));
                cells += 1;
            }
        }
    }
    assert_eq!(cells, 5 * 11 * 2);
}

/// An attribute line the parser gives to an element that is flattened goes with it.
/// Kept as a block of its own with a blank line after it, `{#Title}` above a refused
/// quotation was given to nothing, and a heading of that text became the one element
/// with that id; copied onto a footnote the quotation opened, it gave the footnote
/// an id the parser never gave it, the heading's. The review's two texts, as given.
#[test]
fn an_attribute_line_of_a_flattened_element_goes_with_it() {
    let deep = refused_line();
    let words = "lamp \u{e9}t\u{e9}";
    let djot = format!("{{#Title}}\n{deep}\n\n# Title\n");
    assert_stored_by_block(&djot, &format!("{words}\n\n# Title\n"));
    let shallow = djot.replacen("> ", "", 2);
    assert_eq!(
        attribute_owners(&shallow),
        [("{#Title}".to_string(), "quotation")]
    );

    let quoted = format!("> {}", "> ".repeat(96));
    let djot = format!("::: x\n{{#Title}}\n> [^n]: the note\n{quoted}lamp\n:::\n\n# Title\n");
    let stored = storable_djot(djot.clone()).expect("stored").djot;
    assert_eq!(stored, "[^n]: the note\n\nlamp\n\n# Title\n");
    assert!(attribute_owners(&stored).is_empty());
    stored_as_promised(&djot).expect("what is promised of every text");
    // Above the footnote itself, it is the footnote's, and stays.
    let djot = format!("::: x\n{deep}\n\n{{#Title}}\n[^n]: the note\n:::\n\n# Title\n");
    assert_stored_by_block(
        &djot,
        &format!("{words}\n\n{{#Title}}\n[^n]: the note\n\n# Title\n"),
    );
}

/// Code a kept block leaves open, in a list's item, a footnote or a quotation, ends
/// where the block ends: a blank line put after it before a refused block's words was
/// one more line of the code, since the item goes on through it, and a line at the
/// margin would be too. A comment line, which is nothing, ends it. The case the
/// property found at 150,000 cases.
#[test]
fn code_a_kept_block_leaves_open_keeps_its_lines() {
    let deep = refused_line();
    let words = "lamp \u{e9}t\u{e9}";
    for kept in [
        "- ```\n  lamp\n",
        "[^n]: ```\n      lamp\n",
        "> ```\n> lamp\n",
    ] {
        let djot = format!("{kept}::: x\n{deep}\n:::\n");
        let stored = storable_djot(djot.clone()).expect("stored");
        assert_eq!(
            stored.djot,
            format!("{kept}{{% %}}\n\n{words}\n"),
            "{kept:?}"
        );
        assert_eq!(reading(&stored.djot).code, reading(&djot).code, "{kept:?}");
        stored_as_promised(&djot).unwrap_or_else(|e| panic!("{kept:?}: {e}"));
    }
}

/// A definition and the heading it names, both in a refused block: the definition is
/// kept, so a kept block's link found by it has the address and the attributes it had,
/// and the address names nothing any more. A link found by the heading's text finds
/// nothing at all.
#[test]
fn a_definition_naming_a_heading_of_a_refused_block_still_finds_its_link() {
    let deep = refused_line();
    let djot =
        format!("::: x\n{{.c}}\n[n]: #Title\n\n# Title\n\n{deep}\n:::\n\n[lamp][n] [Title][]\n");
    let stored = storable_djot(djot.clone()).expect("stored");
    assert_eq!(
        stored.djot,
        "Title\n\nlamp \u{e9}t\u{e9}\n\n{.c}\n[n]: #Title\n\n[lamp][n] [Title][]\n"
    );
    let found: Vec<(String, String)> = found_by_reference(&stored.djot)
        .into_iter()
        .map(|reference| (reference.finds, reference.attributes))
        .collect();
    assert_eq!(
        found,
        [
            ("link #Title".to_string(), "{.c}".to_string()),
            ("link Title".to_string(), "{}".to_string())
        ]
    );
    stored_as_promised(&djot).expect("what is promised of every text");
}

/// An attribute line that starts a text after blank lines is still the next block's:
/// the blank lines are in its piece, and it was taken for a block of its own, kept as
/// written and followed by a blank line. The set was left given to nothing, and what
/// the refused block stores as itself lost it: its footnote, or the definition it
/// opens with, whose links lost the class. The case the property found.
#[test]
fn an_attribute_line_after_blank_lines_is_the_next_blocks() {
    let deep = refused_line();
    let words = "lamp \u{e9}t\u{e9}";
    for blank in ["", "\n", "\n\n", " \t\n", "\r\n"] {
        assert_eq!(
            crate::djot_words::attribute_line(&format!("{blank}{{.c}}\n")),
            Some("{.c}"),
            "{blank:?}"
        );
        for (refused, stored_as) in [
            // The definition a refused div opens with has it, and the link it finds.
            (
                format!("::: x\n[n]: u\n\n{deep}\n:::\n\n[lamp][n]\n"),
                format!("{words}\n\n{{.c}}\n[n]: u\n\n[lamp][n]\n"),
            ),
            // A footnote has it.
            (
                format!("[^n]: {deep}\n\nnight\n"),
                format!("{{.c}}\n[^n]: {words}\n\nnight\n"),
            ),
            // A div is stored as its words: the set goes with it.
            (
                format!("::: x\n{deep}\n[e]: u\n:::\n\nnight\n"),
                format!("{words}\n\n[e]: u\n\nnight\n"),
            ),
        ] {
            let djot = format!("{blank}{{.c}}\n{refused}");
            let stored = storable_djot(djot.clone()).expect("stored");
            assert_eq!(stored.djot, stored_as, "{djot:?}");
            stored_as_promised(&djot).unwrap_or_else(|e| panic!("{djot:?}: {e}"));
        }
        // Above a block that is kept, both are kept to the byte.
        let djot = format!("{blank}{{.c}}\nnight\n\n{deep}\n");
        assert_eq!(
            storable_djot(djot).expect("stored").djot,
            format!("{blank}{{.c}}\nnight\n\n{words}\n")
        );
    }
}

/// A footnote whose first line holds only an attribute set is a footnote, not an
/// attribute line: it was held as one, given to the refused quotation under it, and
/// lost with it. The case the property found at 150,000 cases.
#[test]
fn a_footnote_opening_with_attributes_is_no_attribute_line() {
    let deep = refused_line();
    for opening in ["[^n]: {.c}", "> {.c}", "- {.c}"] {
        assert_eq!(
            crate::djot_words::attribute_line(&format!("{opening}\n")),
            None
        );
    }
    assert_eq!(crate::djot_words::attribute_line("{.c}\n"), Some("{.c}"));
    let djot = format!("\u{e9}t\u{e9}\n\n[^n]: {{.c}}\n{deep}\n");
    let stored = storable_djot(djot.clone()).expect("stored");
    assert_eq!(
        stored.djot,
        "\u{e9}t\u{e9}\n\n[^n]: {.c}\n\nlamp \u{e9}t\u{e9}\n"
    );
    assert_eq!(
        reading(&stored.djot).notes,
        [(String::from("n"), String::new())]
    );
    stored_as_promised(&djot).expect("what is promised of every text");
}

/// An attribute line above a code block or a raw block is the block's, and is
/// stored directly above its fence. The parser takes no attributes in a fence's
/// language, so the line above is where they stand. It was dropped.
#[test]
fn an_attribute_line_above_a_code_or_raw_block_stays_above_it() {
    let deep = refused_line();
    let words = "lamp \u{e9}t\u{e9}";
    for (block, stored) in [
        (
            "{.kept}\n``` =html\n<b>night</b>\n```",
            "{.kept}\n``` =html\n<b>night</b>\n```",
        ),
        ("{#id}\n~~~ rust\nlamp\n~~~", "{#id}\n``` rust\nlamp\n```"),
        ("{#id}\n{.c}\n```\nlamp\n```", "{#id}\n{.c}\n```\nlamp\n```"),
    ] {
        let djot = format!("::: x\n{deep}\n\n{block}\n:::\n\nkept\n");
        assert_stored_by_block(&djot, &format!("{words}\n\n{stored}\n\nkept\n"));
        assert_eq!(
            attribute_owners(stored),
            attribute_owners(&djot.replacen("> ", "", 2))
        );
    }
}
