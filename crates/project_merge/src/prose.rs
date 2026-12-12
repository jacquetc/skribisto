// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Two copies changed the same text: a three-way merge over its blocks.
//!
//! A text (a scene, a synopsis, a note) is Djot. [`merge_text`] reads the three texts
//! (what it read when the two copies were last one, mine and the other's) as blocks
//! ([`skrib_format::prose_blocks`]), works out what each side changed since the base,
//! and writes the two changes together when they touch different places. Anything it
//! cannot prove safe is a [`TextOutcome::Conflict`] the writer answers; nothing is ever
//! resolved by picking a side in silence, and no conflict is ever written into the text
//! as marker lines.
//!
//! # What one side changed
//!
//! A longest common subsequence between the base's blocks and a side's blocks (blocks
//! compared with [`same_block`]) leaves runs of base blocks the side did not keep and
//! runs of the side's blocks the base did not hold. Each such run is cut into edits:
//!
//! * a deleted block (one edit per block);
//! * a block replaced by one block (one edit per block, when a run replaces as many
//!   blocks as it holds);
//! * blocks inserted between two base blocks;
//! * any other replacement (a paragraph split in two, two joined into one), kept whole,
//!   because where its extra blocks belong relative to its neighbours is not known.
//!
//! # When the two sides' edits meet
//!
//! Each edit claims the base blocks it removes or replaces, and some of the gaps between
//! base blocks: an insertion claims its gap; a replacement kept whole claims the gaps at
//! both of its ends and inside it; a run of deletions claims the gaps between the blocks
//! it deletes, so that the other side cannot slip a paragraph into the middle of a
//! passage this side removed. Two edits from the two sides whose claims meet are a
//! conflict ([`TextConflict::SameRegion`]), unless they are the very same edit (same
//! place, same blocks), which is one change made twice and is taken once.
//!
//! A block that both sides put into the text in edits that are not the same (a paragraph
//! each side moved to a different place, say) is a conflict too: writing both edits
//! would hold the block twice, and taking one would undo the other side's move. So is a
//! block one side put in that the other side removed or rewrote where it stood in the
//! base: a paragraph moved on one side and deleted on the other would come back, and one
//! moved on one side and reworded on the other would be held twice, old and new.
//!
//! A side that emptied the text while the other changed its blocks is a conflict: the
//! empty text is a deletion of everything, and the other side's work is inside it.
//!
//! A locked block (a list, a table, a block quote...) is one block like any other: it is
//! compared by its exact source, never merged inside.
//!
//! # Footnotes
//!
//! A footnote's reference is `[^label]` in the prose, and its note is stored beside the
//! text under that label. Two copies that each added a footnote under the same new label
//! hold two notes the merged text could not tell apart, so a label new on both sides is a
//! conflict ([`TextConflict::FootnoteLabels`]), whatever the notes say.
//!
//! # What a merged text is proved to be
//!
//! The merged blocks are written with [`write_blocks_reporting`] against mine, so every
//! block unchanged from mine keeps mine's bytes. The result is a merge only when it
//! passes what a load checks ([`djot_depth::check`]), reads back as exactly the merged
//! blocks, and joined no two blocks into one; otherwise it is a conflict
//! ([`TextConflict::NotMergeable`]). A block that is not mine's is written afresh, and
//! the write stores its typed text composed (`skribisto_model::text_form`): it reads
//! back as itself in that form, which is the same text, so a paragraph typed with its
//! accents apart merges whichever side typed it.

use std::collections::{BTreeSet, HashMap};

use skrib_format::djot_depth;
use skrib_format::prose_blocks::{ProseBlock, read_blocks, same_block, write_blocks_reporting};

use crate::Side;

/// Why a text both sides changed could not be merged without asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextConflict {
    /// Nothing says what the text read before the two changed it.
    NoBase,
    /// Both changed the same paragraph, or both put something at the same place.
    SameRegion,
    /// Both sides added a footnote under the same label.
    FootnoteLabels,
    /// One of the three texts does not read as blocks, or the merged blocks
    /// could not be written so that they read back as themselves.
    NotMergeable,
}

/// What [`merge_text`] decided for one text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextOutcome {
    /// The two sides hold the same text (byte for byte).
    Same,
    /// Only this side changed it since `base`: its text is taken byte for byte.
    Take(Side),
    /// Both changed it, in different places. `text` is the merged Djot: it passes
    /// [`djot_depth::check`], reads back as the merged blocks, keeps mine's bytes for
    /// every block unchanged from mine, and holds every block either side added and
    /// every base block neither side removed.
    Merged { text: String },
    /// Not safe. `both` is what the answer "Both" stores: see [`keep_both`].
    Conflict { why: TextConflict, both: String },
}

/// The three-way merge of one text.
///
/// Byte equality decides first: the two sides equal gives [`TextOutcome::Same`]; a side
/// equal to `base` gives [`TextOutcome::Take`] of the other side. With no base and two
/// different texts, nothing tells a change from what was there, so it is a conflict.
/// Otherwise the blocks are merged as the module note says, and the result is
/// [`TextOutcome::Merged`] only when every check there passes. Every conflict carries
/// [`keep_both`] of the two texts, which holds every block of both.
pub fn merge_text(base: Option<&str>, mine: &str, other: &str) -> TextOutcome {
    if mine == other {
        return TextOutcome::Same;
    }
    let Some(base) = base else {
        return conflict(TextConflict::NoBase, None, mine, other);
    };
    if mine == base {
        return TextOutcome::Take(Side::Other);
    }
    if other == base {
        return TextOutcome::Take(Side::Mine);
    }
    let (Ok(base_blocks), Ok(mine_blocks), Ok(other_blocks)) =
        (read_blocks(base), read_blocks(mine), read_blocks(other))
    else {
        return conflict(TextConflict::NotMergeable, Some(base), mine, other);
    };
    let merged = match merge_blocks(&base_blocks, &mine_blocks, &other_blocks) {
        Ok(merged) => merged,
        Err(why) => return conflict(why, Some(base), mine, other),
    };
    if footnote_labels_collide(base, mine, other) {
        return conflict(TextConflict::FootnoteLabels, Some(base), mine, other);
    }
    match write_proved(mine, &merged) {
        Some(text) => TextOutcome::Merged { text },
        None => conflict(TextConflict::NotMergeable, Some(base), mine, other),
    }
}

/// Mine, with every block of the other side that mine does not hold inserted
/// right after the place it stands at on the other side. No block of either
/// side is missing from the result.
///
/// The two texts are aligned block by block (a longest common subsequence, blocks
/// compared with [`same_block`]). Between two aligned blocks, mine's own blocks come
/// first and the other's after them, so where both rewrote one passage the writer reads
/// mine's version and then the other's. Blocks unchanged from mine keep mine's bytes.
///
/// `base` does not change the result: "Both" keeps every block of the two sides, even
/// one a side deleted, so what the text read before is not needed to decide anything.
/// It is taken so that the call reads like [`merge_text`].
///
/// When mine or the other's text does not read as blocks, or the blocks cannot be
/// written so that they read back one for one (two lists that would run together, say),
/// the result is instead mine's exact bytes, a blank line, then the other's exact bytes:
/// every byte of both is kept, at the price of the reader seeing the two texts one after
/// the other. That fallback is not checked against [`djot_depth::check`]: when each text
/// passes alone the two together normally do too, but a caller storing it should check,
/// as for any text.
pub fn keep_both(base: Option<&str>, mine: &str, other: &str) -> String {
    let _ = base;
    if mine == other {
        return mine.to_string();
    }
    let (Ok(mine_blocks), Ok(other_blocks)) = (read_blocks(mine), read_blocks(other)) else {
        return one_after_the_other(mine, other);
    };
    let pairs = lcs(&mine_blocks, &other_blocks);
    let mut blocks = Vec::with_capacity(mine_blocks.len() + other_blocks.len());
    let (mut m, mut o) = (0, 0);
    let ends = [(mine_blocks.len(), other_blocks.len())];
    for &(pm, po) in pairs.iter().chain(&ends) {
        blocks.extend_from_slice(&mine_blocks[m..pm]);
        blocks.extend_from_slice(&other_blocks[o..po]);
        if pm < mine_blocks.len() {
            blocks.push(mine_blocks[pm].clone());
        }
        m = pm + 1;
        o = po + 1;
    }
    write_proved(mine, &blocks).unwrap_or_else(|| one_after_the_other(mine, other))
}

/// A conflict, with what "Both" would store.
fn conflict(why: TextConflict, base: Option<&str>, mine: &str, other: &str) -> TextOutcome {
    TextOutcome::Conflict {
        why,
        both: keep_both(base, mine, other),
    }
}

/// Mine's bytes, a blank line, the other's bytes. A blank side adds nothing but its
/// whitespace, so it is left out rather than adding a separator for nothing.
fn one_after_the_other(mine: &str, other: &str) -> String {
    if mine.trim().is_empty() {
        return format!("{mine}{other}");
    }
    if other.trim().is_empty() {
        return format!("{mine}{other}");
    }
    let separator = if mine.ends_with("\n\n") {
        ""
    } else if mine.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    format!("{mine}{separator}{other}")
}

/// `blocks` written against `stored`, or `None` unless the text passes a load's check,
/// joins nothing, and reads back as `blocks` one for one. A text that does not end with
/// a line break gets one (stored texts end with one) when it changes nothing read.
fn write_proved(stored: &str, blocks: &[ProseBlock]) -> Option<String> {
    let written = write_blocks_reporting(stored, blocks).ok()?;
    if written.joined != 0 {
        return None;
    }
    let text = written.djot;
    if !reads_as(&text, blocks) {
        return None;
    }
    if !text.is_empty() && !text.ends_with('\n') {
        let ended = format!("{text}\n");
        if reads_as(&ended, blocks) {
            return Some(ended);
        }
    }
    Some(text)
}

/// Whether `text` passes a load's check and reads back as `blocks`, one for one: each
/// block as it is, or as a write stores it afresh ([`as_stored`]), since a block not
/// held by the text written over is stored with its typed text composed.
fn reads_as(text: &str, blocks: &[ProseBlock]) -> bool {
    djot_depth::check(text).is_ok()
        && read_blocks(text).is_ok_and(|read| {
            read.len() == blocks.len()
                && read
                    .iter()
                    .zip(blocks)
                    .all(|(r, b)| same_block(r, b) || same_block(r, &as_stored(b)))
        })
}

/// `block` as [`write_blocks_reporting`] stores it when it writes it afresh: by the
/// writer's own rule (`prose_blocks::as_written_afresh`), never a copy of it.
pub(crate) fn as_stored(block: &ProseBlock) -> ProseBlock {
    skrib_format::prose_blocks::as_written_afresh(std::slice::from_ref(block))
        .pop()
        .unwrap_or_else(|| block.clone())
}

fn same_list(a: &[ProseBlock], b: &[ProseBlock]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_block(x, y))
}

// ── The block merge ─────────────────────────────────────────────────────────────

/// One edit a side made to the base: the base blocks `start..end` became `blocks`.
/// `start == end` is an insertion in the gap before base block `start`.
#[derive(Debug, Clone)]
struct Edit {
    start: usize,
    end: usize,
    blocks: Vec<ProseBlock>,
    /// The gaps it claims, inclusive, when it claims any (see the module note).
    gaps: Option<(usize, usize)>,
}

impl Edit {
    fn same_as(&self, other: &Edit) -> bool {
        self.start == other.start && self.end == other.end && same_list(&self.blocks, &other.blocks)
    }

    fn meets(&self, other: &Edit) -> bool {
        let blocks_meet = self.start < other.end && other.start < self.end;
        let gaps_meet = match (self.gaps, other.gaps) {
            (Some((a, b)), Some((c, d))) => a <= d && c <= b,
            _ => false,
        };
        blocks_meet || gaps_meet
    }
}

/// The edits that turn `base` into `side`, cut as the module note says.
fn edits(base: &[ProseBlock], side: &[ProseBlock]) -> Vec<Edit> {
    let pairs = lcs(base, side);
    let mut out = Vec::new();
    let (mut b, mut s) = (0, 0);
    let ends = [(base.len(), side.len())];
    for &(pb, ps) in pairs.iter().chain(&ends) {
        if pb > b || ps > s {
            cut_run(b, pb, &side[s..ps], &mut out);
        }
        b = pb + 1;
        s = ps + 1;
    }
    out
}

/// Base blocks `start..end` replaced by `blocks`, as edits.
fn cut_run(start: usize, end: usize, blocks: &[ProseBlock], out: &mut Vec<Edit>) {
    let removed = end - start;
    if removed == 0 {
        out.push(Edit {
            start,
            end,
            blocks: blocks.to_vec(),
            gaps: Some((start, start)),
        });
    } else if blocks.is_empty() {
        // A deleted passage: one edit per block, so the same deletion on both sides
        // matches block by block, each claiming the gap after it while the passage goes
        // on, so nothing is inserted into the middle of what was removed.
        for at in start..end {
            out.push(Edit {
                start: at,
                end: at + 1,
                blocks: Vec::new(),
                gaps: (at + 1 < end).then_some((at + 1, at + 1)),
            });
        }
    } else if blocks.len() == removed {
        // Block for block: each replaced block is one edit with a place of its own, and
        // something the other side inserts beside it stands where it stood.
        for (k, block) in blocks.iter().enumerate() {
            out.push(Edit {
                start: start + k,
                end: start + k + 1,
                blocks: vec![block.clone()],
                gaps: None,
            });
        }
    } else {
        out.push(Edit {
            start,
            end,
            blocks: blocks.to_vec(),
            gaps: Some((start, end)),
        });
    }
}

/// The merged blocks, or why there are none.
fn merge_blocks(
    base: &[ProseBlock],
    mine: &[ProseBlock],
    other: &[ProseBlock],
) -> Result<Vec<ProseBlock>, TextConflict> {
    // A side that emptied the text deleted everything, the other's changes included.
    let emptied = |side: &[ProseBlock], against: &[ProseBlock]| {
        side.is_empty() && !base.is_empty() && !same_list(against, base)
    };
    if emptied(mine, other) || emptied(other, mine) {
        return Err(TextConflict::SameRegion);
    }

    let mine_edits = edits(base, mine);
    let other_edits = edits(base, other);
    let mut taken: Vec<&Edit> = mine_edits.iter().collect();
    let mut changed_mine: Vec<&ProseBlock> = Vec::new();
    let mut changed_other: Vec<&ProseBlock> = Vec::new();
    for theirs in &other_edits {
        if mine_edits.iter().any(|ours| ours.same_as(theirs)) {
            continue;
        }
        if mine_edits.iter().any(|ours| ours.meets(theirs)) {
            return Err(TextConflict::SameRegion);
        }
        taken.push(theirs);
        changed_other.extend(&theirs.blocks);
    }
    for ours in &mine_edits {
        if !other_edits.iter().any(|theirs| theirs.same_as(ours)) {
            changed_mine.extend(&ours.blocks);
        }
    }
    // One block put in by both, in two different edits: a move made on both sides, or
    // the same paragraph pasted at two places. Writing both edits would hold it twice.
    if changed_mine
        .iter()
        .any(|a| changed_other.iter().any(|b| same_block(a, b)))
    {
        return Err(TextConflict::SameRegion);
    }
    // A block one side put somewhere new while the other side removed or rewrote it
    // where it stood: a move against a deletion would bring back what the other deleted,
    // and a move against an edit would keep the old wording beside the new.
    let removed = |edits: &[Edit]| -> Vec<&ProseBlock> {
        edits
            .iter()
            .flat_map(|edit| &base[edit.start..edit.end])
            .collect()
    };
    let removed_by_mine = removed(&mine_edits);
    let removed_by_other = removed(&other_edits);
    let brought_back = |put: &[&ProseBlock], removed: &[&ProseBlock]| {
        put.iter().any(|a| removed.iter().any(|b| same_block(a, b)))
    };
    if brought_back(&changed_mine, &removed_by_other)
        || brought_back(&changed_other, &removed_by_mine)
    {
        return Err(TextConflict::SameRegion);
    }

    // No two edits left claim one block or one gap, so each block of the base is
    // replaced by at most one edit and each gap holds at most one insertion.
    let mut inserted: HashMap<usize, &Edit> = HashMap::new();
    let mut replacing: HashMap<usize, &Edit> = HashMap::new();
    for edit in taken {
        if edit.start == edit.end {
            inserted.insert(edit.start, edit);
        } else {
            replacing.insert(edit.start, edit);
        }
    }
    // Mine's copy of each base block mine kept, to write mine's own reading of it.
    let mine_of: HashMap<usize, usize> = lcs(base, mine).into_iter().collect();

    let mut merged = Vec::with_capacity(mine.len().max(other.len()));
    let mut at = 0;
    loop {
        if let Some(edit) = inserted.get(&at) {
            merged.extend_from_slice(&edit.blocks);
        }
        if at == base.len() {
            break;
        }
        if let Some(edit) = replacing.get(&at) {
            merged.extend_from_slice(&edit.blocks);
            at = edit.end;
        } else {
            let kept = mine_of.get(&at).map_or(&base[at], |&k| &mine[k]);
            merged.push(kept.clone());
            at += 1;
        }
    }
    Ok(merged)
}

/// Pairs `(i, j)` of a longest common subsequence of `a` and `b` (blocks compared with
/// [`same_block`]), in order. The unchanged head and tail are matched first, so an edit
/// in the middle of a long text costs a table the size of the edit; a middle too large
/// for a table is left unmatched, which only makes the merge more cautious.
fn lcs(a: &[ProseBlock], b: &[ProseBlock]) -> Vec<(usize, usize)> {
    let mut head = 0;
    while head < a.len() && head < b.len() && same_block(&a[head], &b[head]) {
        head += 1;
    }
    let mut tail = 0;
    while tail < a.len() - head
        && tail < b.len() - head
        && same_block(&a[a.len() - 1 - tail], &b[b.len() - 1 - tail])
    {
        tail += 1;
    }
    let mut pairs: Vec<(usize, usize)> = (0..head).map(|i| (i, i)).collect();
    let x = &a[head..a.len() - tail];
    let y = &b[head..b.len() - tail];
    const MAX_CELLS: usize = 4_000_000;
    if !x.is_empty() && !y.is_empty() && (x.len() + 1) * (y.len() + 1) <= MAX_CELLS {
        let width = y.len() + 1;
        let mut table = vec![0u32; (x.len() + 1) * width];
        for i in (0..x.len()).rev() {
            for j in (0..y.len()).rev() {
                table[i * width + j] = if same_block(&x[i], &y[j]) {
                    table[(i + 1) * width + j + 1] + 1
                } else {
                    table[(i + 1) * width + j].max(table[i * width + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < x.len() && j < y.len() {
            if same_block(&x[i], &y[j]) {
                pairs.push((head + i, head + j));
                i += 1;
                j += 1;
            } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    pairs.extend((0..tail).map(|k| (a.len() - tail + k, b.len() - tail + k)));
    pairs
}

// ── Footnote labels ─────────────────────────────────────────────────────────────

/// Whether a footnote label is in mine and in the other's text and not in the base.
fn footnote_labels_collide(base: &str, mine: &str, other: &str) -> bool {
    let before = footnote_labels(base);
    let theirs = footnote_labels(other);
    footnote_labels(mine)
        .difference(&before)
        .any(|label| theirs.contains(label))
}

/// Every `[^label]` in `text`, references and definitions alike.
///
/// A plain scan, not a parse: it also finds labels inside code, which can only add a
/// conflict, never hide one. A `[^` that a backslash escapes is not a reference.
fn footnote_labels(text: &str) -> BTreeSet<&str> {
    let mut out = BTreeSet::new();
    let mut from = 0;
    while let Some(found) = text[from..].find("[^") {
        let at = from + found;
        from = at + 2;
        let backslashes = text[..at].bytes().rev().take_while(|&c| c == b'\\').count();
        if backslashes % 2 == 1 {
            continue;
        }
        let rest = &text[at + 2..];
        let Some(close) = rest.find([']', '[', '\n']) else {
            break;
        };
        if rest[close..].starts_with(']') && close > 0 {
            out.insert(&rest[..close]);
        }
    }
    out
}

#[cfg(test)]
#[path = "prose_tests.rs"]
mod tests;
