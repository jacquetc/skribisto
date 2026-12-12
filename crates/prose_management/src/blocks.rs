// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Hand-written: the DTO shapes of a prose document and `skrib_format::prose_blocks`'
//! own, one into the other, plus the role and counting-method vocabularies.
//!
//! The DTO enums are what the manifest can declare (a default `Empty` variant, flat
//! style flags, an `i64` level); the conversion keeps the use cases free of that shape.

use anyhow::{Result, bail};
use common::entities::ContentRole;
use skrib_format::convert::DjotInlineStyle;
use skrib_format::prose_blocks::{ProseBlock as Block, ProseRun as Run};
use skribisto_model::counting::CountingMethodSetting;

use crate::{CountingMethod, ProseBlock, ProseDocument, ProseRole, ProseRun};

/// The content role a prose role names.
pub(crate) fn content_role(role: &ProseRole) -> ContentRole {
    match role {
        ProseRole::SceneText => ContentRole::SceneText,
        ProseRole::NoteText => ContentRole::NoteText,
        ProseRole::SynopsisText => ContentRole::SynopsisText,
        ProseRole::EpigraphText => ContentRole::EpigraphText,
        ProseRole::ParatextText => ContentRole::ParatextText,
        ProseRole::ScratchpadText => ContentRole::ScratchpadText,
    }
}

pub(crate) fn counting_setting(method: &CountingMethod) -> CountingMethodSetting {
    match method {
        CountingMethod::Auto => CountingMethodSetting::Auto,
        CountingMethod::Whitespace => CountingMethodSetting::Whitespace,
        CountingMethod::UnicodeWords => CountingMethodSetting::UnicodeWords,
        CountingMethod::CjkHybrid => CountingMethodSetting::CjkHybrid,
    }
}

/// Blocks read from a row, as the DTO document.
pub(crate) fn to_document(blocks: Vec<Block>) -> ProseDocument {
    ProseDocument::Blocks(blocks.into_iter().map(to_block).collect())
}

fn to_block(block: Block) -> ProseBlock {
    match block {
        Block::Paragraph(runs) => ProseBlock::Paragraph {
            runs: runs.into_iter().map(to_run).collect(),
        },
        Block::Heading { level, runs } => ProseBlock::Heading {
            level: i64::from(level),
            runs: runs.into_iter().map(to_run).collect(),
        },
        Block::Locked { source, summary } => ProseBlock::Locked { source, summary },
    }
}

fn to_run(run: Run) -> ProseRun {
    match run {
        Run::Text { text, style } => ProseRun::Text {
            text,
            bold: style.bold,
            italic: style.italic,
            underline: style.underline,
            strikethrough: style.strikethrough,
            superscript: style.superscript,
            subscript: style.subscript,
        },
        Run::Atom { source, display } => ProseRun::Atom { source, display },
    }
}

/// The DTO document as blocks to write. `Empty` runs and blocks are dropped, as an empty
/// run is; a heading level outside 1 to 6 is refused rather than guessed at.
pub(crate) fn from_document(document: &ProseDocument) -> Result<Vec<Block>> {
    let blocks = match document {
        ProseDocument::Empty => return Ok(Vec::new()),
        ProseDocument::Blocks(blocks) => blocks,
    };
    let mut out = Vec::with_capacity(blocks.len());
    for (index, block) in blocks.iter().enumerate() {
        match block {
            ProseBlock::Empty => {}
            ProseBlock::Paragraph { runs } => out.push(Block::Paragraph(from_runs(runs))),
            ProseBlock::Heading { level, runs } => {
                let Some(level) = u8::try_from(*level).ok().filter(|l| (1..=6).contains(l)) else {
                    bail!("block {index}: a heading's level is 1 to 6, not {level}");
                };
                out.push(Block::Heading {
                    level,
                    runs: from_runs(runs),
                });
            }
            ProseBlock::Locked { source, summary } => out.push(Block::Locked {
                source: source.clone(),
                summary: summary.clone(),
            }),
        }
    }
    Ok(out)
}

fn from_runs(runs: &[ProseRun]) -> Vec<Run> {
    runs.iter()
        .filter_map(|run| match run {
            ProseRun::Empty => None,
            ProseRun::Text {
                text,
                bold,
                italic,
                underline,
                strikethrough,
                superscript,
                subscript,
            } => Some(Run::Text {
                text: text.clone(),
                style: DjotInlineStyle {
                    bold: *bold,
                    italic: *italic,
                    underline: *underline,
                    strikethrough: *strikethrough,
                    superscript: *superscript,
                    subscript: *subscript,
                },
            }),
            ProseRun::Atom { source, display } => Some(Run::Atom {
                source: source.clone(),
                display: display.clone(),
            }),
        })
        .collect()
}
