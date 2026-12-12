// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Where a comment points, and how it keeps pointing there.
//!
//! Everything here is a **pure function over plain data** — no widgets, no
//! document, no store — so the rules that decide whether a writer's note survives
//! a rewrite are table-testable in isolation. That is deliberate: this is the one
//! part of the feature where being subtly wrong is invisible until someone's
//! comment has silently moved to the wrong sentence.
//!
//! ## Why an anchor is a *quote*, not an offset
//!
//! Nothing in this stack has durable text identity. `text-document` re-mints block
//! ids from 1 on every reopen, `load_work` re-mints every `EntityId`,
//! `CharacterFormat` is a closed struct whose runs may not overlap, and the Djot
//! importer discards inline span attributes. The only thing that survives a
//! save→reopen is the prose text itself.
//!
//! So an anchor is a W3C-Web-Annotation-style **selector**: a quote
//! (prefix / exact / suffix) plus a position hint. The hint alone is right far more
//! often than it sounds — the Djot round-trip is a property-tested fixpoint that
//! preserves plain text and block count, so offsets are stable across save→reopen
//! whenever the prose is unedited. The quote is what rescues the case where it was
//! edited, including by git or by hand outside the app.
//!
//! ## Two coordinate spaces, one of which is a trap
//!
//! Offsets here are **document-absolute CHARACTER offsets** — the space
//! `TextCursor`, `FindMatch` and `DocumentEvent::ContentsChanged` all speak. They
//! are *not* the byte offsets `FormatRun` uses internally, and mixing the two
//! corrupts an anchor on any paragraph containing a non-ASCII character.

use common::entities::CommentOrphanReason;
use text_document::LINE_SEPARATOR;

/// How many characters of context to capture on each side of a quote.
///
/// Long enough to disambiguate a repeated phrase in ordinary prose, short enough
/// that a nearby edit does not routinely invalidate it. Both ends are captured
/// because either alone is defeated by a common case: a repeated line start
/// ("He said,") needs the suffix, a repeated line end needs the prefix.
pub const CONTEXT_CHARS: usize = 32;

/// Above this length a quote is stored as head + tail rather than verbatim, so one
/// comment on a very long selection cannot bloat the sidecar. The matcher then
/// compares the two ends instead of the whole string.
pub const MAX_EXACT_CHARS: usize = 300;
const TRUNCATED_SIDE: usize = 150;

/// The persisted selector for one comment.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Anchor {
    /// Position hint, in document-absolute char offsets.
    pub start: usize,
    pub length: usize,
    pub prefix: String,
    pub exact: String,
    /// When set, `exact` is `head…tail`, not a literal substring.
    pub exact_truncated: bool,
    pub suffix: String,
    /// 0-based index of the block containing `start` when this last resolved.
    /// A tie-breaker, and the fallback for a paragraph comment — never a block
    /// `EntityId`, which is re-minted on every reopen and would be meaningless.
    pub block_ordinal: usize,
    /// How many consecutive blocks a paragraph comment covers (1 for a single
    /// paragraph, and for every range comment).
    ///
    /// A *count*, not an end index: block indices shift when a paragraph is added
    /// above, but "this comment covers three paragraphs" survives that untouched.
    pub block_span: usize,
}

/// What a re-anchor pass concluded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// The anchor still points at real text, at these (possibly updated) offsets.
    Anchored { start: usize, length: usize },
    /// It does not, and this is why. Always actionable in the UI — never a silent
    /// disappearance.
    Orphan(CommentOrphanReason),
}

impl Resolution {
    pub fn is_anchored(&self) -> bool {
        matches!(self, Resolution::Anchored { .. })
    }
}

// ---------------------------------------------------------------------------
// Live tracking: the exclusive-at-both-edges shift rule
// ---------------------------------------------------------------------------

/// Move a comment's `[start, end)` across one edit, keeping both edges
/// **exclusive** — text typed at either boundary lands *outside* the comment.
///
/// This matches Word and Google Docs, and it is why `TextCursor` cannot be used to
/// do this for us: `adjust_cursors` applies one **left-sticky** rule to both
/// endpoints (`offset <= edit_pos` → unchanged), and `CursorData` carries no
/// sticky-side field. Under that rule an insertion at a comment's *start* leaves
/// `start` put while pushing `end` along, so the comment silently swallows the new
/// text. The two endpoints genuinely need different rules:
///
/// * **start is right-sticky** — an insertion exactly at `start` pushes it forward,
///   so the new text sits before the comment. If the start itself was deleted, it
///   resumes *after* whatever replaced it.
/// * **end is left-sticky** — an insertion exactly at `end` leaves it put, so the
///   new text sits after the comment. If the end was deleted, it stops *before* the
///   replacement.
///
/// Both "was deleted" branches therefore differ from text-document's own
/// `adjust_offset`, which clamps both endpoints to the same point (`p + a`).
///
/// `position` / `chars_removed` / `chars_added` come straight from
/// `DocumentEvent::ContentsChanged`, which text-document also emits on undo and
/// redo (computed as a real text diff) — so undo/redo tracking comes along free.
///
/// A returned empty range means the comment's text is gone: the caller flags it
/// orphaned on the spot rather than waiting for the next load.
pub fn shift_range(
    start: usize,
    end: usize,
    position: usize,
    chars_removed: usize,
    chars_added: usize,
) -> (usize, usize) {
    let removed_end = position + chars_removed;

    let new_start = if start < position {
        start
    } else if start <= removed_end {
        position + chars_added
    } else {
        start - chars_removed + chars_added
    };

    let new_end = if end <= position {
        end
    } else if end <= removed_end {
        position
    } else {
        end - chars_removed + chars_added
    };

    (new_start, new_end.max(new_start))
}

/// A quote as it should be *shown* to the writer.
///
/// An inline image is one `U+FFFC` in the document text, so a comment on a
/// passage containing one captures it — and must, or the quote would no longer
/// match the prose it came from and the comment would orphan itself the first
/// time it was re-resolved. But the character has no glyph, so a list or a card
/// that printed it verbatim would show an empty box in the middle of the
/// sentence. Substituted only at the point of display, never in what is stored.
///
/// A line break inside the paragraph is shown as a space, for the same reason: the
/// quote is one line in the list, where it would show as nothing and run the two
/// lines' words together.
pub fn for_display(quote: &str) -> String {
    if quote.contains(['\u{FFFC}', LINE_SEPARATOR]) {
        quote.replace('\u{FFFC}', "🖼").replace(LINE_SEPARATOR, " ")
    } else {
        quote.to_string()
    }
}

// ---------------------------------------------------------------------------
// Capture
// ---------------------------------------------------------------------------

/// Build a selector for `[start, end)` of `text`.
///
/// `text` is the document's plain text; `block_ordinal` is the index of the block
/// containing `start`. Offsets are clamped so a caller cannot capture out of range.
pub fn capture(text: &str, start: usize, end: usize, block_ordinal: usize) -> Anchor {
    let chars: Vec<char> = text.chars().collect();
    let start = start.min(chars.len());
    let end = end.clamp(start, chars.len());

    let exact_chars = &chars[start..end];
    let (exact, exact_truncated) = if exact_chars.len() > MAX_EXACT_CHARS {
        let head: String = exact_chars[..TRUNCATED_SIDE].iter().collect();
        let tail: String = exact_chars[exact_chars.len() - TRUNCATED_SIDE..]
            .iter()
            .collect();
        (format!("{head}…{tail}"), true)
    } else {
        (exact_chars.iter().collect::<String>(), false)
    };

    Anchor {
        start,
        length: end - start,
        block_span: 1,
        prefix: chars[start.saturating_sub(CONTEXT_CHARS)..start]
            .iter()
            .collect(),
        exact,
        exact_truncated,
        suffix: chars[end..(end + CONTEXT_CHARS).min(chars.len())]
            .iter()
            .collect(),
        block_ordinal,
    }
}

/// The `[start, end)` of the blocks `first..=last`, given every block's start offset.
///
/// A paragraph comment stores only its block span and re-derives the character
/// extent on every resolve, so a paragraph that grows or shrinks while the writer
/// works stays exactly covered rather than keeping a frozen length.
///
/// **The end excludes the block separator.** A block's successor starts one
/// character *after* it, and that character is the paragraph break — so ending at
/// the successor's start puts the extent's last position on the following line,
/// and a bracket drawn from it hangs one line below the paragraph it marks.
pub fn block_extent(
    block_starts: &[usize],
    total_chars: usize,
    first: usize,
    last: usize,
) -> (usize, usize) {
    if block_starts.is_empty() {
        return (0, total_chars);
    }
    let hi = block_starts.len() - 1;
    let (first, last) = (first.min(hi), last.min(hi).max(first.min(hi)));
    let start = block_starts[first];
    let end = match block_starts.get(last + 1) {
        // Step back over the separator that begins the next block.
        Some(&next) => next.saturating_sub(1),
        None => total_chars,
    };
    (start, end.max(start))
}

/// Which block contains `offset`.
pub fn block_of(block_starts: &[usize], offset: usize) -> usize {
    match block_starts.binary_search(&offset) {
        Ok(i) => i,
        Err(0) => 0,
        Err(i) => i - 1,
    }
}

// ---------------------------------------------------------------------------
// Resolve: the three tiers
// ---------------------------------------------------------------------------

/// Re-anchor `anchor` against `text`.
///
/// Tier 1 — the stored offset still holds. Guaranteed to hit when the prose is
/// unedited, because the Djot round-trip preserves plain text exactly.
/// Tier 2 — search for the quote and disambiguate by context, then by block
/// proximity. A **tie is reported as `Ambiguous`, never guessed**: a comment
/// silently attached to the wrong sentence is worse than one that admits it is lost.
/// Tier 3 — a paragraph comment falls back to its block ordinal, which still means
/// something even when the wording changed completely.
pub fn resolve(
    text: &str,
    anchor: &Anchor,
    is_paragraph: bool,
    block_starts: &[usize],
) -> Resolution {
    let chars: Vec<char> = text.chars().collect();

    if is_paragraph {
        // A paragraph comment's extent is always re-derived, never trusted from
        // storage. Locate the first block by quote (the wording is the better
        // signal), fall back to the stored ordinal, and keep the stored *span* so
        // a comment over several paragraphs still covers all of them.
        let first = match find_unique(&chars, anchor) {
            Found::One(at) => block_of(block_starts, at),
            _ => anchor.block_ordinal,
        };
        if block_starts.is_empty() {
            // No blocks to derive an extent from.
            //
            // With text present this used to fall through to `block_extent`,
            // whose empty-input fast path answers `(0, total_chars)` — so one
            // paragraph comment silently claimed the entire manuscript. Nor can
            // it be called an orphan: this verdict is written back to the store,
            // and reporting a comment lost because the block index happened to
            // be unavailable would be a worse lie than the one it replaces.
            //
            // Keep what was stored instead. It is the only answer that neither
            // invents an extent nor destroys one.
            if chars.is_empty() {
                return Resolution::Orphan(CommentOrphanReason::TextNotFound);
            }
            let start = anchor.start.min(chars.len());
            return Resolution::Anchored {
                start,
                length: anchor.length.min(chars.len() - start),
            };
        }
        let last = first.saturating_add(anchor.block_span.saturating_sub(1));
        let (s, e) = block_extent(block_starts, chars.len(), first, last);
        return Resolution::Anchored {
            start: s,
            length: e - s,
        };
    }

    // Tier 1: the hint is still exactly right.
    if matches_at(&chars, anchor, anchor.start) {
        return Resolution::Anchored {
            start: anchor.start,
            length: anchor.length,
        };
    }

    // Tier 2: search + disambiguate.
    match find_unique(&chars, anchor) {
        Found::One(at) => Resolution::Anchored {
            start: at,
            length: anchor.length.min(chars.len().saturating_sub(at)),
        },
        Found::Ambiguous => Resolution::Orphan(CommentOrphanReason::Ambiguous),
        Found::None => Resolution::Orphan(CommentOrphanReason::TextNotFound),
    }
}

/// A comment's anchor as it is stored on the `Comment` row: what a re-anchor pass reads.
///
/// Plain fields rather than the entity, so the editor's own row type and a use case
/// holding the entity both hand it over without converting one into the other.
#[derive(Clone, Copy, Debug)]
pub struct StoredAnchor<'a> {
    /// Whether the comment is anchored to whole paragraphs rather than a range.
    pub is_paragraph: bool,
    pub range_start: u64,
    pub range_length: u64,
    pub quote_prefix: &'a str,
    pub quote_exact: &'a str,
    pub quote_exact_truncated: bool,
    pub quote_suffix: &'a str,
    pub block_ordinal_hint: u64,
    pub orphaned: bool,
    pub orphan_reason: &'a CommentOrphanReason,
}

/// What [`reanchor`] concluded for one stored comment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reanchored {
    pub resolution: Resolution,
    /// Whether the verdict differs from what the row stores: the comment is at another
    /// place, or is lost or found where it was not. A write that changes nothing would
    /// bump `updated_at` and dirty the project on every pass.
    pub changed: bool,
    /// The quote to store, when the stored one no longer says what is at the place:
    /// the commented text was edited, or the text beside it ([`Rewrite::reanchor`]).
    /// It may come with a verdict that is not `changed`: the row is then written for
    /// its quote alone, and the comment has not moved. `None` leaves the stored quote
    /// as it is.
    pub quote: Option<Anchor>,
}

/// How many blocks the extent `[start, end)` touches, at least one.
pub fn span_of(block_starts: &[usize], start: usize, end: usize) -> usize {
    if block_starts.is_empty() || end <= start {
        return 1;
    }
    let first = block_of(block_starts, start);
    let last = block_of(block_starts, end.saturating_sub(1));
    (last.saturating_sub(first)) + 1
}

/// Re-anchor one stored comment against the prose `text` (the addressable text) whose
/// blocks start at `block_starts`: the pass the editor makes when it opens a document,
/// and the one a write of the prose from elsewhere makes after storing it.
///
/// How many blocks a paragraph comment covers is derived from the stored extent rather
/// than persisted: it is a fact about the stored range, so re-deriving it costs one
/// lookup, needs no schema field, and cannot drift out of step with the range.
///
/// A quote is looked for as it is stored, and then in NFC: typed text is stored in that
/// form ([`crate::text_form`]) while an editor may still hold it as it was typed, so a
/// comment made there quotes a spelling the stored text no longer has, letter for
/// letter the same. Found that way, the comment is anchored in the text given, by that
/// text's own count of characters, and [`Reanchored::quote`] is its quote there.
pub fn reanchor(stored: &StoredAnchor<'_>, text: &str, block_starts: &[usize]) -> Reanchored {
    let anchor = anchor_of(stored, block_starts);
    let resolution = resolve(text, &anchor, stored.is_paragraph, block_starts);
    if resolution == Resolution::Orphan(CommentOrphanReason::TextNotFound)
        && !stored.is_paragraph
        && let Some(composed) = in_nfc(&anchor)
        && let Resolution::Anchored { start, length } =
            resolve(text, &composed, false, block_starts)
    {
        let resolution = Resolution::Anchored { start, length };
        return Reanchored {
            changed: verdict_changes(&resolution, stored),
            quote: Some(capture(
                text,
                start,
                start + length,
                block_of(block_starts, start),
            )),
            resolution,
        };
    }
    let changed = verdict_changes(&resolution, stored);
    Reanchored {
        resolution,
        changed,
        quote: None,
    }
}

/// Whether a range comment's stored place in `text` holds its quote: the text it was
/// made on, or one it was kept in step with. A comment on a paragraph, a detached one
/// or one of no length sits on nothing.
pub fn sits_on_its_quote(stored: &StoredAnchor<'_>, text: &str, block_starts: &[usize]) -> bool {
    if stored.is_paragraph || stored.orphaned {
        return false;
    }
    let anchor = anchor_of(stored, block_starts);
    let chars: Vec<char> = text.chars().collect();
    anchor.length > 0 && matches_at(&chars, &anchor, anchor.start)
}

/// How many characters of a range comment's stored context agree with `text` around
/// its stored place: those of its prefix that match, read back from the place, and
/// those of its suffix that match, read on from its end. Of two texts whose place
/// spells the quote, the one with more is the one the comment was made in, or kept in
/// step with; a stale place that happens to spell the same words has other words
/// around it.
pub fn context_agreement(stored: &StoredAnchor<'_>, text: &str) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let Ok(start) = usize::try_from(stored.range_start) else {
        return 0;
    };
    let Some(end) = usize::try_from(stored.range_length)
        .ok()
        .and_then(|length| start.checked_add(length))
    else {
        return 0;
    };
    if end > chars.len() {
        return 0;
    }
    let before = stored
        .quote_prefix
        .chars()
        .rev()
        .zip(chars[..start].iter().rev())
        .take_while(|(a, b)| a == *b)
        .count();
    let after = stored
        .quote_suffix
        .chars()
        .zip(chars[end..].iter())
        .take_while(|(a, b)| a == *b)
        .count();
    before + after
}

/// `anchor` with its quote in NFC and its length counted there, when that is another
/// quote than the one it holds. A quote stored as its two ends is left alone: its ends
/// are cut by a count of characters that the other form does not keep.
fn in_nfc(anchor: &Anchor) -> Option<Anchor> {
    use crate::text_form::{composed as nfc, is_composed as is_nfc};
    if anchor.exact_truncated
        || (is_nfc(&anchor.exact) && is_nfc(&anchor.prefix) && is_nfc(&anchor.suffix))
    {
        return None;
    }
    let exact = nfc(&anchor.exact).into_owned();
    Some(Anchor {
        length: exact.chars().count(),
        prefix: nfc(&anchor.prefix).into_owned(),
        suffix: nfc(&anchor.suffix).into_owned(),
        exact,
        ..anchor.clone()
    })
}

/// The selector a stored row holds, with how many blocks of `block_starts` it spans.
fn anchor_of(stored: &StoredAnchor<'_>, block_starts: &[usize]) -> Anchor {
    // What a row stores is not trusted to be sane: a file edited by hand, or damaged,
    // can hold any number. Nothing below may overflow on one.
    let start = usize::try_from(stored.range_start).unwrap_or(usize::MAX);
    let length = usize::try_from(stored.range_length).unwrap_or(usize::MAX);
    let end = start.saturating_add(length);
    Anchor {
        start,
        length,
        prefix: stored.quote_prefix.to_string(),
        exact: stored.quote_exact.to_string(),
        exact_truncated: stored.quote_exact_truncated,
        suffix: stored.quote_suffix.to_string(),
        block_ordinal: usize::try_from(stored.block_ordinal_hint).unwrap_or(usize::MAX),
        block_span: span_of(block_starts, start, end),
    }
}

// ---------------------------------------------------------------------------
// A text stored anew: following the commented text through the rewrite
// ---------------------------------------------------------------------------

/// One state of a text replaced by another in one write, with no record of the edits
/// between the two: what a comment needs to follow its text across it.
///
/// An open editor tells its comments of every edit as it is made, and
/// [`shift_range`] moves each range along. A text that is stored whole (by another
/// program, from blocks) reports no edits. [`reanchor`] alone then finds a comment only
/// by its exact quote, so a typing mistake corrected inside a commented phrase loses
/// the comment, though the phrase is still there.
///
/// This works the edits out, from the two texts, and folds them into the range the way
/// the editor would have:
///
/// 1. the quote is looked for first, as [`reanchor`] does. Found, or found more than
///    once with nothing to choose between the places, that verdict stands;
/// 2. a quote found nowhere, on a range comment that did sit on its quote in the old
///    text, is followed through [`edits_between`] the two texts by [`shift_range`]:
///    what the edits left of the commented text, with what was typed inside it, is
///    where the comment now is, and [`Reanchored::quote`] is its quote there;
/// 3. a range the edits left nothing of, or no letter of, is the orphan it was in
///    step 1: the commented text is really gone.
///
/// Offsets are counted in characters (Unicode scalar values), as everywhere here.
///
/// The two texts are compared composed ([`crate::text_form`]), each mapped to and from
/// the form it is held in: a text stored anew composed from one that was not is then
/// the same text wherever its letters are, a paragraph still stored with its letters
/// and marks apart is the same paragraph on both sides, and only what was edited is an
/// edit. Two texts that are equal have no edit between them.
pub struct Rewrite<'a> {
    /// The old text as it was stored, where a comment's stored range and quote are.
    old_as_stored: String,
    /// The old text composed, which the edits are counted from, and the way between
    /// it and the text as stored.
    old: Vec<char>,
    old_form: crate::text_form::Composed,
    /// The new text as it is held, which the comment is placed in.
    new: Vec<char>,
    /// The way between the new text composed, which the edits lead to, and `new`.
    new_form: crate::text_form::Composed,
    text: &'a str,
    block_starts: &'a [usize],
    /// From the old text composed to the new text composed.
    edits: Vec<Edit>,
}

/// One edit between two texts: `removed` characters at `position` of the old one gave
/// way to `added` new ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edit {
    position: usize,
    removed: usize,
    added: usize,
    /// Whether this is a word respelled (see [`edits_between`]) rather than words put
    /// in, taken out or replaced.
    respelled: bool,
}

impl Edit {
    /// A range moved across this edit.
    ///
    /// Words typed at an edge of a comment are outside it, and [`shift_range`] is that
    /// rule. A word respelled is still the word the comment was on: where the letters
    /// that changed are its first or its last, they stay inside.
    fn shift(&self, start: usize, end: usize) -> (usize, usize) {
        let Edit {
            position,
            removed,
            added,
            respelled,
        } = *self;
        if !respelled {
            return shift_range(start, end, position, removed, added);
        }
        let removed_end = position + removed;
        let new_start = if start <= position {
            start
        } else if start < removed_end {
            position
        } else {
            start - removed + added
        };
        let new_end = if end < position {
            end
        } else if end <= removed_end {
            position + added
        } else {
            end - removed + added
        };
        (new_start, new_end.max(new_start))
    }
}

impl<'a> Rewrite<'a> {
    /// `old_text` replaced by `text`, whose blocks start at `block_starts`. Both are
    /// the addressable text of the prose, the one comments are anchored in.
    pub fn new(old_text: &str, text: &'a str, block_starts: &'a [usize]) -> Self {
        let old_form = crate::text_form::composed_with_sources(old_text);
        let new_form = crate::text_form::composed_with_sources(text);
        let edits = if old_text == text {
            Vec::new()
        } else {
            changes_between(old_form.text(), new_form.text())
        };
        Rewrite {
            old_as_stored: old_text.to_string(),
            old: old_form.text().chars().collect(),
            old_form,
            new: text.chars().collect(),
            new_form,
            text,
            block_starts,
            edits,
        }
    }

    /// Whether any of the `length` characters at `start` of the new text were put in
    /// by an edit, rather than kept from the old text.
    fn put_in(&self, start: usize, length: usize) -> bool {
        // The edits are counted in the composed texts.
        let there = self
            .new_form
            .in_composed(start..start.saturating_add(length));
        let (start, end) = (there.start, there.end);
        // The edits are last first, and each position is one of the old text: an
        // edit's place in the new text is its own moved by the edits before it.
        let mut moved: isize = 0;
        self.edits.iter().rev().any(|edit| {
            let at = edit.position.saturating_add_signed(moved);
            moved += edit.added as isize - edit.removed as isize;
            edit.added > 0 && at < end && start < at.saturating_add(edit.added)
        })
    }

    /// Whether the old text at `was`, which no edit touched, is known to be the new
    /// text it was lined up with: the nearest word before it or after it was kept
    /// (`left`), or there is no word but the commented ones.
    fn lined_up(&self, was: &std::ops::Range<usize>, left: &impl Fn(usize) -> bool) -> bool {
        let lettered = |at: &usize| self.old[*at].is_alphanumeric();
        let before = (0..was.start.min(self.old.len())).rev().find(lettered);
        let after = (was.end.min(self.old.len())..self.old.len()).find(lettered);
        match (before, after) {
            (None, None) => true,
            (before, after) => before.is_some_and(left) || after.is_some_and(left),
        }
    }

    /// Re-anchor one stored comment against the new text.
    ///
    /// A range comment that sat on its quote in the old text is followed through the
    /// edits, whether they touched it or not: it is where the writer put it, and the
    /// edits say where that is now. Its quote is looked for only when the edits leave
    /// nothing of the commented text, and for a comment that was not on its quote
    /// (one that had already drifted names a place by guesswork). Looking for the
    /// quote first would take a comment on a word that was changed to the same word
    /// somewhere else in the text.
    pub fn reanchor(&self, stored: &StoredAnchor<'_>) -> Reanchored {
        let by_quote = || reanchor(stored, self.text, self.block_starts);
        if stored.is_paragraph || stored.orphaned {
            return by_quote();
        }
        let anchor = anchor_of(stored, self.block_starts);
        let as_stored: Vec<char> = self.old_as_stored.chars().collect();
        let Some(was_end) = anchor.start.checked_add(anchor.length) else {
            return by_quote();
        };
        if anchor.length == 0 || !matches_at(&as_stored, &anchor, anchor.start) {
            return by_quote();
        }
        // The commented characters in the old text composed, through the edits to the
        // new text composed, and from there to the new text as it is held.
        let was = self.old_form.in_composed(anchor.start..was_end);
        let (mut start, mut end) = (was.start, was.end);
        for edit in &self.edits {
            (start, end) = edit.shift(start, end);
        }
        let now = self.new_form.in_source(start..end.max(start));
        let end = now.end.min(self.new.len());
        let mut start = now.start.min(end);
        let mut end = end;
        // An edit at an edge can leave the blank that parted two words: not text to
        // comment on.
        while start < end && self.new[start].is_whitespace() {
            start += 1;
        }
        while end > start && self.new[end - 1].is_whitespace() {
            end -= 1;
        }
        // Words replaced one for one leave the blanks and the marks between them, and
        // a range that is not empty: the commented text is gone all the same. A comment
        // on words stays where a letter of them is left; one on marks alone, where
        // anything is.
        let lettered = |at: usize| self.old.get(at).is_some_and(|c| c.is_alphanumeric());
        let left = |at: usize| {
            !self
                .edits
                .iter()
                .any(|edit| edit.position <= at && at < edit.position.saturating_add(edit.removed))
        };
        if start == end
            || (was.clone().any(lettered) && !was.clone().any(|at| lettered(at) && left(at)))
        {
            // Nothing of the commented text is left where it was. It may have been
            // moved: its quote then stands in text the edits put in. The same words
            // in text that was there all along are another place, not this comment's.
            let found = by_quote();
            return match found.resolution {
                Resolution::Anchored { start, length } if !self.put_in(start, length) => {
                    let resolution = Resolution::Orphan(CommentOrphanReason::TextNotFound);
                    Reanchored {
                        changed: verdict_changes(&resolution, stored),
                        resolution,
                        quote: None,
                    }
                }
                _ => found,
            };
        }
        let resolution = Resolution::Anchored {
            start,
            length: end - start,
        };
        let quote = capture(self.text, start, end, block_of(self.block_starts, start));
        // The quote is stored anew where the commented text itself was edited. The
        // text beside it changing is what a quote's context is there to survive, and
        // is no reason to write the row at every edit near a comment.
        let says_the_same = quote.exact == stored.quote_exact
            && quote.exact_truncated == stored.quote_exact_truncated;
        // Commented text that no edit touched is where the comparison of the two
        // texts lined it up. That is known where a word beside it was kept too; where
        // everything around it was rewritten, the same words elsewhere in the new
        // text would line up as well, and the quote decides, as it does for a comment
        // not followed (it reports two places it cannot choose between).
        if says_the_same && !self.lined_up(&was, &left) {
            return by_quote();
        }
        Reanchored {
            changed: verdict_changes(&resolution, stored),
            resolution,
            quote: (!says_the_same).then_some(quote),
        }
    }
}

/// Above this many pairs of words to compare, the changed stretch is taken as one
/// replacement: the comparison costs about that much, and a stretch that large is a
/// text rewritten, not corrected.
const DIFF_BUDGET: usize = 25_000_000;

/// The edits that turn `old` into `new`, each `(position, chars_removed, chars_added)`
/// as [`shift_range`] takes them, in characters.
///
/// **Last edit first**: each position is one of `old`, and stays true while only edits
/// after it have been applied, so the list is folded into a range in the order given.
///
/// The texts are compared word by word, by the word boundaries of UAX #29: a word, a
/// blank, a punctuation mark and an ideograph are each one piece. A word replaced by
/// one much like it (`recieve` by `receive`: half its characters or more kept at its
/// two ends) is narrowed to the characters that differ, as typing the correction would
/// have been; any other replacement is the whole words.
pub fn edits_between(old: &str, new: &str) -> Vec<(usize, usize, usize)> {
    changes_between(old, new)
        .into_iter()
        .map(|edit| (edit.position, edit.removed, edit.added))
        .collect()
}

/// [`edits_between`], each edit saying whether it is a word respelled.
fn changes_between(old: &str, new: &str) -> Vec<Edit> {
    use unicode_segmentation::UnicodeSegmentation;
    let old_words: Vec<&str> = old.split_word_bounds().collect();
    let new_words: Vec<&str> = new.split_word_bounds().collect();
    // The unchanged head and tail are set aside first: an edit in a long text is then
    // compared over the stretch that changed.
    let head = old_words
        .iter()
        .zip(&new_words)
        .take_while(|(a, b)| a == b)
        .count();
    let tail = old_words[head..]
        .iter()
        .rev()
        .zip(new_words[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let old_mid = &old_words[head..old_words.len() - tail];
    let new_mid = &new_words[head..new_words.len() - tail];
    if old_mid.is_empty() && new_mid.is_empty() {
        return Vec::new();
    }
    let chars_of = |words: &[&str]| words.iter().map(|w| w.chars().count()).sum::<usize>();
    let origin = chars_of(&old_words[..head]);
    if old_mid.len().saturating_mul(new_mid.len()) > DIFF_BUDGET {
        return vec![Edit {
            position: origin,
            removed: chars_of(old_mid),
            added: chars_of(new_mid),
            respelled: false,
        }];
    }
    let old_at = starts_of(old_mid);
    let mut edits = Vec::new();
    for op in similar::capture_diff_slices(similar::Algorithm::Myers, old_mid, new_mid) {
        if op.tag() == similar::DiffTag::Equal {
            continue;
        }
        let (old_range, new_range) = (op.old_range(), op.new_range());
        let was: Vec<char> = old_mid[old_range.clone()].concat().chars().collect();
        let is: Vec<char> = new_mid[new_range].concat().chars().collect();
        let mut position = origin + old_at[old_range.start];
        let (mut removed, mut added) = (was.len(), is.len());
        let front = common_prefix(&was, &is);
        let back = common_suffix(&was[front..], &is[front..]);
        let respelled = (front + back) * 2 >= was.len().max(is.len());
        if respelled {
            position += front;
            removed -= front + back;
            added -= front + back;
        }
        edits.push(Edit {
            position,
            removed,
            added,
            respelled,
        });
    }
    edits.reverse();
    edits
}

fn common_prefix(a: &[char], b: &[char]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

fn common_suffix(a: &[char], b: &[char]) -> usize {
    a.iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count()
}

/// Where each word starts, in characters, and where the last one ends.
fn starts_of(words: &[&str]) -> Vec<usize> {
    let mut at = Vec::with_capacity(words.len() + 1);
    let mut total = 0;
    at.push(0);
    for word in words {
        total += word.chars().count();
        at.push(total);
    }
    at
}

/// Whether writing `resolution` would change what `stored` holds.
pub fn verdict_changes(resolution: &Resolution, stored: &StoredAnchor<'_>) -> bool {
    match resolution {
        Resolution::Anchored { start, length } => {
            stored.orphaned
                || *start as u64 != stored.range_start
                || *length as u64 != stored.range_length
        }
        Resolution::Orphan(reason) => !stored.orphaned || reason != stored.orphan_reason,
    }
}

enum Found {
    One(usize),
    Ambiguous,
    None,
}

/// Does the anchored text sit at `at`?
fn matches_at(chars: &[char], anchor: &Anchor, at: usize) -> bool {
    // `at` and the length come from a stored row: their sum is not known to fit.
    let Some(end) = at.checked_add(anchor.length) else {
        return false;
    };
    if end > chars.len() {
        return false;
    }
    if anchor.exact_truncated {
        // Compare the two captured ends rather than the whole span.
        //
        // Split by the *known* head length, not by searching for the `…`
        // separator `capture` joined them with. The head and tail are real
        // prose, and prose contains ellipses — "the sentence trailed off…" —
        // so `split_once('…')` finds whichever one comes first and hands back a
        // head and tail that were never captured. The comparison then fails
        // against text nobody edited, and the comment is reported lost.
        //
        // `capture` always writes exactly `TRUNCATED_SIDE` characters either
        // side of one separator character, so the split point is arithmetic and
        // needs no searching.
        let exact_chars: Vec<char> = anchor.exact.chars().collect();
        if exact_chars.len() != TRUNCATED_SIDE * 2 + 1 {
            return false;
        }
        let head: String = exact_chars[..TRUNCATED_SIDE].iter().collect();
        let tail: String = exact_chars[TRUNCATED_SIDE + 1..].iter().collect();
        let head_n = TRUNCATED_SIDE;
        let tail_n = TRUNCATED_SIDE;
        if head_n + tail_n > anchor.length {
            return false;
        }
        let got_head: String = chars[at..at + head_n].iter().collect();
        let got_tail: String = chars[end - tail_n..end].iter().collect();
        got_head == head && got_tail == tail
    } else {
        let got: String = chars[at..end].iter().collect();
        got == anchor.exact
    }
}

/// Every position where the quote matches, scored by how much surrounding context
/// still agrees; a single clear winner wins.
fn find_unique(chars: &[char], anchor: &Anchor) -> Found {
    if anchor.length == 0 || anchor.length > chars.len() {
        return Found::None;
    }
    let mut best: Vec<(usize, usize)> = Vec::new(); // (score, position)
    let mut best_score = 0usize;

    for at in 0..=(chars.len() - anchor.length) {
        if !matches_at(chars, anchor, at) {
            continue;
        }
        let score = context_score(chars, anchor, at);
        if best.is_empty() || score > best_score {
            best_score = score;
            best.clear();
            best.push((score, at));
        } else if score == best_score {
            best.push((score, at));
        }
    }

    match best.len() {
        0 => Found::None,
        1 => Found::One(best[0].1),
        _ => {
            // Several candidates agree on context. Break the tie by block
            // proximity — the writer's comment is far more likely to be near where
            // it was than somewhere else in the document.
            let target = anchor.start;
            let mut by_distance = best.clone();
            by_distance.sort_by_key(|(_, at)| at.abs_diff(target));
            let closest = by_distance[0].1.abs_diff(target);
            let contenders = by_distance
                .iter()
                .filter(|(_, at)| at.abs_diff(target) == closest)
                .count();
            if contenders == 1 {
                Found::One(by_distance[0].1)
            } else {
                // Genuinely indistinguishable. Refuse to guess.
                Found::Ambiguous
            }
        }
    }
}

/// How many characters of the captured prefix and suffix still match at `at`.
fn context_score(chars: &[char], anchor: &Anchor, at: usize) -> usize {
    let prefix: Vec<char> = anchor.prefix.chars().collect();
    let suffix: Vec<char> = anchor.suffix.chars().collect();

    let mut score = 0;
    // Walk backwards from the match start through the captured prefix.
    for (i, want) in prefix.iter().rev().enumerate() {
        if at < i + 1 {
            break;
        }
        if chars[at - i - 1] == *want {
            score += 1;
        } else {
            break;
        }
    }
    let end = at + anchor.length;
    for (i, want) in suffix.iter().enumerate() {
        if end + i >= chars.len() {
            break;
        }
        if chars[end + i] == *want {
            score += 1;
        } else {
            break;
        }
    }
    score
}

#[cfg(test)]
mod tests;
