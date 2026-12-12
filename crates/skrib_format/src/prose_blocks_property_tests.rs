// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What [`write_blocks`] must be true of for every list of blocks, not for the cases
//! the other tests name: what is stored reads back as what was sent, and storing the
//! same blocks again writes the same bytes.
//!
//! The texts are built from pieces chosen for where they land: every character Djot
//! gives a meaning to, at the start of a line and inside it, letters in both forms, a
//! character composing must leave alone, line breaks, and the marks of a scene break.

use proptest::prelude::*;

use super::*;
use skribisto_model::text_form::composed;

const PIECES: &[&str] = &[
    "lamp",
    "night",
    " ",
    "  ",
    "\u{e9}t\u{e9}",
    "e\u{301}te\u{301}",
    "a\u{302}\u{301}",
    // Marks of several classes, in the order they are stored in and in others: a
    // mark that does not compose before one that does, and after it.
    "e\u{326}\u{301}",
    "e\u{301}\u{326}",
    "o\u{31b}\u{323}\u{302}",
    "\u{1ebf}\u{323}",
    "\u{326}",
    "\u{2126}",
    "\u{f900}",
    "\u{2028}",
    "*",
    "_",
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
    "## ",
    "- ",
    "+ ",
    "1. ",
    "> ",
    ": ",
    "|",
    "^",
    "~",
    "+",
    "=",
    "<",
    ">",
    "\"",
    "'",
    "...",
    "--",
    "---",
    "$",
    "$`",
    "!",
    "![",
    "](",
    "[^",
    "://",
    ":a:",
    "\t",
    "\n",
    "\u{a0}",
    "* * *",
    "***",
    "{.c}",
    "{=",
    "=}",
    "%",
];

/// Atoms and locked blocks as a row gives them: read from Djot, so each is a source
/// the reader really hands out.
fn pool() -> (Vec<ProseRun>, Vec<ProseBlock>) {
    let inline = "see [a link](https://e.x/a) and `co*de` and ![pic](p.png) and \
                  note[^n] and {=marked=} and :sym: and [spanned]{.c}\n";
    let atoms = read_blocks(inline)
        .expect("readable")
        .into_iter()
        .flat_map(|block| match block {
            ProseBlock::Paragraph(runs) => runs,
            _ => Vec::new(),
        })
        .filter(|run| matches!(run, ProseRun::Atom { .. }))
        .collect::<Vec<_>>();
    assert!(atoms.len() >= 6, "the pool of atoms: {atoms:?}");
    let blocks = "- one\n- two\n\n> quoted\n\n```\ncode *x*\n```\n\n1. first\n2. second\n\n\
                  | a | b |\n\n: term\n\n  meaning\n\n* * *\n\n{.right}\naligned\n\n\
                  - [ ] task\n\n- three\n";
    let locked = read_blocks(blocks)
        .expect("readable")
        .into_iter()
        .filter(|block| matches!(block, ProseBlock::Locked { .. }))
        .collect::<Vec<_>>();
    assert!(locked.len() >= 7, "the pool of locked blocks: {locked:?}");
    (atoms, locked)
}

fn a_text() -> impl Strategy<Value = String> {
    proptest::collection::vec(proptest::sample::select(PIECES), 1..6)
        .prop_map(|pieces| pieces.concat())
}

fn a_style() -> impl Strategy<Value = DjotInlineStyle> {
    (
        prop::bool::weighted(0.25),
        prop::bool::weighted(0.25),
        prop::bool::weighted(0.1),
        prop::bool::weighted(0.1),
        prop::bool::weighted(0.1),
        prop::bool::weighted(0.1),
    )
        .prop_map(
            |(bold, italic, underline, strikethrough, superscript, subscript)| DjotInlineStyle {
                bold,
                italic,
                underline,
                strikethrough,
                superscript,
                subscript,
            },
        )
}

fn a_run() -> impl Strategy<Value = ProseRun> {
    let (atoms, _) = pool();
    prop_oneof![
        6 => (a_text(), a_style()).prop_map(|(text, style)| ProseRun::Text { text, style }),
        1 => proptest::sample::select(atoms),
    ]
}

fn a_block() -> impl Strategy<Value = ProseBlock> {
    let (_, locked) = pool();
    let runs = || proptest::collection::vec(a_run(), 1..4);
    prop_oneof![
        6 => runs().prop_map(ProseBlock::Paragraph),
        2 => (1u8..=6, runs()).prop_map(|(level, runs)| ProseBlock::Heading { level, runs }),
        2 => proptest::sample::select(locked),
        1 => proptest::sample::select(vec!["* * *", "***", "#", "\u{2042}"]).prop_map(|mark| {
            ProseBlock::Paragraph(vec![ProseRun::Text {
                text: mark.to_string(),
                style: DjotInlineStyle::default(),
            }])
        }),
    ]
}

fn some_blocks() -> impl Strategy<Value = Vec<ProseBlock>> {
    proptest::collection::vec(a_block(), 0..6)
}

/// `blocks` with the text of their runs composed, in the canonical form: what a row
/// written afresh from them holds.
fn as_stored(blocks: &[ProseBlock]) -> Vec<ProseBlock> {
    let runs = |runs: &[ProseRun]| -> Vec<ProseRun> {
        runs.iter()
            .map(|run| match run {
                ProseRun::Text { text, style } => ProseRun::Text {
                    text: composed(text).into_owned(),
                    style: *style,
                },
                atom => atom.clone(),
            })
            .collect()
    };
    let composed_blocks: Vec<ProseBlock> = canonical(blocks)
        .iter()
        .map(|block| match block {
            ProseBlock::Paragraph(r) => ProseBlock::Paragraph(runs(r)),
            ProseBlock::Heading { level, runs: r } => ProseBlock::Heading {
                level: *level,
                runs: runs(r),
            },
            locked => locked.clone(),
        })
        .collect();
    canonical(&composed_blocks)
}

/// Whether `read`, the blocks a row reads back in, holds what `expected` says, the
/// blocks sent as a row stores them, where the two lists differ in the two ways a
/// write says they may:
///
/// * a paragraph holding nothing but a scene-break mark reads back as a locked block
///   whose source is that mark as Djot spells it: the mark's own characters, each one
///   that Djot gives a meaning to with a backslash before it, and nothing else;
/// * lists Djot reads as one read back as one locked block whose source is every
///   byte of each, in order, with one blank line between them.
///
/// Everything else is the same block. Says what differs, or nothing.
fn differs_only_as_said(read: &[ProseBlock], expected: &[ProseBlock]) -> Option<String> {
    let mut at = 0;
    for block in read {
        let Some(wanted) = expected.get(at) else {
            return Some(format!("a block more than was sent: {block:?}"));
        };
        if block == wanted {
            at += 1;
            continue;
        }
        let ProseBlock::Locked { source, .. } = block else {
            return Some(format!("{block:?} for {wanted:?}"));
        };
        match wanted {
            ProseBlock::Paragraph(runs) => {
                let [ProseRun::Text { text, .. }] = runs.as_slice() else {
                    return Some(format!("{block:?} for {wanted:?}"));
                };
                // The mark, character for character, with only backslashes put in,
                // each before a character of the mark.
                let mut typed = text.chars().peekable();
                let mut spelled = source.chars();
                while let Some(c) = spelled.next() {
                    let c = if c == '\\' && typed.peek() != Some(&'\\') {
                        match spelled.next() {
                            Some(escaped) => escaped,
                            None => return Some(format!("{source:?} ends with a backslash")),
                        }
                    } else {
                        c
                    };
                    if typed.next() != Some(c) {
                        return Some(format!("{source:?} is not the mark {text:?}"));
                    }
                }
                if typed.next().is_some() {
                    return Some(format!("{source:?} is less than the mark {text:?}"));
                }
                at += 1;
            }
            ProseBlock::Locked { .. } => {
                // As many of the lists sent as make up this one, byte for byte.
                let mut joined = String::new();
                loop {
                    let Some(ProseBlock::Locked { source: part, .. }) = expected.get(at) else {
                        return Some(format!("{source:?} is not the lists sent, joined"));
                    };
                    if !joined.is_empty() {
                        joined.push_str("\n\n");
                    }
                    joined.push_str(part);
                    at += 1;
                    if joined == *source {
                        break;
                    }
                    if !source.starts_with(&joined) {
                        return Some(format!("{source:?} is not {joined:?}"));
                    }
                }
            }
            ProseBlock::Heading { .. } => return Some(format!("{block:?} for {wanted:?}")),
        }
    }
    (at != expected.len())
        .then(|| format!("{} blocks sent are not in the row", expected.len() - at))
}

/// The properties, for `blocks` written over a row holding `stored`. `Ok(None)` when
/// the write is refused, which stores nothing.
fn check_a_write(
    stored: &str,
    blocks: &[ProseBlock],
) -> Result<Option<WrittenBlocks>, TestCaseError> {
    let written = match write_blocks_reporting(stored, blocks) {
        Ok(written) => written,
        Err(ProseError::NotWritable { .. }) => return Ok(None),
        Err(refused) => {
            return Err(TestCaseError::fail(format!(
                "no text here is nested deep: {refused}"
            )));
        }
    };
    prop_assert!(
        crate::djot_depth::check(&written.djot).is_ok(),
        "a load refuses what was stored: {:?}",
        written.djot
    );
    let read = read_blocks(&written.djot).expect("what was stored is read");
    if !written.differs() {
        prop_assert_eq!(
            &read,
            &blocks.to_vec(),
            "said to be the blocks sent, stored as {:?}",
            written.djot
        );
    }
    let expected = as_stored(blocks);
    if written.joined == 0 && written.breaks == 0 {
        prop_assert_eq!(&read, &expected, "stored as {:?}", written.djot);
    } else {
        prop_assert_eq!(
            differs_only_as_said(&read, &expected),
            None,
            "stored as {:?}",
            written.djot
        );
        prop_assert!(read.len() <= expected.len());
    }
    // The same blocks sent again, by a caller that did not read the row first.
    let again = write_blocks_reporting(&written.djot, blocks);
    prop_assert_eq!(
        again.as_ref().map(|w| w.djot.as_str()).ok(),
        Some(written.djot.as_str()),
        "a second store of the same blocks"
    );
    // The row's own blocks, sent back by a caller that did.
    let back = write_blocks(&written.djot, &read).ok();
    prop_assert_eq!(
        back.as_deref(),
        Some(written.djot.as_str()),
        "a store of the blocks read back"
    );
    Ok(Some(written))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 3000, ..ProptestConfig::default() })]

    #[test]
    fn blocks_written_afresh_read_back_and_settle(blocks in some_blocks()) {
        check_a_write("", &blocks)?;
    }

    /// A row that holds a text, then an edit of it: blocks taken out of the middle and
    /// others put there, as a writer's change is.
    #[test]
    fn an_edit_of_a_row_reads_back_and_settles(
        first in some_blocks(),
        put_in in some_blocks(),
        from in 0usize..6,
        taken in 0usize..3,
    ) {
        let Some(written) = check_a_write("", &first)? else {
            return Ok(());
        };
        let held = read_blocks(&written.djot).expect("read");
        let from = from.min(held.len());
        let to = (from + taken).min(held.len());
        let mut edited = held[..from].to_vec();
        edited.extend(put_in);
        edited.extend_from_slice(&held[to..]);
        check_a_write(&written.djot, &edited)?;
    }
}

/// How many of the generated writes are refused: the properties above say nothing of
/// a write that stores nothing, so they are worth what this share leaves.
#[test]
fn most_generated_writes_are_stored() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
    let mut runner = TestRunner::new_with_rng(
        Config::default(),
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let (mut stored, mut refused, mut differing) = (0, 0, 0);
    for _ in 0..2000 {
        let blocks = some_blocks()
            .new_tree(&mut runner)
            .expect("a value")
            .current();
        match write_blocks_reporting("", &blocks) {
            Ok(written) => {
                stored += 1;
                differing += usize::from(written.differs());
            }
            Err(_) => refused += 1,
        }
    }
    assert!(stored >= 9 * refused, "{stored} stored, {refused} refused");
    assert!(
        differing > 50,
        "{differing} of {stored} differ from what was sent"
    );
}
