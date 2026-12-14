// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A text a load would refuse, block by block: which of its blocks a load accepts,
//! and the words of the others.
//!
//! [`crate::convert::djot_for_storing`] stores a refused text with as much of its
//! formatting as a load accepts. That takes two things this module gives without ever
//! handing the refused part to a parser (see [`crate::djot_depth`] for why it cannot):
//!
//! * [`top_blocks`] cuts a text where a block starts outside every container. Such a
//!   line closes whatever was open before it, so each piece reads alone exactly as it
//!   reads in the text, and replacing one changes nothing of the others. One item of a
//!   list at the top level is a piece of its own: replaced by paragraphs, it leaves the
//!   items before and after it as two lists.
//! * [`block_words`] reads the words of one piece off the scan `djot_nesting` makes of
//!   it.
//!
//! # The one rule of a block's words
//!
//! **The words of a block are the text a document would show for it, each of its
//! leaves read as the document reads it.** A leaf is what the parser hands its inline
//! pass in one piece: a paragraph, a heading or a caption with every one of its lines
//! and the breaks between them as they are written, and one cell of a table row. The
//! scan says where each leaf's lines stand past the markers of the containers around
//! them; each leaf is then given to a document as a paragraph of its own, outside every
//! container, so nothing nested is ever parsed, and what the document shows for it is
//! what is kept. Nothing is read here by a rule of this module's own: no line is read
//! apart from its paragraph, no row apart from its cells, and no break is written as
//! anything else.
//!
//! What follows from the rule, and not from a case written for it:
//!
//! * a line break the document shows as a space (inside a paragraph, a mark or a
//!   comment) is a space, and the paragraph is one entry;
//! * a line break the document shows as one (a hard break, a break inside code) ends
//!   an entry;
//! * code is the characters written, a backslash at the end of its line and its
//!   dashes and quotation marks among them;
//! * a mark opened in one cell of a row and closed in the next is no mark, and each
//!   cell keeps its characters;
//! * a comment or an attribute written over two lines shows nothing.
//!
//! A leaf the document cannot be asked about (past what the inline pass can be given,
//! even with its lines joined as a load joins them) is kept as it is written, markup
//! and all: more than the document would show, and never less.
//!
//! Two things are kept that a document shows no text for, because they are the
//! writer's all the same: a table's caption, and a code block's lines.

use std::ops::Range;

use text_document::TextDocument;

use crate::convert::{is_djot_whitespace, trim_djot_whitespace};
use crate::djot_nesting::{DefinitionLine, Inline, InlineKind, Nesting};

/// The most containers a line is followed into. A line nested deeper is not read at
/// all: each later line of the block would cost a step per container, without end on a
/// text made for it. [`block_words`] gives such a block up.
const MAX_SCAN_DEPTH: usize = 1024;

/// The byte ranges of `text` that each hold one block outside every container, in
/// order, covering all of it: a block and the blank lines after it. Blank lines before
/// the first block go with it.
pub(crate) fn top_blocks(text: &str) -> Vec<Range<usize>> {
    let mut nesting = Nesting::default();
    let mut starts = Vec::new();
    let mut offset = 0;
    let mut first = true;
    for line in text.split_inclusive('\n') {
        if nesting.read_line(line, MAX_SCAN_DEPTH).top && !std::mem::take(&mut first) {
            starts.push(offset);
        }
        offset += line.len();
    }
    let mut ranges = Vec::with_capacity(starts.len() + 1);
    let mut from = 0;
    for start in starts {
        ranges.push(from..start);
        from = start;
    }
    ranges.push(from..text.len());
    ranges
}

/// One piece of a block's words, as the scan found it.
enum Found<'a> {
    /// A paragraph, a heading or a caption: its lines as the parser's inline pass is
    /// handed them, past the markers of the containers around them, each with the
    /// line break that ends it.
    Leaf(Vec<&'a str>),
    /// One row of a table, as written, and its cells: each is a leaf of its own.
    Row {
        written: &'a str,
        cells: Vec<&'a str>,
    },
    /// A code block's line, which is text as it stands.
    Raw(&'a str),
}

/// What [`block_read`] finds in one block.
pub(crate) struct BlockRead {
    /// The block's words: see [`block_words`].
    pub(crate) words: Vec<String>,
    /// The block's link definitions, each as it is written outside every container:
    /// `[label]: address`, and a line indented by a space for each line the address
    /// goes on over. They are no words, and a link or a picture of another block may
    /// be found by one.
    pub(crate) definitions: Vec<String>,
}

/// The words of `block`, one of [`top_blocks`]' pieces, in order: plain text, with
/// none of its Djot, as a document would show it (the module's rule). `None` when a
/// line of it nests deeper than the scan follows, so its words cannot be told from its
/// markers.
///
/// An entry is a line the document shows: a paragraph is one entry, its line breaks
/// spaces, unless it holds a hard break or code going on over a line break, which end
/// an entry each. A table's row is one entry and keeps its `|`. A code block's line is
/// one entry. Lines that hold no words are left out: fences, attributes, a table's
/// ruler, a link's definition. A picture is no word either: the character a document
/// stands for one by is left out, so that it is never stored as a character of the
/// text.
pub(crate) fn block_words(block: &str) -> Option<Vec<String>> {
    block_read(block).map(|read| read.words)
}

/// The words of `block` ([`block_words`]) and its link definitions, from one scan.
pub(crate) fn block_read(block: &str) -> Option<BlockRead> {
    let mut nesting = Nesting::default();
    let mut found: Vec<Found<'_>> = Vec::new();
    let mut definitions: Vec<String> = Vec::new();
    // The kind of the leaf the lines being read go on, as the parser's inline pass
    // gathers them (`djot_inline::InlineWork::line`).
    let mut open: Option<InlineKind> = None;
    for line in block.split_inclusive('\n') {
        let read = nesting.read_line(line, MAX_SCAN_DEPTH);
        if read.depth > MAX_SCAN_DEPTH {
            return None;
        }
        match read.definition {
            Some(DefinitionLine::Opens { from }) => {
                definitions.push(trimmed(line.get(from..).unwrap_or_default()).to_string());
            }
            Some(DefinitionLine::GoesOn { from }) => {
                if let Some(definition) = definitions.last_mut() {
                    definition.push_str("\n ");
                    definition.push_str(trimmed(line.get(from..).unwrap_or_default()));
                }
            }
            None => {}
        }
        match read.inline {
            Inline::Starts { kind, from } | Inline::Continues { kind, from } => {
                let goes_on = matches!(read.inline, Inline::Continues { .. }) && open == Some(kind);
                open = Some(kind);
                let text = line.get(from..).unwrap_or_default();
                // The parser hands over every leaf's lines without their leading
                // whitespace but a caption's (`djot_inline::trims`), which a
                // paragraph outside every container loses all the same.
                let text = text.trim_start_matches(is_djot_whitespace);
                if kind == InlineKind::TableRow {
                    let row = trimmed(text);
                    let ruler = row
                        .chars()
                        .all(|c| matches!(c, '|' | ':' | '-' | ' ' | '\t'));
                    if !row.is_empty() && !ruler {
                        let cells = crate::djot_inline::row_cells(row.as_bytes(), 0..row.len())
                            .into_iter()
                            .map(|cell| &row[cell])
                            .collect();
                        found.push(Found::Row {
                            written: row,
                            cells,
                        });
                    }
                } else if trimmed(text).is_empty() {
                    // Nothing is handed over for a line left empty.
                } else if let (true, Some(Found::Leaf(lines))) = (goes_on, found.last_mut()) {
                    lines.push(text);
                } else {
                    found.push(Found::Leaf(vec![text]));
                }
            }
            Inline::None => {
                open = None;
                if let Some(text) = read.raw.and_then(|from| line.get(from..)) {
                    // Its indentation is the block's or a container's, and a paragraph
                    // keeps none.
                    let text = trimmed(text);
                    if !text.is_empty() {
                        found.push(Found::Raw(text));
                    }
                }
            }
        }
    }
    let shown = shown(block, &found);
    let mut shown = shown.iter().map(Option::as_deref);
    let mut words = Vec::new();
    for piece in &found {
        match piece {
            Found::Leaf(lines) => match shown.next().flatten() {
                // A line the document shows is an entry: it breaks one at a hard
                // break and at a break inside code.
                Some(text) => words.extend(text.split(['\n', LINE_SEPARATOR]).map(str::to_string)),
                None => words.extend(lines.iter().map(|line| trimmed(line).to_string())),
            },
            Found::Row { written, cells } => {
                let read: Option<Vec<&str>> =
                    cells.iter().map(|_| shown.next().flatten()).collect();
                match read {
                    Some(cells) => {
                        let mut row = String::from("|");
                        for cell in cells {
                            row.push(' ');
                            // A cell holds no line break of the text: one the
                            // document shows in it is none of the row's.
                            row.push_str(trimmed(&cell.replace(['\n', LINE_SEPARATOR], " ")));
                            row.push_str(" |");
                        }
                        words.push(row);
                    }
                    None => words.push((*written).to_string()),
                }
            }
            Found::Raw(text) => words.push((*text).to_string()),
        }
    }
    let words = words
        .into_iter()
        .map(|line| trimmed(&line).to_string())
        .filter(|line| !line.is_empty())
        .collect();
    Some(BlockRead { words, definitions })
}

/// `text` without the whitespace Djot drops around it: a no-break space is a
/// character of the text, in a paragraph and in a link's address alike.
fn trimmed(text: &str) -> &str {
    trim_djot_whitespace(text)
}

/// The character a document's plain text holds for a line break inside a paragraph.
const LINE_SEPARATOR: char = '\u{2028}';

/// What a document shows for each leaf of `found`, in order: a [`Found::Leaf`], then
/// each cell of a [`Found::Row`]. `None` for a leaf the document cannot be asked
/// about, which is then kept as it is written. `block` is the text `found` was read
/// from.
///
/// The leaves are read in one parse when a load accepts them together, each a
/// paragraph of its own. When it does not, each is asked for on its own first, so
/// that one leaf past the limits does not take the reading of the others with it.
fn shown(block: &str, found: &[Found<'_>]) -> Vec<Option<String>> {
    let mut leaves: Vec<String> = Vec::new();
    for piece in found {
        match piece {
            Found::Leaf(lines) => {
                let mut leaf = String::new();
                for line in lines {
                    leaf.push_str(line);
                    if !line.ends_with('\n') {
                        leaf.push('\n');
                    }
                }
                leaves.push(leaf);
            }
            Found::Row { cells, .. } => {
                leaves.extend(cells.iter().map(|cell| format!("{cell}\n")));
            }
            Found::Raw(_) => {}
        }
    }
    if leaves.is_empty() {
        return Vec::new();
    }
    // What starts each leaf's paragraph, so that it can be read as nothing but a
    // paragraph and found again in what the document shows: a character the block
    // holds nowhere, which no reading of it can then show.
    let Some(probe) = ('\u{e000}'..='\u{f8ff}').find(|c| !block.contains(*c)) else {
        return vec![None; leaves.len()];
    };
    let all: Vec<&str> = leaves.iter().map(String::as_str).collect();
    if let Some(read) = read(probe, &all) {
        return read.into_iter().map(Some).collect();
    }
    let alone: Vec<bool> = leaves
        .iter()
        .map(|leaf| admitted(&paragraphs(probe, &[leaf])).is_some())
        .collect();
    let readable: Vec<&str> = all
        .iter()
        .zip(&alone)
        .filter_map(|(leaf, alone)| alone.then_some(*leaf))
        .collect();
    let mut read = read(probe, &readable).map(Vec::into_iter);
    alone
        .into_iter()
        .map(|alone| alone.then(|| read.as_mut()?.next()).flatten())
        .collect()
}

/// `leaves` as one text: each a paragraph outside every container that `probe` and a
/// space start, with its line breaks as they are written.
fn paragraphs(probe: char, leaves: &[&str]) -> String {
    let mut text = String::new();
    for leaf in leaves {
        text.push(probe);
        text.push(' ');
        text.push_str(leaf);
        text.push('\n');
    }
    text
}

/// `text` as a load takes it: itself, or with the lines of a paragraph past
/// [`crate::djot_depth::MAX_HELD_LINES`] joined as a load joins them. `None` when a
/// load refuses it.
fn admitted(text: &str) -> Option<String> {
    if crate::djot_depth::check(text).is_ok() {
        return Some(text.to_string());
    }
    crate::djot_depth::admit(text.to_string()).ok()
}

/// What a document shows for each of `leaves`, read in one parse. `None` when a load
/// refuses them together, or when what the document shows cannot be told apart leaf
/// by leaf.
fn read(probe: char, leaves: &[&str]) -> Option<Vec<String>> {
    if leaves.is_empty() {
        return Some(Vec::new());
    }
    // Each leaf is a paragraph outside every container, so only the inline limits can
    // refuse them.
    let text = admitted(&paragraphs(probe, leaves))?;
    let doc = TextDocument::new();
    doc.set_djot(&text).ok()?.wait().ok()?;
    let text = doc.to_plain_text().ok()?;
    let mut shown = text.split(probe);
    // Nothing stands before the first leaf.
    shown.next().filter(|before| trimmed(before).is_empty())?;
    let read: Vec<String> = shown
        .map(|leaf| trimmed(leaf).replace(crate::convert::OBJECT_ANCHOR, ""))
        .collect();
    (read.len() == leaves.len()).then_some(read)
}

#[cfg(test)]
#[path = "djot_words_tests.rs"]
mod tests;
