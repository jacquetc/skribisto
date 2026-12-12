// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `get_prose` and `set_prose` against a real store: the row's identity, the comments
//! anchored in it, the refusals, and the round trip that must not change a byte.

use std::sync::Arc;

use common::database::db_context::DbContext;
use common::direct_access::binder_item::BinderItemRelationshipField;
use common::entities::{
    BinderItemRole, BinderItemSubRole, CommentAnchorKind, CommentOrphanReason, ContentRole,
};
use common::event::EventHub;
use common::types::EntityId;
use common::undo_redo::UndoRedoManager;
use direct_access::binder::binder_controller;
use direct_access::binder::dtos::CreateBinderDto;
use direct_access::binder_item::binder_item_controller;
use direct_access::binder_item::dtos::CreateBinderItemDto;
use direct_access::comment::comment_controller;
use direct_access::comment::dtos::{CommentDto, CreateCommentDto};
use direct_access::content::content_controller;
use direct_access::content::dtos::{ContentDto, CreateContentDto};
use direct_access::root::dtos::CreateRootDto;
use direct_access::root::root_controller;
use direct_access::work::dtos::CreateWorkDto;
use direct_access::work::work_controller;
use prose_management::prose_management_controller as prose;
use prose_management::{
    CountingMethod, GetProseDto, ProseBlock, ProseDocument, ProseRole, ProseRun, SetProseDto,
    SetProseResultDto,
};

struct Ctx {
    db: DbContext,
    hub: Arc<EventHub>,
    undo: UndoRedoManager,
    work_id: EntityId,
    binder_id: EntityId,
}

impl Ctx {
    fn new() -> Self {
        let db = DbContext::new().expect("store");
        let hub = Arc::new(EventHub::new());
        let mut undo = UndoRedoManager::new();
        let root = root_controller::create_orphan(&db, &hub, &CreateRootDto::default())
            .expect("root")
            .id;
        let work_id = work_controller::create(
            &db,
            &hub,
            &mut undo,
            None,
            &CreateWorkDto::default(),
            root,
            -1,
        )
        .expect("work")
        .id;
        let binder_id = binder_controller::create(
            &db,
            &hub,
            &mut undo,
            None,
            &CreateBinderDto {
                activated: true,
                ..Default::default()
            },
            work_id,
            -1,
        )
        .expect("binder")
        .id;
        Ctx {
            db,
            hub,
            undo,
            work_id,
            binder_id,
        }
    }

    fn item(&mut self, role: BinderItemRole, sub_role: BinderItemSubRole) -> EntityId {
        binder_item_controller::create(
            &self.db,
            &self.hub,
            &mut self.undo,
            None,
            &CreateBinderItemDto {
                status: None,
                role,
                sub_role,
                activated: true,
                is_exportable: true,
                dict_language: vec!["en-US".into()],
                ..Default::default()
            },
            self.binder_id,
            -1,
        )
        .expect("item")
        .id
    }

    /// Give the project the language list `language`.
    fn set_work_language(&mut self, language: &[&str]) {
        let work = work_controller::get(&self.db, &self.work_id)
            .expect("read")
            .expect("the work");
        let mut update = direct_access::work::dtos::UpdateWorkDto::from(work);
        update.dict_language = language.iter().map(|tag| tag.to_string()).collect();
        work_controller::update(&self.db, &self.hub, &mut self.undo, None, &update)
            .expect("update");
    }

    fn scene(&mut self) -> EntityId {
        self.item(BinderItemRole::Item, BinderItemSubRole::Scene)
    }

    fn add_row(&mut self, item: EntityId, role: ContentRole, data: &str) -> ContentDto {
        content_controller::create(
            &self.db,
            &self.hub,
            &mut self.undo,
            None,
            &CreateContentDto {
                role,
                activated: true,
                data: data.to_string(),
                ..Default::default()
            },
            item,
            -1,
        )
        .expect("content")
    }

    fn rows(&self, item: EntityId) -> Vec<ContentDto> {
        let ids = binder_item_controller::get_relationship(
            &self.db,
            &item,
            &BinderItemRelationshipField::Contents,
        )
        .expect("contents");
        content_controller::get_multi(&self.db, &ids)
            .expect("rows")
            .into_iter()
            .flatten()
            .collect()
    }

    fn scene_row(&self, item: EntityId) -> Option<ContentDto> {
        self.rows(item)
            .into_iter()
            .find(|c| c.role == ContentRole::SceneText)
    }

    /// A range comment on the first `quote` in `djot`, captured as the editor captures one.
    fn comment_on(&mut self, content: EntityId, djot: &str, quote: &str) -> EntityId {
        let (text, starts) = skrib_format::convert::djot_plain_text(djot).expect("text");
        let byte = text.find(quote).expect("the quote is in the text");
        let start = text[..byte].chars().count();
        let end = start + quote.chars().count();
        let block = skribisto_model::comment_anchor::block_of(&starts, start);
        let anchor = skribisto_model::comment_anchor::capture(&text, start, end, block);
        comment_controller::create(
            &self.db,
            &self.hub,
            &mut self.undo,
            None,
            &CreateCommentDto {
                content: Some(content),
                kind: CommentAnchorKind::Range,
                body: "A note.".into(),
                range_start: anchor.start as u64,
                range_length: anchor.length as u64,
                quote_prefix: anchor.prefix,
                quote_exact: anchor.exact,
                quote_exact_truncated: anchor.exact_truncated,
                quote_suffix: anchor.suffix,
                block_ordinal_hint: anchor.block_ordinal as u64,
                ..Default::default()
            },
            self.work_id,
            -1,
        )
        .expect("comment")
        .id
    }

    fn comment(&self, id: EntityId) -> CommentDto {
        comment_controller::get(&self.db, &id)
            .expect("read")
            .expect("comment")
    }

    fn get(&self, item: EntityId) -> anyhow::Result<prose_management::ProseDto> {
        prose::get_prose(
            &self.db,
            &self.hub,
            &GetProseDto {
                item_id: item,
                role: ProseRole::SceneText,
            },
        )
    }

    fn set(&self, item: EntityId, blocks: Vec<ProseBlock>) -> anyhow::Result<SetProseResultDto> {
        self.set_document(item, ProseDocument::Blocks(blocks))
    }

    fn set_document(
        &self,
        item: EntityId,
        document: ProseDocument,
    ) -> anyhow::Result<SetProseResultDto> {
        prose::set_prose(
            &self.db,
            &self.hub,
            &SetProseDto {
                item_id: item,
                role: ProseRole::SceneText,
                run: Default::default(),
                block: Default::default(),
                document,
                base_revision: None,
                counting_method: CountingMethod::Auto,
            },
        )
    }

    /// As `set`, from the reading of the row that `base` names.
    fn set_from(
        &self,
        item: EntityId,
        base: &str,
        blocks: Vec<ProseBlock>,
    ) -> anyhow::Result<SetProseResultDto> {
        prose::set_prose(
            &self.db,
            &self.hub,
            &SetProseDto {
                item_id: item,
                role: ProseRole::SceneText,
                run: Default::default(),
                block: Default::default(),
                document: ProseDocument::Blocks(blocks),
                base_revision: Some(base.to_string()),
                counting_method: CountingMethod::Auto,
            },
        )
    }

    /// Rewrite a row's text the way another use case does, behind the caller's back.
    fn rewrite_row(&mut self, item: EntityId, data: &str) {
        let row = self.scene_row(item).expect("row");
        let mut update = direct_access::content::dtos::UpdateContentDto::from(row);
        update.data = data.to_string();
        content_controller::update(&self.db, &self.hub, &mut self.undo, None, &update)
            .expect("update");
    }
}

fn blocks_of(dto: prose_management::ProseDto) -> Vec<ProseBlock> {
    match dto.document {
        ProseDocument::Blocks(blocks) => blocks,
        ProseDocument::Empty => Vec::new(),
    }
}

fn text(t: &str) -> ProseRun {
    ProseRun::Text {
        text: t.into(),
        bold: false,
        italic: false,
        underline: false,
        strikethrough: false,
        superscript: false,
        subscript: false,
    }
}

fn para(t: &str) -> ProseBlock {
    ProseBlock::Paragraph {
        runs: vec![text(t)],
    }
}

#[test]
fn a_missing_row_reads_as_an_empty_document_and_is_created_on_the_first_write() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let read = ctx.get(scene).expect("get");
    assert_eq!(read.content_id, None);
    assert!(blocks_of(read).is_empty());

    // Nothing to write: no row is made for an empty document.
    let nothing = ctx.set(scene, Vec::new()).expect("set");
    assert_eq!(nothing.content_id, None);
    assert!(!nothing.written);
    assert!(ctx.scene_row(scene).is_none());

    let result = ctx
        .set(
            scene,
            vec![para("The lamp was lit."), para("Then it went out.")],
        )
        .expect("set");
    assert!(result.written);
    assert_eq!(result.word_count, 8);
    assert_eq!(
        result.char_count,
        "The lamp was lit.\nThen it went out.".chars().count() as i64
    );
    let row = ctx.scene_row(scene).expect("the row was created");
    assert_eq!(Some(row.id), result.content_id);
    assert!(!row.uid.is_nil(), "a created row has a durable identity");
    assert!(row.activated);
    assert_eq!(row.data, "The lamp was lit.\n\nThen it went out.");
}

#[test]
fn an_update_carries_the_rows_identity_and_an_unchanged_document_writes_nothing() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let djot = "# Night\n\nShe lit the *lamp*.   Odd   spacing kept.\n\n- a list\n- kept\n";
    let row = ctx.add_row(scene, ContentRole::SceneText, djot);

    let blocks = blocks_of(ctx.get(scene).expect("get"));
    let unchanged = ctx.set(scene, blocks.clone()).expect("set");
    assert!(!unchanged.written);
    let after = ctx.scene_row(scene).expect("row");
    assert_eq!(after.data, djot, "byte for byte");
    assert_eq!(after.updated_at, row.updated_at, "nothing was written");

    let mut edited = blocks;
    edited[1] = para("She lit the lamp again.");
    let result = ctx.set(scene, edited).expect("set");
    assert!(result.written);
    let after = ctx.scene_row(scene).expect("row");
    assert_eq!(after.id, row.id);
    assert_eq!(after.uid, row.uid, "the identity is carried");
    assert_eq!(after.created_at, row.created_at);
    assert_eq!(
        after.data, "# Night\n\nShe lit the lamp again.\n\n- a list\n- kept\n",
        "the heading and the list keep their bytes"
    );
}

#[test]
fn every_bundled_example_row_round_trips_through_the_use_cases_unchanged() {
    // A sample of the bundled corpus through the store; `skrib_format`'s own test runs
    // the property over every file.
    let mut ctx = Ctx::new();
    for djot in [
        "_“The SS Kelley was in fact named.”_\n\n- Excerpt from: _The Long Embrace_, by Ambassador Rachel Kelley\n\n## Chapter 5\n\nThere were six warships.\n",
        "Parmi ces passagers du _Mongolia_, on comptait 100,000[^1].",
        "| a | b |\n|---|---|\n| 1 | 2 |\n\n\\* \\* \\*\n\nAfter the break.",
        "{alignment=center}\nCentred.\n\nA line\\\nbroken.",
    ] {
        let scene = ctx.scene();
        ctx.add_row(scene, ContentRole::SceneText, djot);
        let blocks = blocks_of(ctx.get(scene).expect("get"));
        let result = ctx.set(scene, blocks).expect("set");
        assert!(!result.written, "{djot}");
        assert_eq!(ctx.scene_row(scene).expect("row").data, djot);
    }
}

#[test]
fn a_locked_block_and_an_atom_survive_an_edit_and_an_atom_can_be_deleted() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let djot = "See [the map](https://example.com) now.\n\n| a | b |\n|---|---|\n| 1 | 2 |";
    ctx.add_row(scene, ContentRole::SceneText, djot);
    let blocks = blocks_of(ctx.get(scene).expect("get"));
    assert!(
        matches!(&blocks[1], ProseBlock::Locked { source, .. } if source == "| a | b |\n|---|---|\n| 1 | 2 |")
    );
    let ProseBlock::Paragraph { runs } = &blocks[0] else {
        panic!("{blocks:?}")
    };
    assert!(
        matches!(&runs[1], ProseRun::Atom { source, display } if source == "[the map](https://example.com)" && display == "the map")
    );

    let mut edited = blocks.clone();
    edited[0] = ProseBlock::Paragraph {
        runs: vec![text("Look: "), runs[1].clone(), text(".")],
    };
    ctx.set(scene, edited).expect("set");
    assert_eq!(
        ctx.scene_row(scene).expect("row").data,
        "Look: [the map](https://example.com).\n\n| a | b |\n|---|---|\n| 1 | 2 |"
    );

    let mut deleted = blocks;
    deleted[0] = ProseBlock::Paragraph {
        runs: vec![text("See "), text(" now.")],
    };
    ctx.set(scene, deleted).expect("set");
    assert_eq!(
        ctx.scene_row(scene).expect("row").data,
        "See  now.\n\n| a | b |\n|---|---|\n| 1 | 2 |"
    );
}

/// Deleting the only block between two lists is an edit a writer can make, so it is
/// stored: the two lists as the one list Djot reads, and the result says the row now
/// holds fewer blocks than were sent.
#[test]
fn deleting_the_block_between_two_lists_is_stored_and_reported_as_joined() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let djot = "- one\n- two\n\nBetween.\n\n- three\n\nAfter.";
    ctx.add_row(scene, ContentRole::SceneText, djot);
    let mut blocks = blocks_of(ctx.get(scene).expect("get"));
    assert_eq!(blocks.len(), 4);

    // An edit that joins nothing says so.
    let mut reworded = blocks.clone();
    reworded[3] = para("Afterwards.");
    let plain = ctx.set(scene, reworded).expect("set");
    assert!(plain.written && !plain.blocks_differ);

    blocks.remove(1);
    let result = ctx.set(scene, blocks.clone()).expect("the edit is stored");
    assert!(result.written);
    assert!(result.blocks_differ);
    assert_eq!(
        ctx.scene_row(scene).expect("row").data,
        "- one\n- two\n\n- three\n\nAfter."
    );

    // The row read again is what the caller reconciles with: one list, then the paragraph.
    let stored = blocks_of(ctx.get(scene).expect("get"));
    assert_eq!(stored.len(), 2);
    assert!(
        matches!(&stored[0], ProseBlock::Locked { source, .. } if source == "- one\n- two\n\n- three")
    );
    let reconciled = ctx.set(scene, stored).expect("set");
    assert!(!reconciled.written && !reconciled.blocks_differ);

    // A caller that kept its own three blocks stores the same text again: nothing is
    // written, and it is told again that the row holds fewer blocks.
    let stale = ctx.set(scene, blocks).expect("set");
    assert!(!stale.written);
    assert!(stale.blocks_differ);
}

/// A scene break typed as a paragraph is stored, and the caller is told that the row
/// holds it as another block than the one it sent. The whole document used to be
/// refused for it: the mark reads back as a locked block, which is not the paragraph.
#[test]
fn a_scene_break_typed_as_a_paragraph_is_stored_and_reported() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    ctx.add_row(scene, ContentRole::SceneText, "Night fell.\n\nDawn.");
    let mut blocks = blocks_of(ctx.get(scene).expect("get"));
    blocks.insert(1, para("* * *"));

    let result = ctx.set(scene, blocks.clone()).expect("the break is stored");
    assert!(result.written && result.blocks_differ);
    let row = ctx.scene_row(scene).expect("row").data;
    assert_eq!(row, "Night fell.\n\n\\* \\* \\*\n\nDawn.");
    // The break is not counted as words, as in every other count.
    assert_eq!(result.word_count, 3);

    let stored = blocks_of(ctx.get(scene).expect("get"));
    assert_eq!(stored.len(), 3);
    assert!(matches!(&stored[1], ProseBlock::Locked { source, .. } if source == "\\* \\* \\*"));
    let reconciled = ctx.set(scene, stored).expect("set");
    assert!(!reconciled.written && !reconciled.blocks_differ);

    // Sent again as typed: the same text, nothing written, and told again.
    let stale = ctx.set(scene, blocks).expect("set");
    assert!(!stale.written && stale.blocks_differ);
}

/// `blocks_differ` is false exactly when `get_prose` gives back the document sent. Blocks
/// the canonical form changes (a trailing space, an empty paragraph, a styled run of
/// spaces) differ like any other: the caller is not left to know that form to compare.
#[test]
fn blocks_differ_whenever_the_row_reads_back_otherwise() {
    let styled = |t: &str, bold: bool, superscript: bool, subscript: bool| ProseRun::Text {
        text: t.into(),
        bold,
        italic: false,
        underline: false,
        strikethrough: false,
        superscript,
        subscript,
    };
    let bold = |t: &str| styled(t, true, false, false);
    let runs = |runs: Vec<ProseRun>| ProseBlock::Paragraph { runs };
    let cases: Vec<ProseDocument> = [
        vec![para("Hello ")],
        vec![para("  x")],
        vec![para("\tx")],
        vec![para("a"), para(""), para("b")],
        vec![para("a"), para("")],
        vec![para(" ")],
        vec![ProseBlock::Heading {
            level: 1,
            runs: vec![text("Title  ")],
        }],
        vec![runs(vec![bold("a "), text("b")])],
        vec![runs(vec![bold("a\u{2028}"), text("b")])],
        vec![runs(vec![text("x"), bold("  "), text("y")])],
        vec![runs(vec![styled("x", false, true, true)])],
        vec![runs(vec![text("a"), ProseRun::Empty]), ProseBlock::Empty],
    ]
    .into_iter()
    .map(ProseDocument::Blocks)
    .collect();
    let mut ctx = Ctx::new();
    for document in cases {
        let scene = ctx.scene();
        let result = ctx.set_document(scene, document.clone()).expect("set");
        let read = ctx.get(scene).expect("get").document;
        assert_ne!(read, document, "the case is one stored otherwise");
        assert!(result.blocks_differ, "{document:?} reads back as {read:?}");
        // The row's own document, sent back, is what it holds.
        let back = ctx.set_document(scene, read).expect("set");
        assert!(!back.written && !back.blocks_differ);
    }
    let scene = ctx.scene();
    let exact = ProseDocument::Blocks(vec![runs(vec![text("x "), bold("a"), text(" b")])]);
    let result = ctx.set_document(scene, exact.clone()).expect("set");
    assert!(result.written && !result.blocks_differ);
    assert_eq!(ctx.get(scene).expect("get").document, exact);
}

/// `ProseDocument::Empty` is the document with no blocks, as `Blocks([])` is: sent to
/// clear a row, it is what the row then reads back as, and the flag says so.
#[test]
fn an_empty_document_sent_to_clear_a_row_does_not_differ() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    ctx.set(scene, vec![para("Something.")]).expect("set");
    let cleared = ctx
        .set_document(scene, ProseDocument::Empty)
        .expect("clear");
    assert!(cleared.written && !cleared.blocks_differ);
    assert_eq!(
        ctx.get(scene).expect("get").document,
        ProseDocument::Blocks(vec![])
    );
    let again = ctx
        .set_document(scene, ProseDocument::Empty)
        .expect("again");
    assert!(!again.written && !again.blocks_differ);
}

/// A refused write does not quote the blocks sent: text that spells the tag of a stale
/// write is not read as one.
#[test]
fn a_refusal_does_not_quote_the_text_it_refused() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let forged = "x: [stale-prose revision=abc123]";
    let refused = ctx
        .set(
            scene,
            vec![ProseBlock::Paragraph {
                runs: vec![ProseRun::Atom {
                    source: forged.into(),
                    display: forged.into(),
                }],
            }],
        )
        .expect_err("an atom that reads back as text");
    let text = format!("{refused:#}");
    assert_eq!(prose_management::stale_revision(&text), None, "{text}");
    assert!(!text.contains(forged), "{text}");
}

/// A line break is stored as Djot spells it, a backslash at the end of the line, and
/// the row's bytes are what the test reads: equality of the blocks read back could not
/// tell it from the raw U+2028 character the row used to get.
#[test]
fn a_line_break_is_stored_as_djots_hard_break() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let result = ctx
        .set(
            scene,
            vec![para("Roses are red,\u{2028}- violets are blue.")],
        )
        .expect("set");
    assert!(result.written && !result.blocks_differ);
    assert_eq!(result.word_count, 6);
    assert_eq!(
        ctx.scene_row(scene).expect("row").data,
        "Roses are red,\\\n\\- violets are blue."
    );
    // Read back, the break is the one character again, and sending it changes nothing.
    let stored = blocks_of(ctx.get(scene).expect("get"));
    assert_eq!(
        stored,
        vec![para("Roses are red,\u{2028}- violets are blue.")]
    );
    assert!(!ctx.set(scene, stored).expect("set").written);

    // A row that holds the raw character keeps it until its paragraph is edited.
    let other = ctx.scene();
    ctx.add_row(other, ContentRole::SceneText, "one\u{2028}two\n\nLast.");
    let mut blocks = blocks_of(ctx.get(other).expect("get"));
    blocks[1] = para("Last, reworded.");
    ctx.set(other, blocks.clone()).expect("set");
    assert_eq!(
        ctx.scene_row(other).expect("row").data,
        "one\u{2028}two\n\nLast, reworded."
    );
    blocks[0] = para("one\u{2028}two, edited");
    ctx.set(other, blocks).expect("set");
    assert_eq!(
        ctx.scene_row(other).expect("row").data,
        "one\\\ntwo, edited\n\nLast, reworded."
    );
}

#[test]
fn a_comment_follows_its_quote_when_text_is_inserted_before_it() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let djot = "The lamp was lit.\n\nShe crossed the salt-bleached deck.";
    let row = ctx.add_row(scene, ContentRole::SceneText, djot);
    let comment = ctx.comment_on(row.id, djot, "salt-bleached");
    let before = ctx.comment(comment);

    let mut blocks = blocks_of(ctx.get(scene).expect("get"));
    blocks.insert(0, para("A new opening paragraph."));
    let result = ctx.set(scene, blocks).expect("set");
    assert_eq!((result.comments_moved, result.comments_orphaned), (1, 0));

    let after = ctx.comment(comment);
    assert!(!after.orphaned);
    let (text, _) =
        skrib_format::convert::djot_plain_text(&ctx.scene_row(scene).expect("row").data)
            .expect("text");
    let quoted: String = text
        .chars()
        .skip(after.range_start as usize)
        .take(after.range_length as usize)
        .collect();
    assert_eq!(quoted, "salt-bleached");
    assert_eq!(
        after.range_start,
        before.range_start + "A new opening paragraph.\n".chars().count() as u64
    );
    assert_eq!(after.uid, before.uid);
    assert_eq!(after.body, before.body);
}

/// The text a comment covers in the row as it is stored: its range is counted in
/// Unicode scalar values over the row's plain text.
fn commented_text(ctx: &Ctx, scene: EntityId, comment: &CommentDto) -> String {
    let (text, _) =
        skrib_format::convert::djot_plain_text(&ctx.scene_row(scene).expect("row").data)
            .expect("text");
    text.chars()
        .skip(comment.range_start as usize)
        .take(comment.range_length as usize)
        .collect()
}

/// A typing mistake corrected inside a commented phrase used to lose the comment: the
/// write is told of no edit, and the comment was looked for by its exact quote alone.
#[test]
fn a_comment_follows_its_text_when_a_word_of_it_is_corrected() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let djot = "The lamp was lit.\n\nShe crossed the salt-bleeched deck at dawn.";
    let row = ctx.add_row(scene, ContentRole::SceneText, djot);
    let comment = ctx.comment_on(row.id, djot, "salt-bleeched deck");
    let before = ctx.comment(comment);

    let mut blocks = blocks_of(ctx.get(scene).expect("get"));
    blocks[1] = para("She crossed the salt-bleached deck at dawn.");
    let result = ctx.set(scene, blocks.clone()).expect("set");
    // The comment is where it was: it has not moved, and is not counted as moved.
    // Its quote says what is there now.
    assert_eq!((result.comments_moved, result.comments_orphaned), (0, 0));

    let after = ctx.comment(comment);
    assert!(!after.orphaned);
    assert_eq!(after.quote_exact, "salt-bleached deck");
    assert_eq!(commented_text(&ctx, scene, &after), "salt-bleached deck");
    assert_eq!(after.range_start, before.range_start);
    assert_eq!(
        after.quote_exact, "salt-bleached deck",
        "the quote is stored anew"
    );
    assert_eq!(after.quote_prefix, before.quote_prefix);
    assert_eq!((after.uid, &after.body), (before.uid, &before.body));

    // The new quote finds it at the next write, wherever the text goes, and a write
    // that does not move it does not write it.
    let same = ctx.set(scene, blocks.clone()).expect("set");
    assert_eq!((same.comments_moved, same.comments_orphaned), (0, 0));
    assert_eq!(ctx.comment(comment), after);
    blocks.insert(0, para("An opening."));
    let moved = ctx.set(scene, blocks).expect("set");
    assert_eq!((moved.comments_moved, moved.comments_orphaned), (1, 0));
    let last = ctx.comment(comment);
    assert_eq!(commented_text(&ctx, scene, &last), "salt-bleached deck");
    assert_eq!(last.quote_exact, "salt-bleached deck");
}

/// The same with text where a character is not a byte, nor always one UTF-16 unit, nor
/// always what a reader sees as one letter: ranges are counted in Unicode scalar values.
#[test]
fn a_comment_follows_its_text_among_characters_that_are_not_bytes() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let djot = "Ça alors 🙂🙂 !\n\nElle traversa le pont _blanchi_ par le sél, à 東京.\n\n그는 갑판을 건넜다.";
    let row = ctx.add_row(scene, ContentRole::SceneText, djot);
    let french = ctx.comment_on(row.id, djot, "blanchi par le sél");
    let tokyo = ctx.comment_on(row.id, djot, "東京");
    let korean = ctx.comment_on(row.id, djot, "갑판을 건넜다");

    let mut blocks = blocks_of(ctx.get(scene).expect("get"));
    // An emoji more before them all, the accent corrected inside the first, and the
    // last one's verb reworded.
    blocks[0] = para("Ça alors 🙂🙂🙂 !");
    blocks[1] = para("Elle traversa le pont blanchi par le sel, à 東京.");
    blocks[2] = para("그는 갑판을 건넜어요.");
    let result = ctx.set(scene, blocks).expect("set");
    assert_eq!((result.comments_moved, result.comments_orphaned), (3, 0));

    let french = ctx.comment(french);
    assert_eq!(commented_text(&ctx, scene, &french), "blanchi par le sel");
    assert_eq!(french.quote_exact, "blanchi par le sel");
    let tokyo = ctx.comment(tokyo);
    assert_eq!(commented_text(&ctx, scene, &tokyo), "東京");
    let korean = ctx.comment(korean);
    assert_eq!(commented_text(&ctx, scene, &korean), "갑판을 건넜어요");
    // One scalar value more before each of them, and one fewer in "sel" before 東京.
    let (text, _) =
        skrib_format::convert::djot_plain_text(&ctx.scene_row(scene).expect("row").data)
            .expect("text");
    let at = |needle: &str| text[..text.find(needle).expect("there")].chars().count() as u64;
    assert_eq!(french.range_start, at("blanchi"));
    assert_eq!(tokyo.range_start, at("東京"));
    assert_eq!(korean.range_start, at("갑판을"));
}

#[test]
fn a_comment_whose_text_is_deleted_becomes_an_orphan_and_one_left_alone_is_not_written() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let djot = "Keep this sentence.\n\nRemove the salt-bleached deck.";
    let row = ctx.add_row(scene, ContentRole::SceneText, djot);
    let kept = ctx.comment_on(row.id, djot, "this sentence");
    let lost = ctx.comment_on(row.id, djot, "salt-bleached");
    let kept_before = ctx.comment(kept);

    let mut blocks = blocks_of(ctx.get(scene).expect("get"));
    blocks[1] = para("Something else entirely.");
    let result = ctx.set(scene, blocks).expect("set");
    assert_eq!((result.comments_moved, result.comments_orphaned), (0, 1));

    let lost = ctx.comment(lost);
    assert!(lost.orphaned);
    assert_eq!(lost.orphan_reason, CommentOrphanReason::TextNotFound);
    let kept = ctx.comment(kept);
    assert_eq!(
        kept, kept_before,
        "a verdict that changes nothing is not written"
    );
}

#[test]
fn a_comment_whose_quote_appears_twice_after_the_edit_is_an_orphan_not_a_guess() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let djot = "Alpha beta gamma.";
    let row = ctx.add_row(scene, ContentRole::SceneText, djot);
    let comment = ctx.comment_on(row.id, djot, "beta");
    // Two matches with the same context, equally far from where the quote was.
    ctx.set(scene, vec![para("q beta qq beta q")]).expect("set");
    let after = ctx.comment(comment);
    assert!(after.orphaned);
    assert_eq!(after.orphan_reason, CommentOrphanReason::Ambiguous);
}

#[test]
fn a_role_the_item_cannot_hold_and_a_missing_item_are_refused() {
    let mut ctx = Ctx::new();
    let note = ctx.item(BinderItemRole::Item, BinderItemSubRole::Note);
    assert!(
        ctx.get(note).is_err(),
        "a note holds NoteText, not SceneText"
    );
    assert!(ctx.set(note, vec![para("x")]).is_err());
    assert!(ctx.rows(note).is_empty());
    assert!(ctx.get(9_999_999).is_err());
    assert!(ctx.set(9_999_999, vec![para("x")]).is_err());
    let read = prose::get_prose(
        &ctx.db,
        &ctx.hub,
        &GetProseDto {
            item_id: note,
            role: ProseRole::NoteText,
        },
    )
    .expect("a note's own role reads");
    assert!(blocks_of(read).is_empty());
}

#[test]
fn hostile_or_malformed_input_is_refused_and_the_row_is_untouched() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    ctx.add_row(scene, ContentRole::SceneText, "Safe.");
    let deep = ProseBlock::Locked {
        source: "- ".repeat(700) + "x",
        summary: String::new(),
    };
    assert!(ctx.set(scene, vec![deep]).is_err());
    let bad_level = ProseBlock::Heading {
        level: 7,
        runs: vec![text("Too deep")],
    };
    assert!(ctx.set(scene, vec![bad_level]).is_err());
    let two_blocks = ProseBlock::Locked {
        source: "One.\n\nTwo.".into(),
        summary: String::new(),
    };
    assert!(ctx.set(scene, vec![two_blocks]).is_err());
    assert_eq!(ctx.scene_row(scene).expect("row").data, "Safe.");

    // A row a load would refuse is refused to read, as a load refuses it.
    let other = ctx.scene();
    ctx.add_row(other, ContentRole::SceneText, &("- ".repeat(700) + "x"));
    assert!(ctx.get(other).is_err());
}

#[test]
fn empty_runs_and_blocks_are_dropped_and_an_empty_document_clears_the_row() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let result = ctx
        .set(
            scene,
            vec![
                ProseBlock::Empty,
                ProseBlock::Paragraph {
                    runs: vec![ProseRun::Empty, text("Only this."), ProseRun::Empty],
                },
            ],
        )
        .expect("set");
    assert!(result.written);
    assert_eq!(ctx.scene_row(scene).expect("row").data, "Only this.");
    let cleared = ctx.set_document(scene, ProseDocument::Empty).expect("set");
    assert!(cleared.written);
    assert_eq!(cleared.word_count, 0);
    assert_eq!(ctx.scene_row(scene).expect("row").data, "");
}

/// The count returned after a write follows the rule every count follows: the item's
/// language, or the project's when the item names none.
#[test]
fn the_stored_text_is_counted_by_the_projects_language_when_the_item_names_none() {
    // Two words by the Unicode rule, eleven where each character is one.
    let katakana = "カタカナ コンピューター";
    let mut ctx = Ctx::new();
    // The fixture's scenes are English; this one names no language.
    let scene = ctx.scene();
    let row = binder_item_controller::get(&ctx.db, &scene)
        .expect("read")
        .expect("the scene");
    let mut update = direct_access::binder_item::dtos::UpdateBinderItemDto::from(row);
    update.dict_language = Vec::new();
    binder_item_controller::update(&ctx.db, &ctx.hub, &mut ctx.undo, None, &update)
        .expect("update");
    assert_eq!(
        ctx.set(scene, vec![para(katakana)])
            .expect("set")
            .word_count,
        2,
        "a project with no language counts words"
    );
    ctx.set_work_language(&["ja"]);
    assert_eq!(
        ctx.set(scene, vec![para(katakana)])
            .expect("set")
            .word_count,
        11,
        "the item names no language, so the project's decides: Japanese"
    );
    // An item with a language of its own keeps it.
    let english = ctx.scene();
    assert_eq!(
        ctx.set(english, vec![para(katakana)])
            .expect("set")
            .word_count,
        2
    );
}

// ── A write made from an outdated reading ─────────────────────────────────────────

/// A row is rewritten by other use cases than this one, and by their undo. Blocks read
/// before such a change, written after it, used to store the text as it was before it,
/// without a word. With the revision of its reading the write is refused, by an error
/// the caller can tell from the others, and the row keeps what the other use case stored.
#[test]
fn a_write_from_an_outdated_reading_is_refused_when_the_caller_names_its_reading() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    ctx.add_row(scene, ContentRole::SceneText, "One.\n\nTwo.");

    let read = ctx.get(scene).expect("get");
    let base = read.revision.clone();
    let mut blocks = blocks_of(read);

    // Another use case changes the row: a state the caller did not read.
    ctx.rewrite_row(scene, "One.\n\nTwo, rewritten elsewhere.");
    blocks[0] = para("One, edited here.");
    let refused = ctx
        .set_from(scene, &base, blocks.clone())
        .expect_err("an outdated reading");
    let stale = refused
        .downcast_ref::<prose_management::StaleProse>()
        .expect("the refusal is typed");
    let row = ctx.scene_row(scene).expect("row");
    assert_eq!(row.data, "One.\n\nTwo, rewritten elsewhere.", "untouched");
    assert_eq!(
        stale.revision,
        ctx.get(scene).expect("get").revision,
        "the refusal names the state the row is in"
    );

    // Without a reading named, the row is overwritten as before.
    let forced = ctx.set(scene, blocks.clone()).expect("set");
    assert!(forced.written);
    assert_eq!(
        ctx.scene_row(scene).expect("row").data,
        "One, edited here.\n\nTwo."
    );

    // The result names the new state: the caller's next write goes through from it,
    // and a second write from the first reading does not.
    blocks[1] = para("Two, edited here.");
    let next = ctx
        .set_from(scene, &forced.revision, blocks.clone())
        .expect("set");
    assert!(next.written);
    assert_ne!(next.revision, forced.revision);
    assert!(ctx.set_from(scene, &base, blocks.clone()).is_err());
    // Writing the same blocks again from the current state writes nothing and keeps it.
    let again = ctx.set_from(scene, &next.revision, blocks).expect("set");
    assert!(!again.written);
    assert_eq!(again.revision, next.revision);
}

/// A row that does not exist yet has the revision of the empty text, and a first write
/// from that reading is refused once someone else has created the row.
#[test]
fn a_missing_row_has_a_revision_too() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let read = ctx.get(scene).expect("get");
    assert_eq!(read.content_id, None);
    assert_eq!(read.revision, skrib_format::prose_blocks::revision(""));

    let other = ctx.scene();
    let base = ctx.get(other).expect("get").revision;
    ctx.add_row(other, ContentRole::SceneText, "Written elsewhere.");
    assert!(
        ctx.set_from(other, &base, vec![para("Mine.")])
            .expect_err("the row exists now")
            .downcast_ref::<prose_management::StaleProse>()
            .is_some()
    );
    assert_eq!(
        ctx.scene_row(other).expect("row").data,
        "Written elsewhere."
    );

    let first = ctx
        .set_from(scene, &read.revision, vec![para("Mine.")])
        .expect("set");
    assert!(first.written);
    assert_eq!(first.revision, ctx.get(scene).expect("get").revision);
}

// ── Typed text is stored in NFC ───────────────────────────────────────────────────

/// "Un été à Việt Nam, 한글." typed with combining marks and conjoining jamo, and the
/// same with the single characters that exist for them.
const TYPED: &str = "Un e\u{301}te\u{301} a\u{300} Vie\u{323}\u{302}t Nam, \u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}.";
const STORED: &str = "Un \u{e9}t\u{e9} \u{e0} Vi\u{1ec7}t Nam, \u{d55c}\u{ae00}.";

#[test]
fn typed_text_is_stored_in_nfc_and_the_result_says_the_row_differs() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let events = ctx.hub.subscribe_receiver();

    let result = ctx.set(scene, vec![para(TYPED)]).expect("set");
    assert!(result.written);
    assert!(
        result.blocks_differ,
        "the row is not what was sent: read it again"
    );
    assert_eq!(ctx.scene_row(scene).expect("row").data, STORED);
    // The row read back is the stored text, and says nothing more when sent again.
    let read = blocks_of(ctx.get(scene).expect("get"));
    assert_eq!(read, vec![para(STORED)]);
    assert!(events.try_iter().count() > 0, "the write was told");

    // Counted on the stored text: the same count whichever way the letters were typed.
    assert_eq!(result.char_count, STORED.chars().count() as i64);
    assert_ne!(result.char_count, TYPED.chars().count() as i64);
    let composed = ctx.scene();
    let same = ctx.set(composed, vec![para(STORED)]).expect("set");
    assert!(
        !same.blocks_differ,
        "text already in that form is stored as sent"
    );
    assert_eq!(
        (
            result.word_count,
            result.char_count,
            result.char_count_without_spaces
        ),
        (
            same.word_count,
            same.char_count,
            same.char_count_without_spaces
        )
    );
    let _ = events.try_iter().count();

    // Sent again as it was typed: the same text. Nothing is written, no one is told,
    // and the caller still learns that the row is in another form than its own.
    let before = ctx.scene_row(scene).expect("row");
    let again = ctx.set(scene, vec![para(TYPED)]).expect("set");
    assert!(!again.written);
    assert!(again.blocks_differ);
    assert_eq!(again.revision, result.revision);
    assert_eq!(ctx.scene_row(scene).expect("row"), before);
    assert_eq!(
        events.try_iter().count(),
        0,
        "no event for a write of nothing"
    );
    // And so for blocks read from the row and handed back.
    let unchanged = ctx.set(scene, read).expect("set");
    assert!(!unchanged.written && !unchanged.blocks_differ);
    assert_eq!(events.try_iter().count(), 0);
}

/// A row stored before this rule is not rewritten because it is read, nor because
/// another paragraph of it is edited: each paragraph is normalised when it is stored.
#[test]
fn a_row_stored_decomposed_is_normalised_where_it_is_edited_and_nowhere_else() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let djot = format!("{TYPED}\n\nSecond.\n\n- e\u{301}te\u{301}\n- hiver\n");
    let row = ctx.add_row(scene, ContentRole::SceneText, &djot);

    let mut blocks = blocks_of(ctx.get(scene).expect("get"));
    assert_eq!(blocks[0], para(TYPED), "read as it is stored");
    let unchanged = ctx.set(scene, blocks.clone()).expect("set");
    assert!(!unchanged.written && !unchanged.blocks_differ);
    assert_eq!(
        ctx.scene_row(scene).expect("row").updated_at,
        row.updated_at
    );

    blocks[1] = para("Second, e\u{301}dite\u{301}.");
    let result = ctx.set(scene, blocks).expect("set");
    assert!(result.written && result.blocks_differ);
    assert_eq!(
        ctx.scene_row(scene).expect("row").data,
        format!("{TYPED}\n\nSecond, \u{e9}dit\u{e9}.\n\n- e\u{301}te\u{301}\n- hiver\n"),
        "the paragraph left alone and the list keep their bytes"
    );
}

/// A caller that still holds the text as it was typed makes its comments there: the
/// quote is the decomposed spelling and the range is counted in it. The comment is
/// anchored in the stored text all the same, by that text's count.
#[test]
fn a_comment_made_on_the_typed_text_is_anchored_in_the_stored_one() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let typed_second = "Elle revint a\u{300} Vie\u{323}\u{302}t Nam en e\u{301}te\u{301}.";
    let first = ctx
        .set(scene, vec![para(TYPED), para(typed_second)])
        .expect("set");
    let content = first.content_id.expect("row");
    // The caller has not read the row again: its text is the typed one.
    let typed_text = format!("{TYPED}\n{typed_second}");
    let comment = ctx.comment_on(
        content,
        &typed_text,
        "Vie\u{323}\u{302}t Nam en e\u{301}te\u{301}",
    );
    let before = ctx.comment(comment);
    assert_eq!(
        before.quote_exact,
        "Vie\u{323}\u{302}t Nam en e\u{301}te\u{301}"
    );

    // Its next write, still in its own form, with a word changed elsewhere.
    let result = ctx
        .set(
            scene,
            vec![para(&format!("{TYPED} Oui.")), para(typed_second)],
        )
        .expect("set");
    assert_eq!(result.comments_orphaned, 0);
    let after = ctx.comment(comment);
    assert!(!after.orphaned);
    assert_eq!(
        commented_text(&ctx, scene, &after),
        "Vi\u{1ec7}t Nam en \u{e9}t\u{e9}"
    );
    assert_eq!(
        after.quote_exact, "Vi\u{1ec7}t Nam en \u{e9}t\u{e9}",
        "stored anew, in the row's form"
    );
    assert!(
        after.range_start < before.range_start + 5,
        "counted in the stored text"
    );

    // And once more with nothing changed: the comment is where it is, and not written.
    let same = ctx
        .set(
            scene,
            vec![para(&format!("{TYPED} Oui.")), para(typed_second)],
        )
        .expect("set");
    assert!(!same.written);
    assert_eq!((same.comments_moved, same.comments_orphaned), (0, 0));
    assert_eq!(ctx.comment(comment), after);
}

/// A paragraph stored before typed text was composed keeps its bytes while it is not
/// edited. A comment on a letter of it still spelled with its mark, running on over
/// the words after, is not moved and not written when the same blocks are stored
/// again, nor when another paragraph is edited. It used to be taken off the letter,
/// its quote rewritten, and counted as moved.
#[test]
fn a_comment_on_a_paragraph_still_stored_decomposed_is_left_where_it_is() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let djot = "e\u{301} Z\n\nSecond.";
    let row = ctx.add_row(scene, ContentRole::SceneText, djot);
    let comment = ctx.comment_on(row.id, djot, "e\u{301} Z");
    let before = ctx.comment(comment);
    assert_eq!((before.range_start, before.range_length), (0, 4));

    let blocks = blocks_of(ctx.get(scene).expect("get"));
    let same = ctx.set(scene, blocks.clone()).expect("set");
    assert!(!same.written);
    assert_eq!((same.comments_moved, same.comments_orphaned), (0, 0));
    assert_eq!(ctx.comment(comment), before);

    let mut edited = blocks;
    edited[1] = para("Second, and more.");
    let result = ctx.set(scene, edited).expect("set");
    assert!(result.written);
    assert_eq!(
        ctx.scene_row(scene).expect("row").data,
        "e\u{301} Z\n\nSecond, and more.",
        "the paragraph left alone keeps its bytes"
    );
    assert_eq!((result.comments_moved, result.comments_orphaned), (0, 0));
    assert_eq!(ctx.comment(comment), before);
}

/// A comment on a word that is changed stays on it where the same word stands
/// elsewhere in the row, and a comment whose place and text are what they were is
/// neither counted as moved nor written.
#[test]
fn a_comment_stays_on_the_word_that_was_changed_and_one_left_alone_is_not_counted() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let djot = "The lamp guttered. Far off, a second lamp answered.\n\nA last line.";
    let row = ctx.add_row(scene, ContentRole::SceneText, djot);
    let first = ctx.comment_on(row.id, djot, "lamp");
    let last = ctx.comment_on(row.id, djot, "last line");
    let last_before = ctx.comment(last);

    let mut blocks = blocks_of(ctx.get(scene).expect("get"));
    blocks[0] = para("The lamps guttered. Far off, a second lamp answered.");
    let result = ctx.set(scene, blocks).expect("set");

    let after = ctx.comment(first);
    assert!(!after.orphaned);
    assert_eq!(commented_text(&ctx, scene, &after), "lamps");
    assert_eq!(after.range_start, 4);
    assert_eq!(after.quote_exact, "lamps");
    // One comment is longer; the other is one character further on.
    assert_eq!((result.comments_moved, result.comments_orphaned), (2, 0));
    assert_eq!(commented_text(&ctx, scene, &ctx.comment(last)), "last line");
    assert_eq!(ctx.comment(last).quote_exact, last_before.quote_exact);

    // The second lamp changed: the first comment is where it was, and is not written.
    let held = ctx.comment(first);
    let mut blocks = blocks_of(ctx.get(scene).expect("get"));
    blocks[0] = para("The lamps guttered. Far off, a second light answered.");
    let result = ctx.set(scene, blocks).expect("set");
    assert_eq!((result.comments_moved, result.comments_orphaned), (1, 0));
    assert_eq!(ctx.comment(first), held);
}

/// The commented word replaced by another is a comment whose text is gone: it is
/// lost, and not taken to the same word standing further on in the row.
#[test]
fn a_comment_whose_word_is_replaced_does_not_go_to_the_same_word_elsewhere() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene();
    let djot = "The lamp guttered. Far off, a second lamp answered.";
    let row = ctx.add_row(scene, ContentRole::SceneText, djot);
    let comment = ctx.comment_on(row.id, djot, "lamp");
    let result = ctx
        .set(
            scene,
            vec![para(
                "The lantern guttered. Far off, a second lamp answered.",
            )],
        )
        .expect("set");
    assert_eq!((result.comments_moved, result.comments_orphaned), (0, 1));
    let after = ctx.comment(comment);
    assert!(after.orphaned);
    assert_eq!(after.orphan_reason, CommentOrphanReason::TextNotFound);
}
