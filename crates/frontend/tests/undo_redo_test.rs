// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Undo and redo through the commands the window uses, for two faults the
//! generated undo/redo code had and a regeneration could bring back:
//!
//! 1. **A second redo of a relationship change did nothing.** Setting or moving
//!    the items of a binder, then undo, redo, undo, redo, ended on the order from
//!    before the change: the first undo kept nothing for the second redo.
//! 2. **A cancelled group inside another took the other back with it.** The
//!    enclosing group's earlier commands were undone and dropped, and what it
//!    added after the cancel landed as separate undo entries.
//!
//! And one store fault of the same regeneration: removing a text left its id on
//! the footnotes anchored in it.

use frontend::AppContext;
use frontend::commands::{
    binder_commands, binder_item_commands, undo_redo_commands, work_commands,
};
use frontend::common::direct_access::binder::BinderRelationshipField;
use frontend::common::entities::{BinderItemRole, BinderItemSubRole};
use frontend::common::types::EntityId;
use frontend::direct_access::{
    BinderRelationshipDto, CreateBinderDto, CreateBinderItemDto, CreateWorkDto,
};

fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}

/// A Work with one binder, made on a stack of its own so that the stack under
/// test holds only what the test does.
fn binder() -> (AppContext, EntityId) {
    let ctx = AppContext::new();
    let setup = undo_redo_commands::create_new_stack(&ctx);
    let work = work_commands::create_orphan_work(
        &ctx,
        Some(setup),
        &CreateWorkDto {
            created_at: now(),
            updated_at: now(),
            title: "The Lighthouse".into(),
            ..Default::default()
        },
    )
    .expect("create work")
    .id;
    let binder = binder_commands::create_binder(
        &ctx,
        Some(setup),
        &CreateBinderDto {
            created_at: now(),
            updated_at: now(),
            uid: Default::default(),
            name: "Manuscript".into(),
            activated: true,
            binder_items: Vec::new(),
        },
        work,
        -1,
    )
    .expect("create binder")
    .id;
    (ctx, binder)
}

fn item(ctx: &AppContext, stack: Option<u64>, binder: EntityId, title: &str) -> EntityId {
    binder_item_commands::create_binder_item(
        ctx,
        stack,
        &CreateBinderItemDto {
            created_at: now(),
            updated_at: now(),
            title: title.into(),
            role: BinderItemRole::Item,
            sub_role: BinderItemSubRole::Scene,
            activated: true,
            is_exportable: true,
            ..Default::default()
        },
        binder,
        -1,
    )
    .expect("create item")
    .id
}

fn order(ctx: &AppContext, binder: EntityId) -> Vec<EntityId> {
    binder_commands::get_binder_relationship(ctx, &binder, &BinderRelationshipField::BinderItems)
        .expect("binder items")
}

/// Undo, redo, undo, redo after setting a binder's order: each redo puts the
/// new order back, the second as the first.
#[test]
fn every_redo_of_a_binder_order_set_puts_it_back() {
    let (ctx, binder) = binder();
    let setup = undo_redo_commands::create_new_stack(&ctx);
    let (a, b) = (
        item(&ctx, Some(setup), binder, "A"),
        item(&ctx, Some(setup), binder, "B"),
    );
    assert_eq!(order(&ctx, binder), vec![a, b]);
    let stack = undo_redo_commands::create_new_stack(&ctx);
    binder_commands::set_binder_relationship(
        &ctx,
        Some(stack),
        &BinderRelationshipDto {
            id: binder,
            field: BinderRelationshipField::BinderItems,
            right_ids: vec![b, a],
        },
    )
    .unwrap();
    assert_eq!(order(&ctx, binder), vec![b, a]);
    for round in 1..=3 {
        undo_redo_commands::undo(&ctx, Some(stack)).unwrap();
        assert_eq!(order(&ctx, binder), vec![a, b], "undo {round}");
        undo_redo_commands::redo(&ctx, Some(stack)).unwrap();
        assert_eq!(order(&ctx, binder), vec![b, a], "redo {round}");
    }
}

/// The same for an item moved within the binder.
#[test]
fn every_redo_of_a_binder_move_puts_it_back() {
    let (ctx, binder) = binder();
    let setup = undo_redo_commands::create_new_stack(&ctx);
    let a = item(&ctx, Some(setup), binder, "A");
    let b = item(&ctx, Some(setup), binder, "B");
    let c = item(&ctx, Some(setup), binder, "C");
    let stack = undo_redo_commands::create_new_stack(&ctx);
    binder_commands::move_binder_relationship(
        &ctx,
        Some(stack),
        &binder,
        &BinderRelationshipField::BinderItems,
        &[c],
        0,
    )
    .unwrap();
    assert_eq!(order(&ctx, binder), vec![c, a, b]);
    for round in 1..=3 {
        undo_redo_commands::undo(&ctx, Some(stack)).unwrap();
        assert_eq!(order(&ctx, binder), vec![a, b, c], "undo {round}");
        undo_redo_commands::redo(&ctx, Some(stack)).unwrap();
        assert_eq!(order(&ctx, binder), vec![c, a, b], "redo {round}");
    }
}

/// A group cancelled inside another takes back only what it added: the
/// enclosing group keeps its earlier commands, takes the later ones, and is one
/// undo entry.
#[test]
fn a_cancelled_inner_group_takes_back_only_its_own_commands() {
    let (ctx, binder) = binder();
    let stack = Some(undo_redo_commands::create_new_stack(&ctx));
    undo_redo_commands::begin_composite(&ctx, stack).unwrap();
    let first = item(&ctx, stack, binder, "Before the inner group");
    undo_redo_commands::begin_composite(&ctx, stack).unwrap();
    item(&ctx, stack, binder, "In the inner group");
    undo_redo_commands::cancel_composite(&ctx);
    assert_eq!(
        order(&ctx, binder),
        vec![first],
        "only the inner item is taken back"
    );
    let last = item(&ctx, stack, binder, "After the inner group");
    undo_redo_commands::end_composite(&ctx);
    assert_eq!(order(&ctx, binder), vec![first, last]);

    // One entry for the whole group.
    undo_redo_commands::undo(&ctx, stack).unwrap();
    assert_eq!(order(&ctx, binder), Vec::<EntityId>::new());
    assert!(
        !undo_redo_commands::can_undo(&ctx, stack),
        "nothing else on the stack"
    );
    undo_redo_commands::redo(&ctx, stack).unwrap();
    assert_eq!(order(&ctx, binder), vec![first, last]);
}

/// Removing a text clears it from the footnotes anchored in it: the footnote
/// reads as anchored nowhere, not in a text that no longer exists.
#[test]
fn a_removed_text_is_cleared_from_its_footnotes() {
    use frontend::commands::{content_commands, footnote_commands};
    use frontend::common::direct_access::footnote::FootnoteRelationshipField;
    use frontend::common::entities::ContentRole;
    use frontend::direct_access::{CreateContentDto, CreateFootnoteDto};

    let (ctx, binder) = binder();
    let stack = Some(undo_redo_commands::create_new_stack(&ctx));
    let scene = item(&ctx, stack, binder, "A scene");
    let text = content_commands::create_content(
        &ctx,
        stack,
        &CreateContentDto {
            created_at: now(),
            updated_at: now(),
            uid: Default::default(),
            activated: true,
            role: ContentRole::SceneText,
            data: "The keeper climbed the stair.[^1]\n".into(),
        },
        scene,
        -1,
    )
    .expect("create text")
    .id;
    let note = footnote_commands::create_orphan_footnote(
        &ctx,
        stack,
        &CreateFootnoteDto {
            created_at: now(),
            updated_at: now(),
            uid: Default::default(),
            content: Some(text),
            label: "1".into(),
            body: "Ninety-nine steps.".into(),
        },
    )
    .expect("create footnote")
    .id;
    let anchored = || {
        footnote_commands::get_footnote_relationship(
            &ctx,
            &note,
            &FootnoteRelationshipField::Content,
        )
        .unwrap()
    };
    assert_eq!(anchored(), vec![text]);

    content_commands::remove_content(&ctx, stack, &text).expect("remove text");
    assert_eq!(anchored(), Vec::<EntityId>::new());
    assert_eq!(
        footnote_commands::get_footnote(&ctx, &note)
            .unwrap()
            .unwrap()
            .content,
        None
    );
}
