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
//!   paragraph of its own that a load accepts, so nothing nested is ever parsed. A
//!   paragraph of several lines is read whole beside that, its lines a space apart,
//!   and stands as one when its lines alone would not show every word of it.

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
    /// `goes_on` when it is a further line of the paragraph the entry before it is a
    /// line of.
    Inline { words: &'a str, goes_on: bool },
    /// A code block's line, which is text as it stands.
    Raw(&'a str),
}

/// The words of `block`, one of [`top_blocks`]' pieces, a line of the block to each
/// entry, in order: plain text, with none of its Djot. `None` when a line of it nests
/// deeper than the scan follows, so its words cannot be told from its markers.
///
/// A line break inside a paragraph ends an entry, so a paragraph written over three
/// lines is three entries. One paragraph is a single entry instead: the one whose
/// lines, each read alone, would not show every word it shows read whole (code going
/// on over a line break, whose later lines are text as they stand and read alone as
/// marks). Its entry is the paragraph as it reads whole, its line breaks spaces. A
/// table's rows keep their `|`. Lines that hold no words are left out: fences,
/// attributes, a table's ruler, a link's definition. A picture is no word either: the
/// character a document stands for one by is left out, so that it is never stored as
/// a character of the text.
pub(crate) fn block_words(block: &str) -> Option<Vec<String>> {
    let mut nesting = Nesting::default();
    let mut found = Vec::new();
    // Whether the entry last found is a line of the paragraph the scan is still in.
    let mut in_paragraph = false;
    for line in block.split_inclusive('\n') {
        let read = nesting.read_line(line, MAX_SCAN_DEPTH);
        if read.depth > MAX_SCAN_DEPTH {
            return None;
        }
        in_paragraph &= matches!(read.inline, Inline::Continues { .. });
        match read.inline {
            Inline::Starts { kind, from } | Inline::Continues { kind, from } => {
                let words = line.get(from..).unwrap_or_default().trim();
                let ruler = kind == InlineKind::TableRow
                    && words
                        .chars()
                        .all(|c| matches!(c, '|' | ':' | '-' | ' ' | '\t'));
                if !words.is_empty() && !ruler {
                    found.push(Found::Inline {
                        words,
                        goes_on: in_paragraph,
                    });
                    in_paragraph = true;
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
                (Found::Inline { .. }, Some(shown)) => shown[i].clone(),
                (Found::Inline { words: text, .. } | Found::Raw(text), _) => (*text).to_string(),
            })
            .filter(|line| !line.trim().is_empty())
            .collect(),
    )
}

/// What each inline line of `found` shows once its Djot is read, at the line's own
/// index (a raw line's entry is unused). `None` when the lines cannot be read that way:
/// they are then kept as they are written, markup and all.
///
/// A line is read alone, as a paragraph of its own. That shows every word of it unless
/// its paragraph, read whole, reads the line otherwise: code opened on an earlier line
/// and going on over the line break holds the line as text as it stands, where the
/// line alone reads as marks (a picture, an attribute, a symbol), which show nothing.
/// So a paragraph of several lines is read whole as well, and when that shows a word
/// its lines alone do not, the whole reading stands for it at its first line and its
/// other lines are empty. When the paragraphs cannot be read whole, nothing says that
/// their lines read alone show every word, and those lines are kept as written.
fn shown(found: &[Found<'_>]) -> Option<Vec<String>> {
    let paragraphs = paragraphs_over_lines(found);
    let Some((mut alone, whole)) = read(found, &paragraphs) else {
        if paragraphs.is_empty() {
            return None;
        }
        let (mut alone, _) = read(found, &[])?;
        for paragraph in paragraphs {
            for line in paragraph {
                if let Found::Inline { words, .. } = found[line] {
                    alone[line] = words.to_string();
                }
            }
        }
        return Some(alone);
    };
    for (paragraph, whole) in paragraphs.into_iter().zip(whole) {
        if !holds_every_word(&alone[paragraph.clone()], &whole) {
            for line in &mut alone[paragraph.clone()] {
                line.clear();
            }
            alone[paragraph.start] = whole;
        }
    }
    Some(alone)
}

/// The paragraphs of `found` written over more than one line, each as the range of its
/// entries.
fn paragraphs_over_lines(found: &[Found<'_>]) -> Vec<Range<usize>> {
    let mut paragraphs: Vec<Range<usize>> = Vec::new();
    for (i, line) in found.iter().enumerate() {
        if let Found::Inline { goes_on: true, .. } = line {
            match paragraphs.last_mut() {
                Some(open) if open.end == i => open.end = i + 1,
                _ => paragraphs.push(i - 1..i + 1),
            }
        }
    }
    paragraphs
}

/// Whether `lines`, a paragraph's lines each read alone, show every word `whole`
/// shows, the same paragraph read whole: every run of characters that are not marks,
/// as many times. The marks between them are not compared ([`is_mark`]): read alone, a
/// line shows an emphasis mark its paragraph closes on another line, or turns a
/// quotation mark the other way, and loses no word by it.
fn holds_every_word(lines: &[String], whole: &str) -> bool {
    fn words(text: &str) -> impl Iterator<Item = &str> {
        text.split(is_mark).filter(|word| !word.is_empty())
    }
    let mut owed: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for word in words(whole) {
        *owed.entry(word).or_default() += 1;
    }
    for word in lines.iter().flat_map(|line| words(line)) {
        if let Some(count) = owed.get_mut(word) {
            *count = count.saturating_sub(1);
        }
    }
    owed.values().all(|count| *count == 0)
}

/// Whether `c` stands between words rather than in one: white space, the punctuation
/// Djot writes its marks with, and what the parser shows in place of some of it
/// (quotation marks turned, dashes, an ellipsis). Every other character is part of a
/// word, a letter or not: a picture drawn as one character is as much the writer's as
/// a letter is.
fn is_mark(c: char) -> bool {
    c.is_whitespace()
        || c.is_ascii_punctuation()
        || matches!(
            c,
            '\u{2018}'
                | '\u{2019}'
                | '\u{201c}'
                | '\u{201d}'
                | '\u{2013}'
                | '\u{2014}'
                | '\u{2026}'
        )
}

/// `words` without the backslash ending the line: the hard break to the next line,
/// which is a paragraph of its own, or a space away, where it is read.
fn without_hard_break(words: &str) -> &str {
    match words.strip_suffix('\\') {
        Some(rest) if !rest.ends_with('\\') => rest,
        _ => words,
    }
}

/// One parse of `found`: what each inline line shows read alone, at the line's own
/// index (a raw line's entry is empty), and what each of `paragraphs` shows read
/// whole, its lines a space apart. `None` when they cannot be read that way.
fn read(found: &[Found<'_>], paragraphs: &[Range<usize>]) -> Option<(Vec<String>, Vec<String>)> {
    let mut probe = String::new();
    let mut asked = 0;
    for line in found {
        if let Found::Inline { words, .. } = line {
            probe.push_str(PROBE);
            probe.push_str(without_hard_break(words));
            probe.push_str("\n\n");
            asked += 1;
        }
    }
    for paragraph in paragraphs {
        probe.push_str(PROBE);
        for line in &found[paragraph.clone()] {
            if let Found::Inline { words, .. } = line {
                probe.push_str(without_hard_break(words));
                probe.push(' ');
            }
        }
        probe.push_str("\n\n");
    }
    if asked == 0 {
        return Some((vec![String::new(); found.len()], Vec::new()));
    }
    // Each line is a paragraph outside every container, so only the inline limits can
    // refuse the probe, and a line past those is kept as written.
    crate::djot_depth::check(&probe).ok()?;
    let doc = TextDocument::new();
    doc.set_djot(&probe).ok()?.wait().ok()?;
    let text = doc.to_plain_text().ok()?;
    let mut read = text.split('\n').filter(|line| !line.is_empty());
    let mut next = || {
        Some(
            read.next()?
                .strip_prefix(PROBE)?
                .replace(crate::convert::OBJECT_ANCHOR, ""),
        )
    };
    let mut alone = Vec::with_capacity(found.len());
    for line in found {
        match line {
            Found::Inline { .. } => alone.push(next()?),
            Found::Raw(_) => alone.push(String::new()),
        }
    }
    let mut whole = Vec::with_capacity(paragraphs.len());
    for _ in paragraphs {
        whole.push(next()?.trim().to_string());
    }
    // A line that read as more than one paragraph, or as none, leaves a count that
    // does not match: nothing is then taken from the parse.
    read.next().is_none().then_some((alone, whole))
}

#[cfg(test)]
#[path = "djot_words_tests.rs"]
mod tests;
