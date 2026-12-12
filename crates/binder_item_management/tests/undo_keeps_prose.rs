// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Undoing a structural command keeps the prose written since it.
//!
//! An open editor writes its prose through `UNTRACKED_STACK_ID`, so nothing on the
//! project's stack records it. The undo of a command restores a snapshot of the
//! rows it covered, and used to restore their `Content` rows with them: moving a
//! chapter, typing into it, then undoing the move erased the typing. These tests
//! write prose the way the editor does, between a command and its undo, and check
//! that the undo and the redo both leave it there — while a row the command itself
//! rewrote (a merge) still goes back.

use std::sync::Arc;

use binder_item_management::binder_item_management_controller as feature;
use binder_item_management::{MergeTwoScenesDto, MoveDto, MovePlace, SplitSceneDto};
use common::database::db_context::DbContext;
use common::direct_access::binder::BinderRelationshipField;
use common::direct_access::binder_item::BinderItemRelationshipField;
use common::entities::{BinderItemRole, BinderItemSubRole, ContentRole};
use common::event::EventHub;
use common::types::EntityId;
use common::undo_redo::{UNTRACKED_STACK_ID, UndoRedoManager};
use direct_access::binder::binder_controller;
use direct_access::binder::dtos::CreateBinderDto;
use direct_access::binder_item::binder_item_controller;
use direct_access::binder_item::dtos::CreateBinderItemDto;
use direct_access::content::content_controller;
use direct_access::content::dtos::{CreateContentDto, UpdateContentDto};
use direct_access::root::dtos::CreateRootDto;
use direct_access::root::root_controller;
use direct_access::smart_punctuation::dtos::CreateSmartPunctuationDto;
use direct_access::smart_punctuation::smart_punctuation_controller;
use direct_access::work::dtos::CreateWorkDto;
use direct_access::work::work_controller;

/// One open Work, one Binder, and the scenes a test pushes into it.
struct Ctx {
    db: DbContext,
    hub: Arc<EventHub>,
    undo: UndoRedoManager,
    work_id: EntityId,
    binder_id: EntityId,
    stack: u64,
}

impl Ctx {
    fn new() -> Self {
        let db = DbContext::new().expect("in-memory store");
        let hub = Arc::new(EventHub::new());
        let mut undo = UndoRedoManager::new();
        undo.set_event_hub(&hub);
        let root_id = root_controller::create_orphan(&db, &hub, &CreateRootDto::default())
            .expect("root")
            .id;
        let smart_punctuation = smart_punctuation_controller::create_orphan(
            &db,
            &hub,
            &mut undo,
            None,
            &CreateSmartPunctuationDto::default(),
        )
        .expect("smart_punctuation")
        .id;
        let work_id = work_controller::create(
            &db,
            &hub,
            &mut undo,
            None,
            &CreateWorkDto {
                statuses: Vec::new(),
                smart_punctuation,
                ..Default::default()
            },
            root_id,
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
        let stack = undo.create_new_stack();
        Ctx {
            db,
            hub,
            undo,
            work_id,
            binder_id,
            stack,
        }
    }

    /// A top-level scene holding `prose` in its `SceneText` row.
    fn scene(&mut self, prose: &str) -> EntityId {
        let binder_id = self.binder_id;
        let item = binder_item_controller::create(
            &self.db,
            &self.hub,
            &mut self.undo,
            None,
            &CreateBinderItemDto {
                status: None,
                role: BinderItemRole::Item,
                sub_role: BinderItemSubRole::Scene,
                activated: true,
                is_exportable: true,
                ..Default::default()
            },
            binder_id,
            -1,
        )
        .expect("binder_item")
        .id;
        content_controller::create(
            &self.db,
            &self.hub,
            &mut self.undo,
            None,
            &CreateContentDto {
                role: ContentRole::SceneText,
                activated: true,
                data: prose.to_string(),
                ..Default::default()
            },
            item,
            -1,
        )
        .expect("content");
        item
    }

    fn prose_row(&self, item: EntityId) -> Option<direct_access::content::dtos::ContentDto> {
        let ids = binder_item_controller::get_relationship(
            &self.db,
            &item,
            &BinderItemRelationshipField::Contents,
        )
        .expect("contents");
        content_controller::get_multi(&self.db, &ids)
            .expect("get_multi")
            .into_iter()
            .flatten()
            .find(|c| c.role == ContentRole::SceneText)
    }

    fn prose(&self, item: EntityId) -> String {
        self.prose_row(item).expect("a SceneText row").data
    }

    /// Write prose the way an open editor's flush does: off the project's stack.
    fn type_into(&mut self, item: EntityId, prose: &str) {
        let row = self.prose_row(item).expect("a SceneText row");
        content_controller::update(
            &self.db,
            &self.hub,
            &mut self.undo,
            Some(UNTRACKED_STACK_ID),
            &UpdateContentDto {
                id: row.id,
                created_at: row.created_at,
                updated_at: chrono::Utc::now(),
                uid: row.uid,
                activated: row.activated,
                role: row.role,
                data: prose.to_string(),
            },
        )
        .expect("prose flush");
    }

    fn order(&self) -> Vec<EntityId> {
        binder_controller::get_relationship(
            &self.db,
            &self.binder_id,
            &BinderRelationshipField::BinderItems,
        )
        .expect("binder_items")
    }
}

#[test]
fn undoing_a_move_keeps_what_was_typed_into_the_moved_scene() {
    let mut ctx = Ctx::new();
    let one = ctx.scene("One.");
    let two = ctx.scene("Two.");
    let three = ctx.scene("Three.");
    let stack = Some(ctx.stack);

    feature::move_items(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        stack,
        &MoveDto {
            item_ids: vec![three],
            target_id: Some(one),
            target_is_binder: false,
            move_place: MovePlace::Before,
        },
    )
    .expect("move");
    assert_eq!(ctx.order(), vec![three, one, two]);

    ctx.type_into(three, "Three, and a sentence written after the move.");
    ctx.type_into(one, "One, edited too.");

    ctx.undo.undo(stack).expect("undo");
    assert_eq!(ctx.order(), vec![one, two, three], "the move is undone");
    assert_eq!(
        ctx.prose(three),
        "Three, and a sentence written after the move."
    );
    assert_eq!(ctx.prose(one), "One, edited too.");
    assert_eq!(ctx.prose(two), "Two.");

    ctx.undo.redo(stack).expect("redo");
    assert_eq!(ctx.order(), vec![three, one, two], "the move is redone");
    assert_eq!(
        ctx.prose(three),
        "Three, and a sentence written after the move."
    );
    assert_eq!(ctx.prose(one), "One, edited too.");
}

#[test]
fn typing_between_an_undo_and_its_redo_survives_the_redo() {
    let mut ctx = Ctx::new();
    let one = ctx.scene("One.");
    let two = ctx.scene("Two.");
    let stack = Some(ctx.stack);

    feature::move_items(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        stack,
        &MoveDto {
            item_ids: vec![two],
            target_id: Some(one),
            target_is_binder: false,
            move_place: MovePlace::Before,
        },
    )
    .expect("move");
    ctx.undo.undo(stack).expect("undo");
    ctx.type_into(two, "Two, written while the move was undone.");

    ctx.undo.redo(stack).expect("redo");
    assert_eq!(ctx.order(), vec![two, one]);
    assert_eq!(ctx.prose(two), "Two, written while the move was undone.");
}

#[test]
fn undoing_a_merge_puts_back_the_merged_prose_and_keeps_the_rest() {
    let mut ctx = Ctx::new();
    let first = ctx.scene("First.");
    let second = ctx.scene("Second.");
    let other = ctx.scene("Elsewhere.");
    let stack = Some(ctx.stack);

    feature::merge_two_scenes(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        stack,
        &MergeTwoScenesDto {
            work_id: ctx.work_id,
            target_id: first,
            source_id: second,
        },
    )
    .expect("merge");
    let merged = ctx.prose(first);
    assert_ne!(merged, "First.", "the merge rewrote the target's prose");

    ctx.type_into(other, "Elsewhere, typed after the merge.");

    ctx.undo.undo(stack).expect("undo");
    // The merge's own rewrite is what this undo undoes.
    assert_eq!(ctx.prose(first), "First.");
    assert_eq!(ctx.prose(second), "Second.");
    // A scene the merge never touched keeps its new prose.
    assert_eq!(ctx.prose(other), "Elsewhere, typed after the merge.");

    ctx.undo.redo(stack).expect("redo");
    assert_eq!(ctx.prose(first), merged);
    assert_eq!(ctx.prose(other), "Elsewhere, typed after the merge.");
}

impl Ctx {
    /// The item's row of `role`, if it has one.
    fn row_of(
        &self,
        item: EntityId,
        role: ContentRole,
    ) -> Option<direct_access::content::dtos::ContentDto> {
        let ids = binder_item_controller::get_relationship(
            &self.db,
            &item,
            &BinderItemRelationshipField::Contents,
        )
        .expect("contents");
        content_controller::get_multi(&self.db, &ids)
            .expect("get_multi")
            .into_iter()
            .flatten()
            .find(|c| c.role == role)
    }

    /// Type into a scratchpad for the first time, the way an open editor's first
    /// flush does: the row is created then, off the project's stack.
    fn first_scratchpad_flush(&mut self, item: EntityId, text: &str) {
        assert!(
            self.row_of(item, ContentRole::ScratchpadText).is_none(),
            "precondition: no scratchpad row yet"
        );
        content_controller::create(
            &self.db,
            &self.hub,
            &mut self.undo,
            Some(UNTRACKED_STACK_ID),
            &CreateContentDto {
                role: ContentRole::ScratchpadText,
                activated: true,
                data: text.to_string(),
                ..Default::default()
            },
            item,
            -1,
        )
        .expect("scratchpad created on first flush");
    }

    /// Write into an existing scratchpad row, the way an open editor's flush does.
    fn scratchpad_flush(&mut self, item: EntityId, text: &str) {
        let row = self
            .row_of(item, ContentRole::ScratchpadText)
            .expect("a scratchpad row");
        content_controller::update(
            &self.db,
            &self.hub,
            &mut self.undo,
            Some(UNTRACKED_STACK_ID),
            &UpdateContentDto {
                id: row.id,
                created_at: row.created_at,
                updated_at: chrono::Utc::now(),
                uid: row.uid,
                activated: row.activated,
                role: row.role,
                data: text.to_string(),
            },
        )
        .expect("scratchpad flush");
    }

    /// How many scratchpad rows the item holds.
    fn scratchpad_rows(&self, item: EntityId) -> usize {
        let ids = binder_item_controller::get_relationship(
            &self.db,
            &item,
            &BinderItemRelationshipField::Contents,
        )
        .expect("contents");
        content_controller::get_multi(&self.db, &ids)
            .expect("get_multi")
            .into_iter()
            .flatten()
            .filter(|c| c.role == ContentRole::ScratchpadText)
            .count()
    }

    fn merge(&mut self, target: EntityId, source: EntityId) {
        let stack = Some(self.stack);
        feature::merge_two_scenes(
            &self.db,
            &self.hub,
            &mut self.undo,
            stack,
            &MergeTwoScenesDto {
                work_id: self.work_id,
                target_id: target,
                source_id: source,
            },
        )
        .expect("merge");
    }

    fn scratchpad(&self, item: EntityId) -> Option<String> {
        self.row_of(item, ContentRole::ScratchpadText)
            .map(|c| c.data)
    }
}

/// A scratchpad has no row until its first keystroke, so the first one typed after a
/// command is a row neither of the command's snapshots knows. The undo's restore used
/// to delete it with everything else created after the snapshot, losing the note.
#[test]
fn a_scratchpad_first_typed_after_a_move_survives_its_undo_and_redo() {
    let mut ctx = Ctx::new();
    let one = ctx.scene("One.");
    let two = ctx.scene("Two.");
    let stack = Some(ctx.stack);

    feature::move_items(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        stack,
        &MoveDto {
            item_ids: vec![two],
            target_id: Some(one),
            target_is_binder: false,
            move_place: MovePlace::Before,
        },
    )
    .expect("move");
    ctx.first_scratchpad_flush(two, "Check the ferry timetable.");

    ctx.undo.undo(stack).expect("undo");
    assert_eq!(ctx.order(), vec![one, two], "the move is undone");
    assert_eq!(
        ctx.scratchpad(two).as_deref(),
        Some("Check the ferry timetable."),
        "the scratchpad typed after the move outlives its undo"
    );
    assert_eq!(ctx.prose(two), "Two.", "the scene's own prose is untouched");

    ctx.undo.redo(stack).expect("redo");
    assert_eq!(ctx.order(), vec![two, one], "the move is redone");
    assert_eq!(
        ctx.scratchpad(two).as_deref(),
        Some("Check the ferry timetable.")
    );
}

/// The same across a merge, whose undo restores rows it rewrote: a scratchpad started
/// on the surviving scene after the merge is the writer's, not the merge's, and stays.
/// The merged scene text still goes back, since that rewrite is what the undo undoes.
#[test]
fn a_scratchpad_first_typed_after_a_merge_survives_its_undo() {
    let mut ctx = Ctx::new();
    let first = ctx.scene("First.");
    let second = ctx.scene("Second.");
    let stack = Some(ctx.stack);

    feature::merge_two_scenes(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        stack,
        &MergeTwoScenesDto {
            work_id: ctx.work_id,
            target_id: first,
            source_id: second,
        },
    )
    .expect("merge");
    ctx.first_scratchpad_flush(first, "Merged: reread the join.");

    ctx.undo.undo(stack).expect("undo");
    assert_eq!(ctx.prose(first), "First.", "the merge itself is undone");
    assert_eq!(ctx.prose(second), "Second.");
    assert_eq!(
        ctx.scratchpad(first).as_deref(),
        Some("Merged: reread the join.")
    );
    assert_eq!(
        ctx.scratchpad(second),
        None,
        "nothing invented on the source"
    );

    ctx.undo.redo(stack).expect("redo");
    assert_eq!(
        ctx.scratchpad(first).as_deref(),
        Some("Merged: reread the join."),
        "and the redo keeps it too"
    );
}

/// A merge folds the source's scratchpad into the target, which had none. Undone, the
/// target has no scratchpad again, and the writer starts one there. The redo brings
/// the merged scratchpad back on the target, and the new one has no place beside it
/// (one row per role): its text is joined onto the end of the merged one rather than
/// dropped, which is what the redo used to do with it.
#[test]
fn a_scratchpad_started_between_a_merges_undo_and_redo_joins_the_merged_one() {
    let mut ctx = Ctx::new();
    let first = ctx.scene("First.");
    let second = ctx.scene("Second.");
    let stack = Some(ctx.stack);
    ctx.first_scratchpad_flush(second, "Ask Marthe about the lighthouse.");

    feature::merge_two_scenes(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        stack,
        &MergeTwoScenesDto {
            work_id: ctx.work_id,
            target_id: first,
            source_id: second,
        },
    )
    .expect("merge");
    assert_eq!(
        ctx.scratchpad(first).as_deref(),
        Some("Ask Marthe about the lighthouse."),
        "the merge folded the source's scratchpad into the target"
    );

    ctx.undo.undo(stack).expect("undo");
    assert_eq!(ctx.scratchpad(first), None, "the target had none before");
    ctx.first_scratchpad_flush(first, "The tide turns at four.");

    ctx.undo.redo(stack).expect("redo");
    assert_eq!(
        ctx.scratchpad(first).as_deref(),
        Some("Ask Marthe about the lighthouse.\n\nThe tide turns at four."),
        "the note typed while the merge was undone is kept, after the merged one"
    );
    let ids = binder_item_controller::get_relationship(
        &ctx.db,
        &first,
        &BinderItemRelationshipField::Contents,
    )
    .expect("contents");
    let pads = content_controller::get_multi(&ctx.db, &ids)
        .expect("get_multi")
        .into_iter()
        .flatten()
        .filter(|c| c.role == ContentRole::ScratchpadText)
        .count();
    assert_eq!(pads, 1, "one scratchpad row on the target, never two");
}

/// The redo above joins the new note onto the row the merge made, and that row is in
/// the merge's "after" snapshot only, so the next undo removes it. The note typed
/// while the merge was undone was then in no snapshot and on no row: lost for good.
/// Every undo and redo after that keeps it, on the scene it was typed on.
#[test]
fn a_note_joined_by_a_merges_redo_survives_every_undo_and_redo_after_it() {
    let mut ctx = Ctx::new();
    let first = ctx.scene("First.");
    let second = ctx.scene("Second.");
    let stack = Some(ctx.stack);
    ctx.first_scratchpad_flush(second, "Ask Marthe about the lighthouse.");
    ctx.merge(first, second);
    ctx.undo.undo(stack).expect("undo");
    ctx.first_scratchpad_flush(first, "The tide turns at four.");
    ctx.undo.redo(stack).expect("redo");

    for round in 1..=2 {
        ctx.undo.undo(stack).expect("undo");
        assert_eq!(
            ctx.scratchpad(first).as_deref(),
            Some("The tide turns at four."),
            "round {round}: the note typed on the first scene is back on it"
        );
        assert_eq!(
            ctx.scratchpad(second).as_deref(),
            Some("Ask Marthe about the lighthouse."),
            "round {round}: the second scene has its own note again"
        );
        assert_eq!(ctx.scratchpad_rows(first), 1, "round {round}: one row");

        ctx.undo.redo(stack).expect("redo");
        assert_eq!(
            ctx.scratchpad(first).as_deref(),
            Some("Ask Marthe about the lighthouse.\n\nThe tide turns at four."),
            "round {round}: the redo joins it after the merged note again"
        );
        assert_eq!(ctx.scratchpad_rows(first), 1, "round {round}: one row");
    }
}

/// The scratchpad the merge made on the target is the writer's to type into. A
/// paragraph added at its end since is not the merge's: undoing the merge takes back
/// the folded note and keeps that paragraph on the target. A change inside the folded
/// note is the merge's text rewritten, and goes back with it, like the merged prose.
#[test]
fn undoing_a_merge_keeps_what_was_added_to_the_end_of_the_merged_note() {
    let mut ctx = Ctx::new();
    let first = ctx.scene("First.");
    let second = ctx.scene("Second.");
    let stack = Some(ctx.stack);
    ctx.first_scratchpad_flush(second, "Ask Marthe about the lighthouse.");
    ctx.merge(first, second);
    ctx.scratchpad_flush(
        first,
        "Ask Marthe about the lighthouse.\n\nShe kept the logbook.\n",
    );

    ctx.undo.undo(stack).expect("undo");
    assert_eq!(
        ctx.scratchpad(first).as_deref(),
        Some("She kept the logbook.\n"),
        "the paragraph added since the merge stays on the target"
    );
    assert_eq!(
        ctx.scratchpad(second).as_deref(),
        Some("Ask Marthe about the lighthouse."),
        "the folded note is back on the source"
    );

    ctx.undo.redo(stack).expect("redo");
    assert_eq!(
        ctx.scratchpad(first).as_deref(),
        Some("Ask Marthe about the lighthouse.\n\nShe kept the logbook.\n"),
        "the redo puts the two back together"
    );
    assert_eq!(ctx.scratchpad_rows(first), 1);

    ctx.scratchpad_flush(first, "Ask Marta about the lighthouse.");
    ctx.undo.undo(stack).expect("undo");
    assert_eq!(
        ctx.scratchpad(first),
        None,
        "a change inside the folded note is the merge's own text, undone with it"
    );
}

/// Sixty lists, one inside the other, the last one holding `word`: a text a load
/// accepts. `inside` spaces in front put it, after a blank line, inside the item a
/// text before it left open.
fn sixty_lists(inside: usize, word: &str) -> String {
    format!("{}{}{word}", " ".repeat(inside), "- ".repeat(60))
}

/// Two texts a load accepts can join into one it refuses, since what the first leaves
/// open holds the second. A row stored that way stops the project from opening: the
/// merge is refused before anything is written, and both scenes stay as they are.
#[test]
fn a_merge_whose_joined_text_a_load_refuses_changes_nothing() {
    let first_text = sixty_lists(0, "first");
    let second_text = sixty_lists(120, "second");
    for text in [&first_text, &second_text] {
        skrib_format::djot_depth::check(text).expect("each text is one a load accepts");
    }
    let joined = common::prose_keep::join_text(&first_text, &second_text);
    assert!(
        skrib_format::djot_depth::check(&joined).is_err(),
        "and their join is not"
    );

    let mut ctx = Ctx::new();
    let first = ctx.scene(&first_text);
    let second = ctx.scene(&second_text);
    let order = ctx.order();
    let stack = Some(ctx.stack);
    let refused = feature::merge_two_scenes(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        stack,
        &MergeTwoScenesDto {
            work_id: ctx.work_id,
            target_id: first,
            source_id: second,
        },
    );
    let refused = refused.expect_err("refused");
    assert!(
        refused
            .downcast_ref::<binder_item_management::TextNotStorable>()
            .is_some(),
        "and the error says it is the text: {refused:#}"
    );
    assert_eq!(ctx.prose(first), first_text);
    assert_eq!(ctx.prose(second), second_text);
    assert_eq!(ctx.order(), order);
    assert!(!ctx.undo.can_undo(stack), "and nothing to undo");
}

/// A split stores each text as given, so each has to be one a load accepts: any other
/// is refused before anything is written.
#[test]
fn a_split_given_a_text_a_load_refuses_changes_nothing() {
    let mut ctx = Ctx::new();
    let scene = ctx.scene("Before. After.");
    let order = ctx.order();
    let stack = Some(ctx.stack);
    let too_deep = format!("{}After.", "> ".repeat(150));
    for (before, after, before_synopsis, after_synopsis) in [
        ("Before.", too_deep.as_str(), "", ""),
        (too_deep.as_str(), "After.", "", ""),
        ("Before.", "After.", too_deep.as_str(), ""),
        ("Before.", "After.", "", too_deep.as_str()),
    ] {
        let refused = feature::split_scene(
            &ctx.db,
            &ctx.hub,
            &mut ctx.undo,
            stack,
            &SplitSceneDto {
                source_id: scene,
                before_text: before.to_string(),
                after_text: after.to_string(),
                before_synopsis: before_synopsis.to_string(),
                after_synopsis: after_synopsis.to_string(),
                new_title: "Second half".to_string(),
            },
        );
        let refused = refused.expect_err("refused");
        assert!(
            refused
                .downcast_ref::<binder_item_management::TextNotStorable>()
                .is_some()
        );
        assert_eq!(ctx.prose(scene), "Before. After.");
        assert_eq!(ctx.order(), order);
    }
    assert!(!ctx.undo.can_undo(stack));
}

/// A text typed since a command is joined onto the row the command's redo brings
/// back. That join is stored by the rule a load reads by, once the application has
/// given it: never as a text that would stop the project from opening.
#[test]
fn a_join_made_by_a_redo_is_stored_as_a_load_accepts() {
    skrib_format::convert::hold_joins_to_the_load_rule();
    let brought_back = sixty_lists(0, "pad");
    let typed_since = sixty_lists(120, "since");
    let mut ctx = Ctx::new();
    let first = ctx.scene("First.");
    let second = ctx.scene("Second.");
    ctx.first_scratchpad_flush(second, &brought_back);
    let stack = Some(ctx.stack);
    feature::merge_two_scenes(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        stack,
        &MergeTwoScenesDto {
            work_id: ctx.work_id,
            target_id: first,
            source_id: second,
        },
    )
    .expect("merge");
    assert_eq!(
        ctx.scratchpad(first).as_deref(),
        Some(brought_back.as_str())
    );
    ctx.undo.undo(stack).expect("undo");
    assert_eq!(ctx.scratchpad(first), None);
    // Typed into the first scene's own scratchpad while the merge is undone.
    ctx.first_scratchpad_flush(first, &typed_since);
    assert!(!common::prose_keep::take_flattened_join(), "no join yet");
    ctx.undo.redo(stack).expect("redo");

    let stored = ctx.scratchpad(first).expect("one scratchpad");
    skrib_format::djot_depth::check(&stored).expect("a load accepts what the redo stored");
    assert!(
        stored.contains("pad") && stored.contains("since"),
        "{stored}"
    );
    // Part of it is stored as its words alone, and the redo says so, once.
    assert!(common::prose_keep::take_flattened_join());
    assert!(!common::prose_keep::take_flattened_join());
}

/// What is typed beside the prose is stored the way the prose is, on no stack: the
/// body of a comment, of a reply and of a footnote, and the place a comment has
/// followed its words to. A merge's undo restores every row of the Work, those
/// included, and used to put them back as they were when the merge ran. What the merge
/// left alone and was written since stays as it is, through the undo and the redo; a
/// place in a text the merge rewrote goes back with that text.
#[test]
fn what_is_typed_in_comments_and_footnotes_after_a_merge_survives_its_undo_and_redo() {
    use direct_access::comment::comment_controller;
    use direct_access::comment::dtos::{CreateCommentDto, UpdateCommentDto};
    use direct_access::comment_reply::comment_reply_controller;
    use direct_access::comment_reply::dtos::{CreateCommentReplyDto, UpdateCommentReplyDto};
    use direct_access::footnote::dtos::{CreateFootnoteDto, UpdateFootnoteDto};
    use direct_access::footnote::footnote_controller;

    let mut ctx = Ctx::new();
    let first = ctx.scene("First.");
    let second = ctx.scene("Second.");
    let aside = ctx.scene("A scene the merge leaves alone.");
    let stack = Some(ctx.stack);
    let work_id = ctx.work_id;
    let comment_on = |ctx: &mut Ctx, item: EntityId| {
        let text = ctx.prose_row(item).expect("a row").id;
        comment_controller::create(
            &ctx.db,
            &ctx.hub,
            &mut ctx.undo,
            None,
            &CreateCommentDto {
                content: Some(text),
                body: "as made".into(),
                range_start: 0,
                range_length: 1,
                quote_exact: "x".into(),
                ..Default::default()
            },
            work_id,
            -1,
        )
        .expect("comment")
        .id
    };
    let in_merged = comment_on(&mut ctx, first);
    let elsewhere = comment_on(&mut ctx, aside);
    let reply = comment_reply_controller::create(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        None,
        &CreateCommentReplyDto {
            body: "as made".into(),
            ..Default::default()
        },
        in_merged,
        -1,
    )
    .expect("reply")
    .id;
    let first_text = ctx.prose_row(first).map(|row| row.id);
    let footnote = footnote_controller::create(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        None,
        &CreateFootnoteDto {
            content: first_text,
            body: "as made".into(),
            ..Default::default()
        },
        work_id,
        -1,
    )
    .expect("footnote")
    .id;

    feature::merge_two_scenes(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        stack,
        &MergeTwoScenesDto {
            work_id,
            target_id: first,
            source_id: second,
        },
    )
    .expect("merge");

    // Typed, and followed, as an editor and a comment card store them: on no stack.
    let type_all = |ctx: &mut Ctx, body: &str, start: u64| {
        for id in [in_merged, elsewhere] {
            let row = comment_controller::get(&ctx.db, &id)
                .expect("read")
                .expect("comment");
            let mut dto: UpdateCommentDto = row.into();
            dto.body = body.into();
            dto.range_start = start;
            dto.quote_exact = format!("quote at {start}");
            comment_controller::update(
                &ctx.db,
                &ctx.hub,
                &mut ctx.undo,
                Some(UNTRACKED_STACK_ID),
                &dto,
            )
            .expect("comment body");
        }
        let row = comment_reply_controller::get(&ctx.db, &reply)
            .expect("read")
            .expect("reply");
        let mut dto: UpdateCommentReplyDto = row.into();
        dto.body = body.into();
        comment_reply_controller::update(
            &ctx.db,
            &ctx.hub,
            &mut ctx.undo,
            Some(UNTRACKED_STACK_ID),
            &dto,
        )
        .expect("reply body");
        let row = footnote_controller::get(&ctx.db, &footnote)
            .expect("read")
            .expect("footnote");
        let mut dto: UpdateFootnoteDto = row.into();
        dto.body = body.into();
        footnote_controller::update(
            &ctx.db,
            &ctx.hub,
            &mut ctx.undo,
            Some(UNTRACKED_STACK_ID),
            &dto,
        )
        .expect("footnote body");
    };
    let held = |ctx: &Ctx| {
        let comment = |id: EntityId| {
            let row = comment_controller::get(&ctx.db, &id)
                .expect("read")
                .expect("comment");
            (row.body, row.range_start, row.quote_exact)
        };
        (
            comment(in_merged),
            comment(elsewhere),
            comment_reply_controller::get(&ctx.db, &reply)
                .expect("read")
                .expect("reply")
                .body,
            footnote_controller::get(&ctx.db, &footnote)
                .expect("read")
                .expect("footnote")
                .body,
        )
    };

    type_all(&mut ctx, "typed since", 4);
    ctx.undo.undo(stack).expect("undo");
    assert_eq!(ctx.prose(first), "First.", "the merge itself is undone");
    let typed = |body: &str| body.to_string();
    assert_eq!(
        held(&ctx),
        (
            // Its text went back to what it was: so did its place in it.
            (typed("typed since"), 0, typed("x")),
            // Its text was left alone: it is where it followed its words to.
            (typed("typed since"), 4, typed("quote at 4")),
            typed("typed since"),
            typed("typed since"),
        )
    );

    type_all(&mut ctx, "typed after the undo", 6);
    ctx.undo.redo(stack).expect("redo");
    assert_eq!(ctx.prose(first), "First.\n\nSecond.");
    assert_eq!(
        held(&ctx),
        (
            (typed("typed after the undo"), 0, typed("x")),
            (typed("typed after the undo"), 6, typed("quote at 6")),
            typed("typed after the undo"),
            typed("typed after the undo"),
        )
    );
}
