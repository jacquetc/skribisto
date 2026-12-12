// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Prose as a list of blocks, and back, without losing a byte.
//!
//! `Content.data` holds Djot. A caller that works on paragraphs and styled runs is not
//! handed Djot, and is never asked to rewrite what it has no word for. This module reads
//! a Djot string as a short vocabulary:
//!
//! * a **paragraph** or a **heading** (levels 1 to 6), each a list of runs;
//! * a **run**: text with six character styles (bold, italic, underline, strikethrough,
//!   superscript, subscript), or an **atom**, an inline piece kept as its exact Djot
//!   (a link, a picture, a footnote reference, a code span, a highlight, a span with
//!   attributes, a symbol...);
//! * a **locked** block: anything else, kept as its exact Djot (a list, a table, a block
//!   quote, a code block, a scene break, a block with attributes such as an alignment, a
//!   div, a footnote or link definition, a thematic break).
//!
//! and writes such a list back as Djot ([`write_blocks`]).
//!
//! # Exact where it matters
//!
//! What the vocabulary represents, it represents exactly: a paragraph read here and
//! written back alone means what it meant (the test suite proves this over every bundled
//! example and every help page). What it cannot represent is never approximated: the
//! whole inline piece or the whole block is kept as its source, byte for byte.
//!
//! An inline piece is taken whole from its outermost container: `*a bold [link](u)*` is
//! one atom, not a bold run beside a link that would lose its bold when written back.
//!
//! # Unchanged blocks keep their bytes
//!
//! [`write_blocks`] is given the Djot the row holds now as well as the new blocks. Every
//! block it finds unchanged (by a longest common subsequence over the two lists) is
//! written as the exact source it was read from, with the exact blank lines that stood
//! between it and an unchanged neighbour. So the blocks read from a row, handed back
//! unchanged, give the row's own Djot byte for byte, and an edit to one paragraph
//! rewrites that paragraph only. `text-document`'s writer writes the whole document on
//! an editor's first edit; storing less churn than that is the point of keeping the
//! sources.
//!
//! # The canonical form
//!
//! [`canonical`] is what [`read_blocks`] returns and what [`write_blocks`] compares in:
//! adjacent text runs with the same style merged, empty text runs dropped, a run made only
//! of ASCII whitespace unstyled (the editor drops a style on spaces alone the first time
//! it writes the paragraph back, `push_djot_run` documents why), subscript cleared where
//! superscript is set (a character cannot be both; the reader never produces such a run,
//! it keeps the piece as an atom), and a paragraph's text trimmed of the ASCII whitespace
//! Djot drops at its edges. A line break inside a paragraph is `U+2028` inside a text run;
//! a run never holds `\n` (a caller's `\n` or `\r` is read as the space Djot would read
//! it as). A line break carries no style: a styled run is cut at it, the break itself in
//! a plain run, since Djot closes every mark before a break and opens it again after.
//!
//! Blocks sent in another form are stored in this one, and [`WrittenBlocks::differs`]
//! says so like any other difference: a caller never mirrors these rules to learn that
//! the row reads back as other blocks than its own.
//!
//! # A line break is stored as Djot's own
//!
//! Written afresh, a line break is `\` at the end of the line, what Djot calls a hard
//! break and what the editor stores for Shift+Enter, so the file reads the same
//! to any Djot reader and to a diff. The line after it is guarded so that it opens no
//! list, heading or quotation. A row may hold the raw `U+2028` character instead (this
//! writer stored it that way once); both read as the same break, and a block left
//! untouched keeps whichever bytes it has.
//!
//! # Adjacent lists Djot reads as one
//!
//! Two lists of one kind are two blocks only while something stands between them. Once a
//! writer deletes the paragraph that kept them apart, Djot reads their items as one list,
//! and so does a load, the editor and every export. The same goes for two
//! description lists. That edit is stored: the lists are written in the caller's order
//! with every byte of every source and one blank line between them, and they read back
//! as one locked block whose source is exactly that. [`WrittenBlocks::joined`] counts the
//! lists that went into a neighbour this way, so a caller holding the blocks it sent
//! knows to read the row again.
//!
//! The one blank line is what makes the stored text settle in one write: a caller that
//! did not read the row again and sends its lists once more writes the same bytes, so
//! nothing is written the second time, whatever blank lines stood around the block it
//! deleted.
//!
//! Nothing else is joined. A paragraph or a heading that would not read back as itself
//! is refused, and so is a block moved after one left open (a div or a code block with
//! no closing fence): it would be stored inside that block, as its code or its content,
//! which is another text than the one sent.
//!
//! # A paragraph that is a scene-break mark
//!
//! A writer makes a scene break by typing its mark alone in a paragraph: `* * *`, `***`,
//! `#`, `⁂` and the others of `skribisto_model::scene_break`. A row holding such a
//! paragraph reads it as a locked block, since a break is not text to restyle. So a
//! paragraph sent with nothing but a mark in it is stored as the text typed, the way the
//! editor stores it, and reads back as that locked block.
//! [`WrittenBlocks::breaks`] counts them, and [`WrittenBlocks::differs`] is the one
//! answer a caller needs: the row's blocks are not, one for one, the blocks it sent.
//!
//! # Typed text is stored in NFC
//!
//! The text of a run is what a writer typed, and is stored in the one form typed text is
//! stored in (`skribisto_model::text_form`): a paragraph or a heading written afresh has
//! the text of its runs in NFC, whatever form it was sent in.
//! [`WrittenBlocks::normalised`] counts the blocks stored in another form than they were
//! sent in, and [`WrittenBlocks::differs`] says so with the rest: the caller's text is
//! not, character for character, the row's.
//!
//! What is not typed here keeps its bytes. An atom and a locked block are Djot source
//! the caller was handed and hands back: it cannot edit inside them, so no typed text
//! enters the row through them, and they may hold what another spelling would change the
//! meaning of (code, raw markup, a link's address). And a block the row already holds
//! exactly as sent is an unchanged block, kept as its bytes like any other: a row stored
//! before this rule is not rewritten because another paragraph of it was edited.
//!
//! # What this module never does
//!
//! It never parses a text [`crate::djot_depth`] refuses: the parser recurses without a
//! limit and a stack overflow aborts the process. [`read_blocks`] refuses such a text, and
//! [`write_blocks`] refuses to produce one.

use std::ops::Range;

use jotdown::{Container, Event};

use crate::convert::{DjotEscaping, DjotInlineStyle, push_djot_run_with};

/// The hard line break inside a paragraph, as a text run holds it.
pub const LINE_SEPARATOR: char = '\u{2028}';

/// How long a [`ProseBlock::Locked`] summary may be, in characters, before it is cut.
pub const SUMMARY_CHARS: usize = 80;

/// One run of a paragraph or a heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProseRun {
    /// Text with its character styles. Never holds `\n`; a hard line break is
    /// [`LINE_SEPARATOR`].
    Text {
        text: String,
        style: DjotInlineStyle,
    },
    /// An inline piece the run vocabulary cannot represent, kept as its exact Djot.
    Atom {
        /// The exact Djot of the piece, written back byte for byte.
        source: String,
        /// The text it shows (a link's words, a picture's description), or its source
        /// when it shows none (a footnote reference, a symbol).
        display: String,
    },
}

/// One block of prose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProseBlock {
    Paragraph(Vec<ProseRun>),
    /// A heading of level 1 to 6.
    Heading {
        level: u8,
        runs: Vec<ProseRun>,
    },
    /// A block the vocabulary cannot represent, kept as its exact Djot.
    Locked {
        /// The exact Djot of the block, written back byte for byte.
        source: String,
        /// A short plain-text preview: the block's text, or its source when it has none
        /// (a thematic break), on one line, cut at [`SUMMARY_CHARS`].
        summary: String,
    },
}

/// Why prose could not be read or written as blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProseError {
    /// The Djot is refused by [`crate::djot_depth`], as a load refuses it.
    Refused(crate::djot_depth::DjotRefusal),
    /// A block written from the caller's blocks does not read back as that block. The
    /// index is the block's position in the caller's list. The reason never quotes the
    /// block's text.
    NotWritable { block: usize, reason: String },
}

impl std::fmt::Display for ProseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProseError::Refused(refusal) => refusal.fmt(f),
            ProseError::NotWritable { block, reason } => {
                write!(f, "block {block} cannot be stored as given: {reason}")
            }
        }
    }
}

impl std::error::Error for ProseError {}

/// A block as read, with the bytes of the Djot it was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SourcedBlock {
    block: ProseBlock,
    /// The block's own bytes: from its first marker to its last character, its trailing
    /// blank lines left out.
    range: Range<usize>,
}

/// Read `djot` as blocks, in the canonical form. Blank Djot is no blocks.
pub fn read_blocks(djot: &str) -> Result<Vec<ProseBlock>, ProseError> {
    Ok(read_sourced(djot)?.into_iter().map(|b| b.block).collect())
}

/// What [`write_blocks_reporting`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenBlocks {
    /// The Djot to store.
    pub djot: String,
    /// How many of the caller's lists read back as part of the list before them (see the
    /// module note on adjacent lists). Zero when the Djot reads back as the caller's
    /// blocks one for one; otherwise the caller's list is longer than the row's by this
    /// many, and [`read_blocks`] on [`Self::djot`] gives the row's.
    pub joined: usize,
    /// How many of the caller's paragraphs are scene-break marks, and read back as the
    /// locked block a break is (see the module note on scene-break marks).
    pub breaks: usize,
    /// How many of the caller's paragraphs and headings are stored in another form than
    /// they were sent in: their text in NFC (see the module note on typed text). The
    /// row's text then has fewer characters than the caller's, and every offset the
    /// caller counted in its own text is to be counted again in the row's.
    pub normalised: usize,
    /// Whether the blocks the row reads back as ([`read_blocks`] on [`Self::djot`]) are
    /// not equal to the blocks sent, for any reason, the three counted above included.
    /// Besides those, the canonical form alone does it (see the module note): the
    /// whitespace Djot drops at a paragraph's or a heading's edges, a paragraph with no
    /// text, a styled run of spaces, runs of one style sent apart, subscript beside
    /// superscript. So does an atom's display or a locked block's summary sent other
    /// than its source gives.
    pub reshaped: bool,
}

impl WrittenBlocks {
    /// Whether what the row holds is not what the caller sent, block for block and
    /// character for character, with no exception: [`read_blocks`] on [`Self::djot`] is
    /// not equal to the blocks sent. Lists were joined, a paragraph is stored as the
    /// scene break it spells, typed text is stored in NFC where it was sent in another
    /// form, or the canonical form changed a block (a trailing space dropped, an empty
    /// paragraph left out). Every word the caller sent is in the row; a caller that goes
    /// on editing reads the row's blocks first. A caller never needs [`canonical`] to
    /// tell: `false` means the row reads back as the very blocks sent.
    pub fn differs(&self) -> bool {
        self.joined > 0 || self.breaks > 0 || self.normalised > 0 || self.reshaped
    }
}

/// `blocks` as Djot, keeping every unchanged block of `stored` (the Djot the row holds
/// now) as the bytes it was read from.
///
/// The result reads back as `canonical(blocks)`, adjacent lists that Djot reads as one
/// joined (see the module note): every block written from the caller's runs is
/// proved alone first (written again with every punctuation mark escaped when the first
/// writing does not read back), and the whole is proved once assembled. It is within what
/// a load accepts ([`crate::djot_depth::check`]); a paragraph a load would join is not
/// something this writer produces.
pub fn write_blocks(stored: &str, blocks: &[ProseBlock]) -> Result<String, ProseError> {
    write_blocks_reporting(stored, blocks).map(|written| written.djot)
}

/// [`write_blocks`], also saying how many blocks were joined to a neighbour.
pub fn write_blocks_reporting(
    stored: &str,
    blocks: &[ProseBlock],
) -> Result<WrittenBlocks, ProseError> {
    let (wanted, normalised) = typed_in_nfc(stored, canonical(blocks));
    let stamped = |mut written: WrittenBlocks| {
        written.normalised = normalised;
        written
    };
    let first = write_once(stored, &wanted, blocks)?;
    if first.joined == 0 && first.breaks == 0 {
        return Ok(stamped(first));
    }
    // Lists were joined, so the row no longer reads as the blocks sent, and the same
    // blocks sent again are written against other stored blocks: the joined lists
    // afresh, where this write kept the blank lines the row had around them. Written
    // once more against its own result, the text is the one that second sending
    // gives, so that sending changes nothing.
    let mut settled = first;
    for _ in 0..3 {
        let again = write_once(&settled.djot, &wanted, blocks)?;
        if again.djot == settled.djot {
            break;
        }
        settled = again;
    }
    Ok(stamped(settled))
}

/// `blocks` as a write stores them when it writes each afresh, holding none of them
/// already: in the canonical form, their typed text composed, in the order the writer
/// does both. What a caller that proves a text by reading it back compares a block
/// written afresh with.
pub fn as_written_afresh(blocks: &[ProseBlock]) -> Vec<ProseBlock> {
    typed_in_nfc("", canonical(blocks)).0
}

/// `wanted`, canonical blocks, with the typed text of each in NFC, and how many of them
/// that changed.
///
/// A block of the row handed back as it is held is left as sent: it is an unchanged
/// block, to be kept as its bytes, and is told from an edited one, by the matching
/// the writing keeps bytes by, before anything is normalised.
fn typed_in_nfc(stored: &str, wanted: Vec<ProseBlock>) -> (Vec<ProseBlock>, usize) {
    use skribisto_model::text_form::{into_composed as into_nfc, is_composed as is_nfc};
    let in_nfc = |runs: &[ProseRun]| {
        runs.iter().all(|run| match run {
            ProseRun::Text { text, .. } => is_nfc(text),
            ProseRun::Atom { .. } => true,
        })
    };
    let typed = |block: &ProseBlock| match block {
        ProseBlock::Paragraph(runs) | ProseBlock::Heading { runs, .. } => !in_nfc(runs),
        ProseBlock::Locked { .. } => false,
    };
    if !wanted.iter().any(typed) {
        return (wanted, 0);
    }
    // Which of the blocks are the row's own, unchanged: by the matching the writing
    // itself keeps bytes by. A new paragraph that says what a held one says is typed
    // text like any other.
    let kept = match_blocks(&read_sourced(stored).unwrap_or_default(), &wanted);
    let composed = |runs: Vec<ProseRun>| -> Vec<ProseRun> {
        runs.into_iter()
            .map(|run| match run {
                ProseRun::Text { text, style } => ProseRun::Text {
                    text: into_nfc(text),
                    style,
                },
                atom => atom,
            })
            .collect()
    };
    let mut normalised = 0;
    let wanted: Vec<ProseBlock> = wanted
        .into_iter()
        .zip(kept)
        .map(|(block, kept)| {
            if !typed(&block) || kept.is_some() {
                return block;
            }
            normalised += 1;
            match block {
                ProseBlock::Paragraph(runs) => ProseBlock::Paragraph(composed(runs)),
                ProseBlock::Heading { level, runs } => ProseBlock::Heading {
                    level,
                    runs: composed(runs),
                },
                locked => locked,
            }
        })
        .collect();
    // A change of form can bring two runs to the same canonical run.
    (canonical(&wanted), normalised)
}

/// One writing of `wanted`, canonical blocks, over `stored`, for the caller's `sent`
/// blocks: whether the text reads back as `sent` is told from the reading that proves
/// it, which is made anyway.
fn write_once(
    stored: &str,
    wanted: &[ProseBlock],
    sent: &[ProseBlock],
) -> Result<WrittenBlocks, ProseError> {
    // The row as it is: unreadable stored prose is not something to keep bytes from, and
    // nothing of it is reused then.
    let original = read_sourced(stored).unwrap_or_default();
    let matched = match_blocks(&original, wanted);

    let mut out = String::new();
    let mut previous: Option<usize> = None;
    for (i, block) in wanted.iter().enumerate() {
        let piece = match matched[i] {
            Some(k) => {
                match previous {
                    Some(p) if p + 1 == k => {
                        out.push_str(&stored[original[p].range.end..original[k].range.start])
                    }
                    None if i == 0 && k == 0 => out.push_str(&stored[..original[0].range.start]),
                    // Two locked blocks brought together may read as one list, and
                    // that text has one form, whatever stood between them.
                    _ if !out.is_empty() && follows_locked(wanted, i) => out.push_str("\n\n"),
                    _ if !out.is_empty() => out.push_str(gap_before(stored, &original, k)),
                    _ => {}
                }
                stored[original[k].range.clone()].to_string()
            }
            None => {
                if !out.is_empty() {
                    out.push_str("\n\n");
                }
                write_block(block, i)?
            }
        };
        out.push_str(&piece);
        previous = matched[i];
    }
    // The row's trailing blank lines, when its last block is still last.
    if let (Some(last), Some(k)) = (original.last(), matched.last().copied().flatten())
        && k + 1 == original.len()
    {
        out.push_str(&stored[last.range.end..]);
    }

    crate::djot_depth::check(&out).map_err(ProseError::Refused)?;
    let reread = read_blocks(&out)?;
    match joined_blocks(wanted, &reread) {
        Ok((joined, breaks)) => Ok(WrittenBlocks {
            reshaped: reread != sent,
            djot: out,
            joined,
            breaks,
            normalised: 0,
        }),
        Err(block) => Err(ProseError::NotWritable {
            block,
            reason: format!(
                "the blocks from it on read back as {} blocks rather than {}, and not as \
                 lists of one kind joined with every byte kept",
                reread.len(),
                wanted.len()
            ),
        }),
    }
}

/// How many blocks of `wanted` read back, in `reread`, as part of the list before them,
/// and how many paragraphs as the scene break they spell ([`break_source`]); `Err` with
/// the index of the first block of `wanted` that reads back as anything else.
///
/// A block reads back as itself ([`same_block`]), or two or more adjacent lists read back
/// as one list whose source is their sources, byte for byte and in order, with nothing
/// but ASCII whitespace between them. Every byte the caller sent is then in the row, in
/// the caller's order, and only where one list ends and the next starts has changed.
///
/// Lists and nothing else: a block left open (a div, a code block with no closing fence)
/// reads back with the blocks after it inside it too, byte for byte, and they are then
/// its content or its code, not the blocks the caller sent.
fn joined_blocks(wanted: &[ProseBlock], reread: &[ProseBlock]) -> Result<(usize, usize), usize> {
    let blank = |c: char| c.is_ascii_whitespace();
    let mut joined = 0;
    let mut breaks = 0;
    let mut i = 0;
    for read in reread {
        let Some(block) = wanted.get(i) else {
            return Err(i);
        };
        if same_block(block, read) {
            i += 1;
            continue;
        }
        let ProseBlock::Locked { source: whole, .. } = read else {
            return Err(i);
        };
        if break_source(block).as_deref() == Some(whole.as_str()) {
            breaks += 1;
            i += 1;
            continue;
        }
        let first = i;
        if !is_one_list(whole) {
            return Err(first);
        }
        let mut rest = whole.as_str();
        while !rest.is_empty() {
            let Some(ProseBlock::Locked { source, .. }) = wanted.get(i) else {
                return Err(first);
            };
            let Some(after) = rest.strip_prefix(source.as_str()) else {
                return Err(first);
            };
            if !is_one_list(source) {
                return Err(first);
            }
            rest = after.trim_start_matches(blank);
            // Something of the next list must be left of what followed this one, or
            // the bytes matched ran from one source into the next.
            if rest.len() == after.len() && !rest.is_empty() {
                return Err(first);
            }
            i += 1;
        }
        if i - first < 2 {
            return Err(first);
        }
        joined += i - first - 1;
    }
    if i == wanted.len() {
        Ok((joined, breaks))
    } else {
        Err(i)
    }
}

/// The Djot a paragraph that is a scene-break mark is stored as, or `None` for any
/// other block: the paragraph's own text as this writer writes text, when a row
/// holding exactly that reads it as a break.
fn break_source(block: &ProseBlock) -> Option<String> {
    let ProseBlock::Paragraph(runs) = block else {
        return None;
    };
    // A mark is plain text: with a style or an atom in it, it is a paragraph that
    // happens to show asterisks.
    let plain = runs.iter().all(
        |run| matches!(run, ProseRun::Text { style, .. } if *style == DjotInlineStyle::default()),
    );
    if !plain {
        return None;
    }
    [DjotEscaping::Needed, DjotEscaping::EveryMark]
        .into_iter()
        .map(|escaping| crate::convert::guard_djot_line_start(&write_runs(runs, escaping)))
        .find(|djot| {
            skribisto_model::scene_break::tier_of_djot_block(djot).is_some()
                && crate::djot_depth::check(djot).is_ok()
                && matches!(
                    read_blocks(djot).as_deref(),
                    Ok([ProseBlock::Locked { source, .. }]) if source == djot
                )
        })
}

/// Whether `source` is one list or one description list, whole: what a locked block
/// must be to be joined to a neighbour.
fn is_one_list(source: &str) -> bool {
    if crate::djot_depth::check(source).is_err() {
        return false;
    }
    let mut depth = 0usize;
    let mut lists = 0usize;
    for event in jotdown::Parser::new(source) {
        match event {
            Event::Start(Container::Document | Container::Section { .. }, _)
            | Event::End(Container::Document | Container::Section { .. }) => {}
            Event::Blankline if depth == 0 => {}
            Event::Start(Container::List { .. } | Container::DescriptionList, _) if depth == 0 => {
                lists += 1;
                depth = 1;
            }
            // Anything else outside every container is another block.
            _ if depth == 0 => return false,
            Event::Start(..) => depth += 1,
            Event::End(..) => depth -= 1,
            _ => {}
        }
    }
    lists == 1
}

/// `blocks` in the canonical form described in the module note. Paragraphs left with no
/// text are dropped: Djot has no empty paragraph.
pub fn canonical(blocks: &[ProseBlock]) -> Vec<ProseBlock> {
    let mut out = Vec::with_capacity(blocks.len());
    for block in blocks {
        match block {
            ProseBlock::Paragraph(runs) => {
                let runs = canonical_runs(runs);
                if !runs.is_empty() {
                    out.push(ProseBlock::Paragraph(runs));
                }
            }
            ProseBlock::Heading { level, runs } => out.push(ProseBlock::Heading {
                level: (*level).clamp(1, 6),
                runs: canonical_runs(runs),
            }),
            // A locked block of nothing but whitespace writes nothing: Djot has no blank
            // block to keep.
            ProseBlock::Locked { source, .. }
                if crate::convert::trim_djot_whitespace(source).is_empty() => {}
            ProseBlock::Locked { .. } => out.push(block.clone()),
        }
    }
    out
}

/// Whether two blocks are the same prose: equal, except that a locked block and an atom
/// are compared by their source alone. Their summary and display are read off the source,
/// so a caller that handed them back changed (or cut differently) has not changed the
/// prose.
pub fn same_block(a: &ProseBlock, b: &ProseBlock) -> bool {
    match (a, b) {
        (ProseBlock::Paragraph(x), ProseBlock::Paragraph(y)) => same_runs(x, y),
        (
            ProseBlock::Heading { level: la, runs: x },
            ProseBlock::Heading { level: lb, runs: y },
        ) => la == lb && same_runs(x, y),
        (ProseBlock::Locked { source: x, .. }, ProseBlock::Locked { source: y, .. }) => x == y,
        _ => false,
    }
}

fn same_runs(a: &[ProseRun], b: &[ProseRun]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|pair| match pair {
            (ProseRun::Atom { source: x, .. }, ProseRun::Atom { source: y, .. }) => x == y,
            (x, y) => x == y,
        })
}

/// The plain text a paragraph's or heading's runs show: text as it is, an atom as its
/// display.
pub fn runs_text(runs: &[ProseRun]) -> String {
    let mut out = String::new();
    for run in runs {
        match run {
            ProseRun::Text { text, .. } => out.push_str(text),
            ProseRun::Atom { display, .. } => out.push_str(display),
        }
    }
    out
}

// ── Canonical runs ──────────────────────────────────────────────────────────────

fn canonical_style(style: DjotInlineStyle, text: &str) -> DjotInlineStyle {
    if text.chars().all(|c| c.is_ascii_whitespace()) {
        return DjotInlineStyle::default();
    }
    DjotInlineStyle {
        subscript: style.subscript && !style.superscript,
        ..style
    }
}

fn canonical_runs(runs: &[ProseRun]) -> Vec<ProseRun> {
    // Line breaks a caller left in become the space Djot reads them as.
    let cleaned: Vec<ProseRun> = runs
        .iter()
        .map(|run| match run {
            ProseRun::Text { text, style } => ProseRun::Text {
                text: text.replace("\r\n", " ").replace(['\n', '\r'], " "),
                style: *style,
            },
            atom => atom.clone(),
        })
        .collect();
    // A line break carries no style: Djot closes every mark before it and opens it again
    // after, so a styled run holding one is that run on either side of a plain break.
    let mut cut: Vec<ProseRun> = Vec::with_capacity(cleaned.len());
    for run in cleaned {
        match run {
            ProseRun::Text { text, style }
                if style != DjotInlineStyle::default() && text.contains(LINE_SEPARATOR) =>
            {
                for (n, piece) in text.split(LINE_SEPARATOR).enumerate() {
                    if n > 0 {
                        cut.push(ProseRun::Text {
                            text: LINE_SEPARATOR.to_string(),
                            style: DjotInlineStyle::default(),
                        });
                    }
                    if !piece.is_empty() {
                        cut.push(ProseRun::Text {
                            text: piece.to_string(),
                            style,
                        });
                    }
                }
            }
            other => cut.push(other),
        }
    }
    let trimmed = trim_edges(cut);
    // Merged as given first: a bold space between two bold words is part of one bold
    // run, not a run of spaces on its own. Then a run that is still only spaces loses its
    // style, and the runs that now agree are merged again.
    let merged = merge(trimmed);
    let mut settled = Vec::with_capacity(merged.len());
    for run in merged {
        match run {
            ProseRun::Text { text, style } => {
                let style = canonical_style(style, &text);
                if style == DjotInlineStyle::default() {
                    settled.push(ProseRun::Text { text, style });
                    continue;
                }
                // A styled run opens and closes on a character, never on a space: the
                // writer puts edge spaces outside the delimiters (`push_djot_run`), so a
                // styled space at a run's edge is a plain one.
                let core = text.trim_matches(|c: char| c.is_ascii_whitespace());
                let lead = &text[..text.len()
                    - text
                        .trim_start_matches(|c: char| c.is_ascii_whitespace())
                        .len()];
                let trail = &text[lead.len() + core.len()..];
                for (piece, style) in [
                    (lead, DjotInlineStyle::default()),
                    (core, style),
                    (trail, DjotInlineStyle::default()),
                ] {
                    settled.push(ProseRun::Text {
                        text: piece.to_string(),
                        style,
                    });
                }
            }
            atom => settled.push(atom),
        }
    }
    merge(settled)
}

/// Adjacent text runs of one style as one run, empty text runs dropped.
fn merge(runs: Vec<ProseRun>) -> Vec<ProseRun> {
    let mut merged: Vec<ProseRun> = Vec::with_capacity(runs.len());
    for run in runs {
        match run {
            ProseRun::Text { text, style } => {
                if text.is_empty() {
                    continue;
                }
                match merged.last_mut() {
                    Some(ProseRun::Text {
                        text: last,
                        style: last_style,
                    }) if *last_style == style => last.push_str(&text),
                    _ => merged.push(ProseRun::Text { text, style }),
                }
            }
            atom => merged.push(atom),
        }
    }
    merged
}

/// The runs without the ASCII whitespace at the paragraph's two edges, which Djot drops.
fn trim_edges(mut runs: Vec<ProseRun>) -> Vec<ProseRun> {
    while let Some(ProseRun::Text { text, .. }) = runs.first_mut() {
        let kept = text.trim_start_matches(|c: char| c.is_ascii_whitespace());
        if kept.is_empty() {
            runs.remove(0);
        } else {
            *text = kept.to_string();
            break;
        }
    }
    while let Some(ProseRun::Text { text, .. }) = runs.last_mut() {
        let kept = text.trim_end_matches(|c: char| c.is_ascii_whitespace());
        if kept.is_empty() {
            runs.pop();
        } else {
            *text = kept.to_string();
            break;
        }
    }
    runs
}

// ── Reading ─────────────────────────────────────────────────────────────────────

/// One event and the bytes it was read from.
type Spanned<'s> = (Event<'s>, Range<usize>);

fn read_sourced(djot: &str) -> Result<Vec<SourcedBlock>, ProseError> {
    if crate::convert::trim_djot_whitespace(djot).is_empty() {
        return Ok(Vec::new());
    }
    crate::djot_depth::check(djot).map_err(ProseError::Refused)?;

    // Top-level blocks, each with its events. Sections and the document itself are not
    // blocks: a section is the parser's grouping of a heading with what follows it.
    let mut groups: Vec<Vec<Spanned<'_>>> = Vec::new();
    // Where a section's own bytes start, for the block that opens it: a heading's
    // attributes (`{#id}`) belong to the section the parser opens for it, not to the
    // heading's events.
    let mut leads: Vec<Option<usize>> = Vec::new();
    let mut pending_lead: Option<usize> = None;
    let mut depth = 0usize;
    for (event, range) in jotdown::Parser::new(djot).into_offset_iter() {
        match &event {
            Event::Start(Container::Section { .. }, _) => {
                if depth == 0 && !range.is_empty() {
                    pending_lead = Some(pending_lead.map_or(range.start, |p| p.min(range.start)));
                }
                continue;
            }
            Event::Start(Container::Document, _)
            | Event::End(Container::Document | Container::Section { .. }) => continue,
            Event::Blankline if depth == 0 => continue,
            _ => {}
        }
        let opens = matches!(event, Event::Start(..));
        let closes = matches!(event, Event::End(..));
        if depth == 0 {
            groups.push(Vec::new());
            leads.push(pending_lead.take());
        }
        if opens {
            depth += 1;
        }
        if closes {
            depth = depth.saturating_sub(1);
        }
        if let Some(group) = groups.last_mut() {
            group.push((event, range));
        }
    }

    // Where each block starts: its first event, attributes included. Every byte between
    // one block's start and the next one's belongs to the first, its trailing whitespace
    // excepted, so a closing fence or a dangling mark the parser reports no event for is
    // never left between two blocks for a rewrite to drop.
    let mut starts: Vec<usize> = groups
        .iter()
        .zip(&leads)
        .map(|(g, lead)| {
            let own = g.iter().map(|(_, r)| r.start).min().unwrap_or(0);
            lead.map_or(own, |l| l.min(own))
        })
        .collect();
    let mut order: Vec<usize> = (0..groups.len()).collect();
    order.sort_by_key(|&i| starts[i]);
    if let Some(&first) = order.first()
        && !djot[..starts[first]]
            .chars()
            .all(|c| c.is_ascii_whitespace())
    {
        starts[first] = 0;
    }

    let mut out = Vec::with_capacity(groups.len());
    for (n, &i) in order.iter().enumerate() {
        let start = starts[i];
        let next = order.get(n + 1).map_or(djot.len(), |&j| starts[j]);
        let end = start + trimmed_len(&djot[start..next]);
        let range = start..end;
        let block = classify(djot, start, &groups[i], &djot[range.clone()]);
        out.push(SourcedBlock { block, range });
    }
    Ok(out)
}

/// The length of `text` without its trailing ASCII whitespace, keeping a space that a
/// backslash escapes (`\ ` is a no-break space).
fn trimmed_len(text: &str) -> usize {
    let trimmed = text.trim_end_matches(|c: char| c.is_ascii_whitespace());
    let backslashes = trimmed.chars().rev().take_while(|c| *c == '\\').count();
    if backslashes % 2 == 1 && trimmed.len() < text.len() {
        // Every character trimmed is ASCII, so one more byte is one more character.
        trimmed.len() + 1
    } else {
        trimmed.len()
    }
}

fn classify(djot: &str, start: usize, events: &[Spanned<'_>], source: &str) -> ProseBlock {
    let locked = || ProseBlock::Locked {
        source: source.to_string(),
        summary: summary(djot, events, source),
    };
    let Some((first, _)) = events.first() else {
        return locked();
    };
    let inner = events
        .get(1..events.len().saturating_sub(1))
        .unwrap_or_default();
    // Block attributes are part of the start event's bytes. The parser moves a heading's
    // `{#id}` into the heading itself and leaves its attributes empty, so the bytes are
    // what tells a heading with an id from one without.
    let attributed = events
        .first()
        .is_some_and(|(_, range)| djot[start.min(range.start)..range.end].contains('{'));
    if attributed {
        return locked();
    }
    match first {
        Event::Start(Container::Paragraph, attrs) if attrs.is_empty() => {
            if skribisto_model::scene_break::tier_of_djot_block(source).is_some() {
                return locked();
            }
            ProseBlock::Paragraph(canonical_runs(&inline_runs(djot, inner)))
        }
        Event::Start(Container::Heading { level, .. }, attrs)
            if attrs.is_empty() && (1..=6).contains(level) =>
        {
            ProseBlock::Heading {
                level: *level as u8,
                runs: canonical_runs(&inline_runs(djot, inner)),
            }
        }
        _ => locked(),
    }
}

/// A locked block's preview: its text on one line, or its source when it has none.
fn summary(djot: &str, events: &[Spanned<'_>], source: &str) -> String {
    let mut text = String::new();
    for (event, _) in events {
        match event {
            Event::Start(container, _) if container.is_block() => text.push(' '),
            Event::End(container) if container.is_block() => text.push(' '),
            other => text.push_str(&leaf_text(other, djot)),
        }
    }
    let mut line = collapse(&text);
    if line.is_empty() {
        line = collapse(source);
    }
    cut(&line, SUMMARY_CHARS)
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// The text a leaf event shows, as the parser reads it.
fn leaf_text(event: &Event<'_>, _djot: &str) -> String {
    match event {
        Event::Str(s) => s.to_string(),
        Event::LeftSingleQuote => "\u{2018}".into(),
        Event::RightSingleQuote => "\u{2019}".into(),
        Event::LeftDoubleQuote => "\u{201C}".into(),
        Event::RightDoubleQuote => "\u{201D}".into(),
        Event::Ellipsis => "\u{2026}".into(),
        Event::EnDash => "\u{2013}".into(),
        Event::EmDash => "\u{2014}".into(),
        Event::NonBreakingSpace => "\u{A0}".into(),
        Event::Softbreak => " ".into(),
        Event::Hardbreak => LINE_SEPARATOR.to_string(),
        _ => String::new(),
    }
}

/// The style a styled container adds, or `None` for a container the vocabulary cannot
/// represent.
fn style_of(container: &Container<'_>) -> Option<fn(&mut DjotInlineStyle)> {
    Some(match container {
        Container::Strong => |s: &mut DjotInlineStyle| s.bold = true,
        Container::Emphasis => |s: &mut DjotInlineStyle| s.italic = true,
        Container::Insert => |s: &mut DjotInlineStyle| s.underline = true,
        Container::Delete => |s: &mut DjotInlineStyle| s.strikethrough = true,
        Container::Superscript => |s: &mut DjotInlineStyle| s.superscript = true,
        Container::Subscript => |s: &mut DjotInlineStyle| s.subscript = true,
        _ => return None,
    })
}

/// Whether a leaf event is plain text the runs can hold.
fn is_text_leaf(event: &Event<'_>) -> bool {
    matches!(
        event,
        Event::Str(_)
            | Event::LeftSingleQuote
            | Event::RightSingleQuote
            | Event::LeftDoubleQuote
            | Event::RightDoubleQuote
            | Event::Ellipsis
            | Event::EnDash
            | Event::EmDash
            | Event::NonBreakingSpace
            | Event::Softbreak
            | Event::Hardbreak
            | Event::Escape
    )
}

/// The runs of a paragraph's or heading's inline events, before canonicalisation.
///
/// The events are cut into pieces at the outermost inline level: a leaf, or a container
/// with everything inside it. A piece made only of styled containers and text is runs;
/// any other piece is one atom of its exact source.
fn inline_runs(djot: &str, events: &[Spanned<'_>]) -> Vec<ProseRun> {
    let events = &crlf_as_line_endings(events);
    let mut runs = Vec::new();
    let mut i = 0;
    while i < events.len() {
        let mut depth = 0usize;
        let mut j = i;
        loop {
            match &events[j].0 {
                Event::Start(..) => depth += 1,
                Event::End(..) => depth = depth.saturating_sub(1),
                _ => {}
            }
            j += 1;
            if depth == 0 || j == events.len() {
                break;
            }
        }
        let before = runs.len();
        piece_runs(djot, &events[i..j], &mut runs);
        // A code span may be followed by the empty attribute set that ends it for the
        // parser: before a line break (see `write_broken`), or before text that opens
        // with a backtick or a backslash (see `write_runs`). It shows nothing and is the
        // neighbour's spelling, not part of the span: the atom is the span alone, as it
        // is anywhere else.
        if runs.len() == before + 1
            && matches!(&events[i].0, Event::Start(Container::Verbatim, _))
            && let Some(ProseRun::Atom { source, .. }) = runs.last_mut()
            && let Some(span) = source.strip_suffix("{}")
            && span.ends_with('`')
        {
            *source = span.to_string();
        }
        i = j;
    }
    runs
}

/// `events` with each CR LF read as the one line ending it is.
///
/// The parser ends a line at the line feed and leaves the carriage return before it in
/// the line's text, where it read as a character: a soft break came out as two spaces,
/// and a backslash before the line ending escaped the carriage return instead of making
/// a hard break. The document library reads CR LF as a line ending, and so does this:
///
/// * a carriage return that ends the text before a break is dropped;
/// * an escape whose escaped character was that carriage return, before a soft break,
///   is the hard break `\` at the end of a line is.
///
/// Every event keeps its bytes' range, so an atom's source and a block's are still cut
/// from the stored text as it is, carriage returns included.
fn crlf_as_line_endings<'s>(events: &[Spanned<'s>]) -> Vec<Spanned<'s>> {
    let mut out: Vec<Spanned<'s>> = Vec::with_capacity(events.len());
    for (i, (event, range)) in events.iter().enumerate() {
        let before_break = matches!(
            events.get(i + 1),
            Some((Event::Softbreak | Event::Hardbreak, _))
        );
        match event {
            Event::Str(text) if before_break && text.ends_with('\r') => {
                // Blanks before the carriage return stay, as the document library
                // keeps them.
                let kept = &text[..text.len() - 1];
                if !kept.is_empty() {
                    out.push((Event::Str(kept.to_string().into()), range.clone()));
                }
            }
            // The break after a carriage return that an escape took: a hard one.
            Event::Softbreak
                if i >= 2
                    && matches!(&events[i - 1].0, Event::Str(text) if text.as_ref() == "\r")
                    && matches!(events[i - 2].0, Event::Escape) =>
            {
                // The escape's own event shows nothing; it stays where it was.
                out.push((Event::Hardbreak, range.clone()));
            }
            other => out.push((other.clone(), range.clone())),
        }
    }
    out
}

fn piece_runs(djot: &str, piece: &[Spanned<'_>], runs: &mut Vec<ProseRun>) {
    if representable(piece) {
        let mut stack: Vec<DjotInlineStyle> = vec![DjotInlineStyle::default()];
        for (event, _) in piece {
            match event {
                Event::Start(container, _) => {
                    let mut style = *stack.last().unwrap_or(&DjotInlineStyle::default());
                    if let Some(apply) = style_of(container) {
                        apply(&mut style);
                    }
                    stack.push(style);
                }
                Event::End(_) => {
                    stack.pop();
                }
                leaf => {
                    let text = leaf_text(leaf, djot);
                    if !text.is_empty() {
                        runs.push(ProseRun::Text {
                            text,
                            style: *stack.last().unwrap_or(&DjotInlineStyle::default()),
                        });
                    }
                }
            }
        }
        return;
    }
    let start = piece.iter().map(|(_, r)| r.start).min().unwrap_or(0);
    let end = piece.iter().map(|(_, r)| r.end).max().unwrap_or(start);
    let source = djot[start..end].to_string();
    let shown: String = piece
        .iter()
        .map(|(event, _)| leaf_text(event, djot))
        .collect();
    let display = if shown.trim().is_empty() {
        source.clone()
    } else {
        shown
    };
    runs.push(ProseRun::Atom { source, display });
}

/// Whether a piece is only text inside styled containers without attributes, never
/// raised and lowered at once.
fn representable(piece: &[Spanned<'_>]) -> bool {
    let mut raised = 0usize;
    let mut lowered = 0usize;
    for (event, _) in piece {
        match event {
            Event::Start(container, attrs) => {
                if !attrs.is_empty() || style_of(container).is_none() {
                    return false;
                }
                match container {
                    Container::Superscript => raised += 1,
                    Container::Subscript => lowered += 1,
                    _ => {}
                }
                if raised > 0 && lowered > 0 {
                    return false;
                }
            }
            Event::End(container) => match container {
                Container::Superscript => raised = raised.saturating_sub(1),
                Container::Subscript => lowered = lowered.saturating_sub(1),
                _ => {}
            },
            leaf if is_text_leaf(leaf) => {}
            _ => return false,
        }
    }
    true
}

// ── Writing ─────────────────────────────────────────────────────────────────────

/// For each wanted block, the original block it is an unchanged copy of, by a longest
/// common subsequence over the two lists. The unchanged head and tail are matched
/// first, so an edit in the middle of a long text costs a table the size of the edit.
fn match_blocks(original: &[SourcedBlock], wanted: &[ProseBlock]) -> Vec<Option<usize>> {
    let mut matched = vec![None; wanted.len()];
    let mut head = 0;
    while head < original.len()
        && head < wanted.len()
        && same_block(&original[head].block, &wanted[head])
    {
        matched[head] = Some(head);
        head += 1;
    }
    let mut tail = 0;
    while tail < original.len() - head
        && tail < wanted.len() - head
        && same_block(
            &original[original.len() - 1 - tail].block,
            &wanted[wanted.len() - 1 - tail],
        )
    {
        matched[wanted.len() - 1 - tail] = Some(original.len() - 1 - tail);
        tail += 1;
    }
    let a = &original[head..original.len() - tail];
    let b = &wanted[head..wanted.len() - tail];
    // A middle this large is an edit of most of the text: its blocks are written afresh,
    // which costs nothing in meaning, rather than a table of a few hundred megabytes.
    const MAX_CELLS: usize = 4_000_000;
    if a.is_empty() || b.is_empty() || (a.len() + 1) * (b.len() + 1) > MAX_CELLS {
        return matched;
    }
    let width = b.len() + 1;
    let mut table = vec![0u32; (a.len() + 1) * width];
    for x in (0..a.len()).rev() {
        for y in (0..b.len()).rev() {
            table[x * width + y] = if same_block(&a[x].block, &b[y]) {
                table[(x + 1) * width + y + 1] + 1
            } else {
                table[(x + 1) * width + y].max(table[x * width + y + 1])
            };
        }
    }
    let (mut x, mut y) = (0, 0);
    while x < a.len() && y < b.len() {
        if same_block(&a[x].block, &b[y]) {
            matched[head + y] = Some(head + x);
            x += 1;
            y += 1;
        } else if table[(x + 1) * width + y] >= table[x * width + y + 1] {
            x += 1;
        } else {
            y += 1;
        }
    }
    matched
}

/// Whether block `i` of `wanted` is a locked block straight after another.
fn follows_locked(wanted: &[ProseBlock], i: usize) -> bool {
    i > 0
        && matches!(wanted[i], ProseBlock::Locked { .. })
        && matches!(wanted[i - 1], ProseBlock::Locked { .. })
}

/// The blank lines to write before the kept block `k` when what now precedes it is not
/// what preceded it: the ones it had, when they hold a blank line, so the layout around an
/// unchanged block survives an edit next to it. Two blocks the row held with no blank line
/// between them (a paragraph straight after a code fence) are not a pattern for a block
/// written afresh, which a single newline would join to the next paragraph.
fn gap_before<'a>(stored: &'a str, original: &[SourcedBlock], k: usize) -> &'a str {
    if k > 0 {
        let gap = &stored[original[k - 1].range.end..original[k].range.start];
        if gap.matches('\n').count() >= 2 {
            return gap;
        }
    }
    "\n\n"
}

/// What names the state of a row's stored text: the same for the same bytes, another for
/// any other text. A caller that read a row keeps it, and hands it back with the blocks
/// it writes, so that a write made from a reading the row has since moved on from can be
/// told from one made from the row as it is. A row that does not exist yet has the
/// revision of the empty text.
pub fn revision(djot: &str) -> String {
    blake3::hash(djot.as_bytes()).to_hex().to_string()
}

/// One block written afresh, proved to read back as itself.
fn write_block(block: &ProseBlock, index: usize) -> Result<String, ProseError> {
    let (level, runs) = match block {
        ProseBlock::Locked { source, .. } => return Ok(source.clone()),
        ProseBlock::Paragraph(runs) => (None, runs),
        ProseBlock::Heading { level, runs } => (Some(*level), runs),
    };
    // A scene-break mark typed as a paragraph: stored as typed, read back as the break.
    if let Some(djot) = break_source(block) {
        return Ok(djot);
    }
    let mut last_reason = String::new();
    // A line break as Djot spells it first. The raw character, which reads back as the
    // same break, only where the spelling does not read back (a break that opens the
    // paragraph): nothing that was storable is refused for it.
    for (escaping, breaks) in [
        (DjotEscaping::Needed, Breaks::Spelled),
        (DjotEscaping::EveryMark, Breaks::Spelled),
        (DjotEscaping::Needed, Breaks::Raw),
        (DjotEscaping::EveryMark, Breaks::Raw),
    ] {
        let has_break = runs_text(runs).contains(LINE_SEPARATOR);
        if breaks == Breaks::Raw && !has_break {
            break;
        }
        let djot = match breaks {
            Breaks::Spelled if has_break => write_broken(level, runs, escaping),
            _ => write_unbroken(level, runs, escaping),
        };
        if let Err(refused) = crate::djot_depth::check(&djot) {
            return Err(ProseError::NotWritable {
                block: index,
                reason: refused.to_string(),
            });
        }
        match read_blocks(&djot) {
            Ok(read) if read.len() == 1 && same_block(&read[0], block) => return Ok(djot),
            Ok(read) => last_reason = reads_back_as(&read),
            Err(e) => last_reason = e.to_string(),
        }
    }
    Err(ProseError::NotWritable {
        block: index,
        reason: last_reason,
    })
}

/// What a block written afresh read back as, said by the kinds of the blocks alone:
/// never their text, which is the writer's and is no part of a refusal's words (an
/// error's text is read for tags, see `common::refusal_tags`).
fn reads_back_as(read: &[ProseBlock]) -> String {
    let kinds: Vec<&str> = read
        .iter()
        .map(|block| match block {
            ProseBlock::Paragraph(_) => "a paragraph",
            ProseBlock::Heading { .. } => "a heading",
            ProseBlock::Locked { .. } => "a locked block",
        })
        .collect();
    match kinds.as_slice() {
        [] => "it reads back as nothing".to_string(),
        [one] => format!("it reads back as {one} other than the one sent"),
        many => format!(
            "it reads back as {} blocks: {}",
            many.len(),
            many.join(", ")
        ),
    }
}

/// How a line break inside a block is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Breaks {
    /// As Djot's hard break: a backslash at the end of the line.
    Spelled,
    /// As the character a run holds it as, [`LINE_SEPARATOR`], on one line.
    Raw,
}

/// The marker a heading of `level` opens with.
fn heading_marker(level: u8) -> String {
    "#".repeat(usize::from(level))
}

/// A block's runs on one line of Djot, any line break left as its character.
fn write_unbroken(level: Option<u8>, runs: &[ProseRun], escaping: DjotEscaping) -> String {
    let inline = write_runs(runs, escaping);
    match level {
        None => crate::convert::guard_djot_line_start(&inline),
        Some(level) if inline.is_empty() => heading_marker(level),
        Some(level) => format!("{} {inline}", heading_marker(level)),
    }
}

/// A block's runs with each line break written as Djot's own, `\` at the end of the
/// line, the way the editor's writer does (`text-document`'s `join_hard_broken`):
///
/// * each line is written on its own, so a style open over the break is closed before
///   it and opened again after it, and no neighbour is read across it;
/// * each line after the first starts a line of Djot, and is guarded so that it opens no
///   block (a list, a heading, a quotation, a fence); a heading's later lines carry its
///   marker;
/// * after a code span's closing fence the parser is still reading verbatim, where a
///   backslash escapes nothing: an empty attribute set `{}` ends the span first and
///   shows nothing ([`inline_runs`] leaves it out of the span's atom);
/// * whitespace at the end of a line before a break, and at the start of the line after
///   it, is dropped by the parser: `{}` beside it makes it text;
/// * a break at the very end of a block is not one to the parser (`a\` and a blank
///   line read as the text `a\`): a last line with nothing in it is written as `{}`.
fn write_broken(level: Option<u8>, runs: &[ProseRun], escaping: DjotEscaping) -> String {
    let lines = lines_of(runs);
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let inline = write_runs(line, escaping);
        if i == 0 {
            out.push_str(&match level {
                None => crate::convert::guard_djot_line_start(&inline),
                Some(level) if inline.is_empty() => heading_marker(level),
                Some(level) => format!("{} {inline}", heading_marker(level)),
            });
            continue;
        }
        // What the line before ends with: a code span's fence, or whitespace the parser
        // would drop before a break. `{}` ends the one and keeps the other.
        if out.ends_with('`') || out.ends_with(|c: char| c.is_ascii_whitespace()) {
            out.push_str("{}");
        }
        out.push_str("\\\n");
        if let Some(level) = level {
            out.push_str(&heading_marker(level));
            out.push(' ');
        }
        if i + 1 == lines.len() && inline.is_empty() {
            out.push_str("{}");
        } else {
            // Whitespace a line opens with is dropped too, unless `{}` makes it text.
            if inline.starts_with(|c: char| c.is_ascii_whitespace()) {
                out.push_str("{}");
            }
            out.push_str(&crate::convert::guard_djot_line_start(&inline));
        }
    }
    out
}

/// `runs` cut into the lines its line breaks make: a text run holding a break gives a
/// run of its style to the line on either side.
fn lines_of(runs: &[ProseRun]) -> Vec<Vec<ProseRun>> {
    let mut lines: Vec<Vec<ProseRun>> = vec![Vec::new()];
    for run in runs {
        match run {
            ProseRun::Text { text, style } => {
                for (n, piece) in text.split(LINE_SEPARATOR).enumerate() {
                    if n > 0 {
                        lines.push(Vec::new());
                    }
                    if !piece.is_empty()
                        && let Some(line) = lines.last_mut()
                    {
                        line.push(ProseRun::Text {
                            text: piece.to_string(),
                            style: *style,
                        });
                    }
                }
            }
            atom => {
                if let Some(line) = lines.last_mut() {
                    line.push(atom.clone());
                }
            }
        }
    }
    lines
}

/// A canonical paragraph's runs as inline Djot.
fn write_runs(runs: &[ProseRun], escaping: DjotEscaping) -> String {
    let plain = runs_text(runs);
    let mut out = String::new();
    let mut at = 0usize; // byte offset of the current run in `plain`
    for run in runs {
        match run {
            ProseRun::Text { text, style } => {
                let before = &plain[..at];
                let after = &plain[at + text.len()..];
                let mut written = String::new();
                push_djot_run_with(&mut written, text, *style, before, after, escaping);
                push_after_code_span(&mut out, &written);
                at += text.len();
            }
            ProseRun::Atom { source, display } => {
                push_after_code_span(&mut out, source);
                at += display.len();
            }
        }
    }
    out
}

/// Appends `piece` to `out`, apart from a code span `out` may end with.
///
/// Right after a code span's closing fence a backtick would lengthen the fence, and a
/// backslash would not escape what follows it, so text that opens with either (a typed
/// backtick is written escaped) would be read into the span or lose its escape. An empty
/// attribute set `{}` ends the span first and shows nothing; [`inline_runs`] leaves it
/// out of the span's atom.
fn push_after_code_span(out: &mut String, piece: &str) {
    if out.ends_with('`') && piece.starts_with(['`', '\\']) {
        out.push_str("{}");
    }
    out.push_str(piece);
}

#[cfg(test)]
#[path = "prose_blocks_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "prose_blocks_property_tests.rs"]
mod property_tests;
