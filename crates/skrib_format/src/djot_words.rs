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
//!   it: on each line, what follows the markers of the containers around it. The inline
//!   formatting of those words is read by the parser, one line at a time, each line a
//!   paragraph of its own that a load accepts, so nothing nested is ever parsed.

use std::ops::Range;

use text_document::TextDocument;

use crate::djot_nesting::{Inline, InlineKind, Nesting};

/// The most containers a line is followed into. A line nested deeper is not read at
/// all: each later line of the block would cost a step per container, without end on a
/// text made for it. [`block_words`] gives such a block up.
const MAX_SCAN_DEPTH: usize = 1024;

/// What starts each probe paragraph, so that no line can be read as anything but a
/// paragraph: a word, then the space that keeps the line's first character from
/// standing at the start of the line.
const PROBE: &str = "x ";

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

/// One line of a block's words, as the scan found it.
enum Found<'a> {
    /// Inline Djot: a paragraph's line, a heading's, a table row, a caption's.
    Inline(&'a str),
    /// A code block's line, which is text as it stands.
    Raw(&'a str),
}

/// The words of `block`, one of [`top_blocks`]' pieces, a line of the block to each
/// entry, in order: plain text, with none of its Djot. `None` when a line of it nests
/// deeper than the scan follows, so its words cannot be told from its markers.
///
/// A line break inside a paragraph ends an entry, so a paragraph written over three
/// lines is three entries. A table's rows keep their `|`. Lines that hold no words are
/// left out: fences, attributes, a table's ruler, a link's definition. A picture is no
/// word either: the character a document stands for one by is left out, so that it is
/// never stored as a character of the text.
pub(crate) fn block_words(block: &str) -> Option<Vec<String>> {
    let mut nesting = Nesting::default();
    let mut found = Vec::new();
    for line in block.split_inclusive('\n') {
        let read = nesting.read_line(line, MAX_SCAN_DEPTH);
        if read.depth > MAX_SCAN_DEPTH {
            return None;
        }
        match read.inline {
            Inline::Starts { kind, from } | Inline::Continues { kind, from } => {
                let words = line.get(from..).unwrap_or_default().trim();
                let ruler = kind == InlineKind::TableRow
                    && words
                        .chars()
                        .all(|c| matches!(c, '|' | ':' | '-' | ' ' | '\t'));
                if !words.is_empty() && !ruler {
                    found.push(Found::Inline(words));
                }
            }
            Inline::None => {
                if let Some(text) = read.raw.and_then(|from| line.get(from..)) {
                    // Its indentation is the block's or a container's, and a paragraph
                    // keeps none.
                    let text = text.trim();
                    if !text.is_empty() {
                        found.push(Found::Raw(text));
                    }
                }
            }
        }
    }
    let shown = shown(&found);
    Some(
        found
            .iter()
            .enumerate()
            .map(|(i, line)| match (line, shown.as_ref()) {
                (Found::Inline(_), Some(shown)) => shown[i].clone(),
                (Found::Inline(text) | Found::Raw(text), _) => (*text).to_string(),
            })
            .filter(|line| !line.trim().is_empty())
            .collect(),
    )
}

/// What each inline line of `found` shows once its Djot is read, at the line's own
/// index (a raw line's entry is unused). `None` when the lines cannot be read that way:
/// they are then kept as they are written, markup and all.
fn shown(found: &[Found<'_>]) -> Option<Vec<String>> {
    let mut probe = String::new();
    let mut asked = 0;
    for line in found {
        if let Found::Inline(words) = line {
            // A backslash ending the line is the hard break to the next one, which is
            // a paragraph of its own here.
            let words = match words.strip_suffix('\\') {
                Some(rest) if !rest.ends_with('\\') => rest,
                _ => words,
            };
            probe.push_str(PROBE);
            probe.push_str(words);
            probe.push_str("\n\n");
            asked += 1;
        }
    }
    if asked == 0 {
        return Some(vec![String::new(); found.len()]);
    }
    // Each line is a paragraph outside every container, so only the inline limits can
    // refuse the probe, and a line past those is kept as written.
    crate::djot_depth::check(&probe).ok()?;
    let doc = TextDocument::new();
    doc.set_djot(&probe).ok()?.wait().ok()?;
    let text = doc.to_plain_text().ok()?;
    let mut read = text.split('\n').filter(|line| !line.is_empty());
    let mut out = Vec::with_capacity(found.len());
    for line in found {
        match line {
            Found::Inline(_) => out.push(
                read.next()?
                    .strip_prefix(PROBE)?
                    .replace(crate::convert::OBJECT_ANCHOR, ""),
            ),
            Found::Raw(_) => out.push(String::new()),
        }
    }
    // A line that read as more than one paragraph, or as none, leaves a count that
    // does not match: nothing is then taken from the parse.
    read.next().is_none().then_some(out)
}

#[cfg(test)]
#[path = "djot_words_tests.rs"]
mod tests;
