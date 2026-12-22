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
//! * [`block_read`] reads the words of one piece off the scan `djot_nesting` makes of
//!   it, and what of it is no word and is kept as what it is (see below).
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
//! * a comment or an attribute written over two lines shows nothing;
//! * a row of a table is its ruler, and shows nothing, only when every one of its
//!   cells is a ruler's (dashes, a colon or a dash at either end), by the parser's
//!   own test of each cell: `| : |` or `| -:- |` is a row of text.
//!
//! A leaf the document cannot be asked about (past what the inline pass can be given,
//! even with its lines joined as a load joins them) is kept as it is written, markup
//! and all: more than the document would show, and never less.
//!
//! # What of a refused block is kept as what it is
//!
//! Some of a block is no leaf, and a load refuses none of it on its own: the parser
//! reads it verbatim, or it holds no more than leaves and nests two deep. It is stored
//! as what it is, outside every container ([`BlockRead::written`]):
//!
//! * **a code block** as a code block, with its language and its lines as the parser
//!   hands them on: each keeps its spaces, but the fence's own indentation, as typed;
//! * **a raw block** (a fence whose language starts with `=`) as the same raw block,
//!   verbatim. No document shows it, so stored as paragraphs its lines would be shown
//!   where nothing was; dropped, characters the writer typed would be lost. Kept as a
//!   raw block, it is neither. (A decision: storing nothing of it would also follow
//!   the rule of the words, and would lose the writer's characters.)
//! * **a footnote definition** as a footnote definition of the same label, holding
//!   its words by the same rule and its code blocks as code blocks, so that a mark
//!   citing it in a block kept as written goes on finding it, and its words stay out
//!   of the text a reader is shown. Every one is kept, a label defined twice and one
//!   nothing cites among them. A footnote defined inside another stands after it, on
//!   its own;
//! * **a link definition** as a definition, after the block's words, with the
//!   attribute lines the parser gives it (those standing directly above it, until a
//!   line holds something else), so that a link or a picture of a block kept as
//!   written finds the address and the attributes it found. Definitions are written in
//!   the order they stand in, so a label defined twice resolves as before.
//!
//! When no block of a text is kept as written, the whole text is stored as one refused
//! block is, but for its link definitions: no link is left that one could serve.
//!
//! # Where a block attribute line goes
//!
//! One rule, the parser's own: the attribute lines standing are given to the first
//! element the next line opens (a blank line, or the end of a container, gives them to
//! nothing), and they are stored where they were given when that element is stored as
//! itself, and nowhere otherwise. A paragraph keeps them above the first paragraph
//! its words are stored as, a code block or a raw block above its fence, a footnote
//! above its marker. A quotation, a list, a div, a heading or a table is flattened, and
//! its attribute lines go with it: a footnote or a paragraph inside it never had them.
//! An attribute line that is a block of its own above a refused block is that block's,
//! by the same rule. A link definition has its own inheritance, the parser's first
//! pass, and keeps it (see [`block_read`]).
//!
//! So an id given to a flattened element names nothing once it is stored, as the
//! heading of a refused block is no heading: a link written with that id as its
//! address finds what else has the id, a heading of that text, or nothing.
//!
//! # What is kept that a document shows no text for
//!
//! A table's caption: a document shows none of it, but it is the writer's, and a
//! paragraph is the one place its words can go once the table is gone. More than a
//! document shows, never less.
//!
//! # What a refused block takes from the blocks kept as written
//!
//! A link or a picture found by a heading's text (`[Title][]`, `![lamp][Title]`) of a
//! block kept as written, when the heading stands in a refused block: the heading is
//! stored as its words and is no heading any more, so the link, the same bytes, finds
//! nothing. No definition could say where it led. Its words are kept, and so is the
//! heading's. A heading of the same text kept as written after it is then the first of
//! that text and takes the id the refused one had (`#Title` for `#Title-1`): a link
//! found by the text still finds it, one written with its old id as its address does
//! not, and one written with the refused heading's id as its address (a definition's,
//! say) now names it. The parser reserves a heading's automatic id even when an
//! attribute gives it another, so a refused heading with a given id frees that
//! automatic one too: an address written with it, which named nothing, names the
//! kept heading that takes it.

use std::ops::Range;

use text_document::TextDocument;

use crate::convert::{is_djot_whitespace, plain_text_to_djot_verbatim, trim_djot_whitespace};
use crate::djot_nesting::{DefinitionLine, Inline, InlineKind, Nesting, Opened};

/// The most containers a line is followed into. A line nested deeper is not read at
/// all: each later line of the block would cost a step per container, without end on a
/// text made for it. [`block_read`] gives such a block up.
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
    /// A code block: what follows its fence's marks, and its lines as the parser
    /// hands them on, which are text as they stand.
    Code { info: &'a str, lines: Vec<&'a str> },
}

/// A footnote definition of a block, as the scan found it.
struct NoteFound<'a> {
    label: &'a str,
    /// The attribute lines the parser gives it: see [`block_read`].
    attributes: Vec<&'a str>,
    /// What it holds, by index in what was found.
    holds: Vec<usize>,
}

/// Where a piece of a block stands outside every footnote, in order.
enum Slot {
    /// What was found, by index.
    Found(usize),
    /// A footnote definition, by its number.
    Note(usize),
}

/// One piece of a refused block as it is stored: see [`BlockRead::written`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Part {
    /// The attribute lines the parser gives the part after them, written directly
    /// above it: see [`block_read`].
    Attributes(Vec<String>),
    /// A line of words: one entry of the block's words.
    Line(String),
    /// A code block, or a raw block when `info` starts with `=`: what followed its
    /// fence's marks, and its lines as they were typed, indentation included.
    Code { info: String, lines: Vec<String> },
}

/// A piece of a refused block outside every footnote, or one of its footnotes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Piece {
    Part(Part),
    /// A footnote definition: the attribute lines the parser gives it, its label, and
    /// what it holds. A footnote defined inside another stands after it, on its own.
    Note {
        attributes: Vec<String>,
        label: String,
        body: Vec<Part>,
    },
}

/// What [`block_read`] finds in one block.
pub(crate) struct BlockRead {
    /// The block's words, which its pieces are made of: see [`block_words`]. Read
    /// apart from the pieces only by the tests, which hold them to what a document
    /// shows.
    #[cfg(test)]
    pub(crate) words: Vec<String>,
    /// The block's pieces in order, for storing them: see [`BlockRead::written`].
    pub(crate) pieces: Vec<Piece>,
    /// The block's link definitions, each as it is written outside every container:
    /// the attribute lines the parser gives it, `[label]: address`, and a line
    /// indented by a space for each line the address goes on over. They are no words,
    /// and a link or a picture of another block may be found by one.
    pub(crate) definitions: Vec<String>,
}

/// The words of `block`, one of [`top_blocks`]' pieces, in order: plain text, with
/// none of its Djot, as a document would show it (the module's rule). `None` when a
/// line of it nests deeper than the scan follows, so its words cannot be told from its
/// markers.
///
/// An entry is a line the document shows: a paragraph is one entry, its line breaks
/// spaces, unless it holds a hard break or code going on over a line break, which end
/// an entry each. A table's row is one entry and keeps its `|`. A line of a code block
/// or of a raw block that holds something is one entry, without the whitespace around
/// it. Lines that hold no words are left out: fences, attributes, a table's ruler, a
/// link's definition. A picture is no word either: the character a document stands
/// for one by is left out, so that it is never stored as a character of the text.
#[cfg(test)]
pub(crate) fn block_words(block: &str) -> Option<Vec<String>> {
    block_read(block, &[]).map(|read| read.words)
}

/// `block`, one of [`top_blocks`]' pieces, when it is nothing but an attribute line,
/// `{…}`, with no blank line after it: the line, without the whitespace around it.
/// Blank lines before it, which the first piece of a text holds, change nothing.
/// The parser gives it to the definitions the next block opens with, a refused one
/// among them, which [`block_read`] is told of.
pub(crate) fn attribute_line(block: &str) -> Option<&str> {
    let blank: usize = block
        .split_inclusive('\n')
        .take_while(|line| trimmed(line).is_empty())
        .map(str::len)
        .sum();
    let block = &block[blank..];
    let line = block.strip_suffix('\n').unwrap_or(block);
    if line.contains('\n') {
        return None;
    }
    let read = Nesting::default().read_line(block, MAX_SCAN_DEPTH);
    // Nothing but the attributes: a line that opens a footnote, a quotation or a list's
    // item before them is that element's first line.
    if read.opens.is_some() {
        return None;
    }
    Some(trimmed(&line[read.attributes?..]))
}

/// Whether `block`, one of [`top_blocks`]' pieces, ends inside a code block it leaves
/// open: an unclosed fence in a list's item, a footnote or a quotation, which their
/// end closes. A blank line after it, or a line at the margin, would be one more line
/// of that code; [`NOTE_END`] ends it and is nothing.
pub(crate) fn ends_in_open_code(block: &str) -> bool {
    let mut nesting = Nesting::default();
    let mut open = false;
    for line in block.split_inclusive('\n') {
        let read = nesting.read_line(line, MAX_SCAN_DEPTH);
        if read.depth > MAX_SCAN_DEPTH {
            return false;
        }
        open = read.fence.is_some() || read.raw.is_some();
    }
    open
}

/// Whether `cell`, a cell of a table row without the whitespace around it, is one of
/// a ruler's: dashes, with a colon or a dash at either end. The parser's own rule
/// (`jotdown`'s `parse_table`), by which a row is the table's ruler, and shows
/// nothing, only when every one of its cells is such a cell.
fn is_ruler_cell(cell: &str) -> bool {
    let cell = cell.as_bytes();
    match cell {
        [] => false,
        [one] => *one == b'-',
        [first, between @ .., last] => {
            matches!(first, b'-' | b':')
                && matches!(last, b'-' | b':')
                && between.iter().all(|&byte| byte == b'-')
                && (!between.is_empty() || *first == b'-' || *last == b'-')
        }
    }
}

/// The words of `block` (the module's rule), its pieces as they are stored and its link
/// definitions, from one scan. `above` is the attribute lines that stand directly
/// above the block, each a block of its own: see [`attribute_line`].
///
/// # Where an attribute line goes
///
/// One rule, the parser's: the attribute lines standing (one or several in a row) are
/// given to the first element the next line opens, a container or a leaf, whichever
/// the parser enters first (`jotdown`'s `Parser::block`, `block_attributes`). A blank
/// line after them, or the end of a container before anything opens, leaves them
/// given to nothing. They are stored where they were given when that element is
/// stored as itself, and nowhere otherwise:
///
/// * a paragraph: above the first paragraph its words are stored as;
/// * a code block or a raw block: above its fence;
/// * a footnote: above its marker;
/// * a quotation, a list or one of its items, a div, a heading, a table, a thematic
///   break: none of them is stored as itself, so the lines go with it. A footnote or
///   a paragraph inside it is not given them: the container took them.
///
/// A link's definition has its own rule, the parser's first pass (`attr_prev`): it
/// is given every attribute line standing from where it stands until a line holds
/// something else than what leaves them standing, through the opening of a container.
pub(crate) fn block_read(block: &str, above: &[&str]) -> Option<BlockRead> {
    let mut nesting = Nesting::default();
    let mut found: Vec<Found<'_>> = Vec::new();
    let mut notes: Vec<NoteFound<'_>> = Vec::new();
    let mut order: Vec<Slot> = Vec::new();
    let mut definitions: Vec<String> = Vec::new();
    // The kind of the leaf the lines being read go on, as the parser's inline pass
    // gathers them (`djot_inline::InlineWork::line`).
    let mut open: Option<InlineKind> = None;
    // Where in what was found that leaf stands, once a line of it has handed over
    // something: a heading whose first line holds no text has none yet, and the
    // leaf found last is then another's, in a footnote before it, say.
    let mut leaf: Option<usize> = None;
    // The attribute lines a definition opened by the line being read is given, by
    // the parser's own rule (`jotdown`'s `Parser::new`, which gathers them before it
    // reads anything else). An attribute line is one of them from where it stands
    // until a line holds something else than what leaves them standing: another
    // attribute line, a definition, a heading, the opening of a container. A blank
    // line, the text of any other block and the end of a container all end them.
    // A definition does not use them up: the next one under them has them too.
    let mut pending: Vec<&str> = above.to_vec();
    let mut above: Vec<&str> = above.to_vec();
    // The attribute lines given to what was found, by index.
    let mut given: std::collections::HashMap<usize, Vec<&str>> = Default::default();
    // The most whitespace taken off the front of each line of the code block being
    // read: its fence's own.
    let mut code_indent = 0;
    for line in block.split_inclusive('\n') {
        let read = nesting.read_line(line, MAX_SCAN_DEPTH);
        if read.depth > MAX_SCAN_DEPTH {
            return None;
        }
        let leaves_attributes = read.attributes.is_some()
            || read.definition.is_some()
            || read.div
            || read.heading.is_some()
            || matches!(
                read.inline,
                Inline::Continues {
                    kind: InlineKind::Heading,
                    ..
                }
            );
        // The parser's main pass: a container that ends gives the lines standing to
        // nothing; then the first element the line opens takes them; a line that
        // opens nothing and is no attribute line (a blank one) ends them.
        if read.closed {
            pending.clear();
        }
        let give: Option<(Opened, Vec<&str>)> = read
            .opens
            .map(|opened| (opened, std::mem::take(&mut pending)))
            .filter(|(_, lines)| !lines.is_empty());
        if read.opens.is_none() && read.attributes.is_none() {
            pending.clear();
        }
        if read.closed || !leaves_attributes {
            above.clear();
        }
        // The footnotes the line opens, whatever else it holds: an attribute line
        // after the marker among them.
        for (number, label) in nesting.notes_opened() {
            debug_assert_eq!(*number, notes.len());
            order.push(Slot::Note(notes.len()));
            notes.push(NoteFound {
                label: line.get(label.clone()).unwrap_or_default(),
                attributes: match &give {
                    Some((Opened::Note(note), lines)) if note == number => lines.clone(),
                    _ => Vec::new(),
                },
                holds: Vec::new(),
            });
        }
        if let Some(from) = read.attributes {
            let attributes = trimmed(line.get(from..).unwrap_or_default());
            above.push(attributes);
            pending.push(attributes);
            continue;
        }
        // What the line holds goes where the innermost footnote open around it is,
        // or outside every one.
        let place = |notes: &mut Vec<NoteFound<'_>>, order: &mut Vec<Slot>, at: usize| match read
            .note
            .and_then(|note| notes.get_mut(note))
        {
            Some(note) => note.holds.push(at),
            None => order.push(Slot::Found(at)),
        };
        match read.definition {
            Some(DefinitionLine::Opens { from }) => {
                let mut definition = String::new();
                for attributes in &above {
                    definition.push_str(attributes);
                    definition.push('\n');
                }
                definition.push_str(trimmed(line.get(from..).unwrap_or_default()));
                definitions.push(definition);
            }
            Some(DefinitionLine::GoesOn { from }) => {
                if let Some(definition) = definitions.last_mut() {
                    definition.push_str("\n ");
                    definition.push_str(trimmed(line.get(from..).unwrap_or_default()));
                }
            }
            None => {}
        }
        if let Some(fence) = read.fence {
            code_indent = fence.indent;
            if let Some((Opened::Fence, lines)) = &give {
                given.insert(found.len(), lines.clone());
            }
            place(&mut notes, &mut order, found.len());
            found.push(Found::Code {
                info: trimmed(line.get(fence.info..).unwrap_or_default()),
                lines: Vec::new(),
            });
        }
        match read.inline {
            Inline::Starts { kind, from } | Inline::Continues { kind, from } => {
                let goes_on = matches!(read.inline, Inline::Continues { .. }) && open == Some(kind);
                open = Some(kind);
                if !goes_on {
                    leaf = None;
                }
                let text = line.get(from..).unwrap_or_default();
                // The parser hands over every leaf's lines without their leading
                // whitespace but a caption's (`djot_inline::trims`), which a
                // paragraph outside every container loses all the same.
                let text = text.trim_start_matches(is_djot_whitespace);
                if kind == InlineKind::TableRow {
                    let row = trimmed(text);
                    let cells: Vec<&str> =
                        crate::djot_inline::row_cells(row.as_bytes(), 0..row.len())
                            .into_iter()
                            .map(|cell| &row[cell])
                            .collect();
                    let ruler = !cells.is_empty() && cells.iter().all(|cell| is_ruler_cell(cell));
                    if !row.is_empty() && !ruler {
                        place(&mut notes, &mut order, found.len());
                        found.push(Found::Row {
                            written: row,
                            cells,
                        });
                    }
                } else if trimmed(text).is_empty() {
                    // Nothing is handed over for a line left empty.
                } else if let Some(Found::Leaf(lines)) = leaf.and_then(|at| found.get_mut(at)) {
                    lines.push(text);
                } else {
                    leaf = Some(found.len());
                    if let (InlineKind::Paragraph, Some((Opened::Paragraph, lines))) = (kind, &give)
                    {
                        given.insert(found.len(), lines.clone());
                    }
                    place(&mut notes, &mut order, found.len());
                    found.push(Found::Leaf(vec![text]));
                }
            }
            Inline::None => {
                open = None;
                leaf = None;
                if let (Some(text), Some(Found::Code { lines, .. })) =
                    (read.raw.and_then(|from| line.get(from..)), found.last_mut())
                {
                    // The parser takes the fence's own indentation off each line, as
                    // far as the line has it, and hands the rest on as it is typed.
                    let text = text.strip_suffix('\n').unwrap_or(text);
                    let indent = text
                        .bytes()
                        .take(code_indent)
                        .take_while(u8::is_ascii_whitespace)
                        .count();
                    lines.push(&text[indent..]);
                }
            }
        }
    }
    let shown = shown(block, &found);
    let mut shown = shown.iter().map(Option::as_deref);
    let entry = |line: &str| Some(trimmed(line).to_string()).filter(|line| !line.is_empty());
    let mut words = Vec::new();
    // What each piece found is stored as.
    let mut stored: Vec<Vec<Part>> = Vec::with_capacity(found.len());
    for (at, piece) in found.iter().enumerate() {
        let from = words.len();
        match piece {
            Found::Leaf(lines) => match shown.next().flatten() {
                // A line the document shows is an entry: it breaks one at a hard
                // break and at a break inside code.
                Some(text) => words.extend(text.split(['\n', LINE_SEPARATOR]).filter_map(entry)),
                None => words.extend(lines.iter().filter_map(|line| entry(line))),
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
            Found::Code { lines, .. } => words.extend(lines.iter().filter_map(|line| entry(line))),
        }
        stored.push(match piece {
            // A code block holding nothing is no piece: there is nothing of the
            // writer's in it.
            Found::Code { info, lines } if words.len() > from => vec![Part::Code {
                info: (*info).to_string(),
                lines: lines.iter().map(|line| (*line).to_string()).collect(),
            }],
            _ => words[from..].iter().cloned().map(Part::Line).collect(),
        });
        // The lines given to it stand above it, if it is stored at all.
        if let (Some(lines), Some(parts)) = (given.remove(&at), stored.last_mut())
            && !parts.is_empty()
        {
            let lines = lines.iter().map(|line| (*line).to_string()).collect();
            parts.insert(0, Part::Attributes(lines));
        }
    }
    let mut pieces = Vec::new();
    for slot in order {
        match slot {
            Slot::Found(at) => pieces.extend(stored[at].drain(..).map(Piece::Part)),
            Slot::Note(number) => {
                let note = &notes[number];
                pieces.push(Piece::Note {
                    attributes: note
                        .attributes
                        .iter()
                        .map(|line| line.to_string())
                        .collect(),
                    label: note.label.to_string(),
                    body: note
                        .holds
                        .iter()
                        .flat_map(|&at| std::mem::take(&mut stored[at]))
                        .collect(),
                });
            }
        }
    }
    Some(BlockRead {
        #[cfg(test)]
        words,
        pieces,
        definitions,
    })
}

/// A code block of `lines` after a fence of backticks and `info`, each line of it,
/// fences included, after `pad`. The fence is longer than any run of backticks the
/// lines hold, so none of them closes it.
fn fenced(info: &str, lines: &[String], pad: &str) -> String {
    let mut longest = 0;
    for line in lines {
        let mut run = 0;
        for byte in line.bytes() {
            run = if byte == b'`' { run + 1 } else { 0 };
            longest = longest.max(run);
        }
    }
    let fence = "`".repeat((longest + 1).max(3));
    let mut text = format!("{pad}{fence}");
    if !info.is_empty() {
        text.push(' ');
        text.push_str(info);
    }
    text.push('\n');
    for line in lines {
        if !line.is_empty() {
            text.push_str(pad);
            text.push_str(line);
        }
        text.push('\n');
    }
    text.push_str(pad);
    text.push_str(&fence);
    text
}

impl Piece {
    /// Append this piece to `out` as it is stored outside every container, a blank
    /// line after it: see [`BlockRead::written`].
    fn write(&self, out: &mut String) {
        match self {
            // Directly above what comes next, which they are given to.
            Piece::Part(Part::Attributes(lines)) => {
                for line in lines {
                    out.push_str(line);
                    out.push('\n');
                }
                return;
            }
            Piece::Part(Part::Line(line)) => out.push_str(&plain_text_to_djot_verbatim(line)),
            Piece::Part(Part::Code { info, lines }) => out.push_str(&fenced(info, lines, "")),
            Piece::Note {
                attributes,
                label,
                body,
            } => {
                for line in attributes {
                    out.push_str(line);
                    out.push('\n');
                }
                let marker = format!("[^{label}]:");
                out.push_str(&marker);
                // What a footnote takes off the front of each line it holds after its
                // first is its marker's width of whitespace, so that much in front of
                // each leaves a code block's own indentation as it was typed.
                let pad = " ".repeat(marker.len());
                for (at, part) in body.iter().enumerate() {
                    match part {
                        Part::Attributes(lines) => {
                            for (number, line) in lines.iter().enumerate() {
                                out.push_str(if at == 0 && number == 0 { " " } else { &pad });
                                out.push_str(line);
                                out.push('\n');
                            }
                            // Directly above what comes next.
                            continue;
                        }
                        Part::Line(line) => {
                            out.push_str(if at == 0 { " " } else { &pad });
                            out.push_str(&plain_text_to_djot_verbatim(line));
                        }
                        Part::Code { info, lines } => {
                            // A fence on the marker's own line would be indented by
                            // what stands between the two, and take that off its lines.
                            if at == 0 {
                                out.push('\n');
                            }

                            out.push_str(&fenced(info, lines, &pad));
                        }
                    }
                    if at + 1 < body.len() {
                        out.push_str("\n\n");
                    }
                }
            }
        }
        out.push_str("\n\n");
    }
}

/// A line that ends a footnote definition written before it, or code a kept block
/// leaves open, and is nothing itself: a comment, as an attribute line holds one,
/// given to nothing. See [`BlockRead::ends_in_a_note`] and [`ends_in_open_code`].
pub(crate) const NOTE_END: &str = "{% %}\n\n";

impl BlockRead {
    /// The block as it is stored when a load refuses it, each piece with a blank line
    /// after it:
    ///
    /// * each line of its words as a plain paragraph;
    /// * a code block as a code block and a raw block as a raw block, outside every
    ///   container, with the lines typed in it: a paragraph keeps no indentation, and
    ///   what is written for another format is no text of this one;
    /// * a footnote definition as a footnote definition of the same label, holding
    ///   its words by the same rule, so that the marks that cite it go on finding
    ///   it, and so that its words do not join the text a reader is shown;
    /// * then its link definitions, as definitions still, for the links and the
    ///   pictures of the blocks kept as written.
    ///
    /// A load refuses none of these for what it holds: a code block's lines and a
    /// definition's address are no inline text to it, and a footnote of paragraphs
    /// nests two deep.
    pub(crate) fn written(&self) -> String {
        let mut out = self.pieces_written();
        for definition in &self.definitions {
            out.push_str(definition);
            out.push_str("\n\n");
        }
        out
    }

    /// [`BlockRead::written`] but for the link definitions: the block as it is stored
    /// when no block of the text is kept as written, so that no link is left that a
    /// definition could give an address.
    pub(crate) fn pieces_written(&self) -> String {
        let mut out = String::new();
        for piece in &self.pieces {
            piece.write(&mut out);
        }
        out
    }

    /// Whether what [`BlockRead::written`] gives ends in a footnote definition. A
    /// footnote goes on through a blank line to any line indented after it, so a
    /// block kept as written whose first line is indented would be read into it:
    /// [`NOTE_END`] between the two keeps them apart.
    pub(crate) fn ends_in_a_note(&self) -> bool {
        self.definitions.is_empty() && matches!(self.pieces.last(), Some(Piece::Note { .. }))
    }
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
            Found::Code { .. } => {}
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
