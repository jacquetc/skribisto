// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The typed refusals of the binder and prose use cases, read from the error's text
//! alone: what a caller that receives only that text has to go by.
//!
//! Each is made by the real use case, through `frontend::commands`, which writes its
//! own name in front of the error. The text read is the error with its causes
//! (`{error:#}`).

use frontend::AppContext;
use frontend::binder_item_management::{
    CreateItemDto, CreateItemType, CreateRelation, Refusal, RenameDto, SplitSceneDto, tag_of,
    without_tag,
};
use frontend::commands::{
    binder_commands, binder_item_commands, binder_item_management_commands, content_commands,
    prose_management_commands, trash_management_commands, work_commands,
};
use frontend::common::entities::{BinderItemRole, BinderItemSubRole, ContentRole};
use frontend::direct_access::{
    CreateBinderDto, CreateBinderItemDto, CreateContentDto, CreateWorkDto,
};
use frontend::prose_management::{GetProseDto, ProseRole, SetProseDto, stale_revision};

/// A Work with one binder holding a Book, a scene with a line of prose, and the
/// Book's end: the Work, the binder, the scene.
fn project() -> (AppContext, u64, u64, u64) {
    let ctx = AppContext::new();
    let work = work_commands::create_orphan_work(&ctx, None, &CreateWorkDto::default())
        .expect("work")
        .id;
    let binder = binder_commands::create_binder(
        &ctx,
        None,
        &CreateBinderDto {
            name: "Manuscript".into(),
            activated: true,
            ..Default::default()
        },
        work,
        0,
    )
    .expect("binder")
    .id;
    let row = |role, sub_role, indent| {
        binder_item_commands::create_binder_item(
            &ctx,
            None,
            &CreateBinderItemDto {
                status: None,
                title: "Row".into(),
                role,
                sub_role,
                indent,
                activated: true,
                is_exportable: true,
                ..Default::default()
            },
            binder,
            -1,
        )
        .expect("row")
        .id
    };
    row(BinderItemRole::Folder, BinderItemSubRole::Book, 0);
    let scene = row(BinderItemRole::Item, BinderItemSubRole::Scene, 1);
    row(BinderItemRole::Item, BinderItemSubRole::BookEnd, 1);
    content_commands::create_content(
        &ctx,
        None,
        &CreateContentDto {
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            uid: frontend::common::uid::new_uid(),
            activated: true,
            role: ContentRole::SceneText,
            data: "One. Two.".into(),
        },
        scene,
        -1,
    )
    .expect("prose");
    (ctx, work, binder, scene)
}

/// The text a caller that is handed no error value has: the error and its causes.
fn text_of(error: &anyhow::Error) -> String {
    format!("{error:#}")
}

#[test]
fn a_rename_that_changes_nothing_says_so_in_its_text() {
    let (ctx, _work, _binder, scene) = project();
    let rename = || {
        binder_item_management_commands::rename(
            &ctx,
            None,
            &RenameDto {
                item_id: scene,
                title: "Dawn".into(),
            },
        )
    };
    rename().expect("the first rename");
    let text = text_of(&rename().expect_err("already so"));
    assert_eq!(tag_of(&text), Some(Refusal::NothingToDo), "{text}");
    // The use case is named once in front of it, and the tag is not for a writer.
    assert_eq!(text.matches("rename").count(), 1, "{text}");
    assert!(text.starts_with("rename: "), "{text}");
    assert!(!without_tag(&text).contains('['), "{text}");

    // Any other failure says no tag.
    let missing = binder_item_management_commands::rename(
        &ctx,
        None,
        &RenameDto {
            item_id: 9_999_999,
            title: "x".into(),
        },
    )
    .expect_err("no such item");
    let text = text_of(&missing);
    assert_eq!(tag_of(&text), None, "{text}");
    assert_eq!(text, "rename: item 9999999 does not exist");
}

#[test]
fn a_split_refused_for_its_text_says_so_in_its_text() {
    let (ctx, _work, _binder, scene) = project();
    let refused = binder_item_management_commands::split_scene(
        &ctx,
        None,
        &SplitSceneDto {
            source_id: scene,
            before_text: format!("{}Lost?\n", "> ".repeat(1200)),
            after_text: "After.".into(),
            before_synopsis: String::new(),
            after_synopsis: String::new(),
            new_title: "Second half".into(),
        },
    )
    .expect_err("refused");
    let text = text_of(&refused);
    assert_eq!(tag_of(&text), Some(Refusal::TextNotStorable), "{text}");
    assert_eq!(text.matches("split_scene").count(), 1, "{text}");
}

#[test]
fn the_two_refusals_of_a_create_say_so_in_their_text() {
    let (ctx, work, binder, scene) = project();
    let create = |anchor_id, anchor_is_binder, create_type, relation| {
        binder_item_management_commands::create_item(
            &ctx,
            None,
            &CreateItemDto {
                work_id: work,
                anchor_id,
                anchor_is_binder,
                create_type,
                relation,
                title: "New".into(),
            },
        )
    };

    // The book already ends: an End of Book at the end of the binder ends nothing.
    let refused = create(
        Some(binder),
        true,
        CreateItemType::EndOfBook,
        CreateRelation::Child,
    )
    .expect_err("no book to end");
    let text = text_of(&refused);
    assert_eq!(tag_of(&text), Some(Refusal::NoBookToEnd), "{text}");
    assert!(
        refused
            .downcast_ref::<frontend::binder_item_management::NoBookToEnd>()
            .is_some()
    );

    trash_management_commands::trash_binder_items(
        &ctx,
        None,
        &trash_management::TrashBinderItemsDto {
            work_id: work,
            binder_item_ids: vec![scene as i64],
            origin_binder_id: binder as i64,
        },
    )
    .expect("trash the scene");
    let refused = create(
        Some(scene),
        false,
        CreateItemType::Scene,
        CreateRelation::Sibling,
    )
    .expect_err("anchored in the trash");
    let text = text_of(&refused);
    assert_eq!(tag_of(&text), Some(Refusal::AnchorInTrash), "{text}");
    assert_eq!(
        refused
            .downcast_ref::<frontend::binder_item_management::AnchorInTrash>()
            .map(|e| e.item),
        Some(scene)
    );
    assert!(!without_tag(&text).contains('['), "{text}");
}

#[test]
fn a_write_from_an_outdated_reading_gives_the_rows_revision_in_its_text() {
    let (ctx, _work, _binder, scene) = project();
    let read = prose_management_commands::get_prose(
        &ctx,
        &GetProseDto {
            item_id: scene,
            role: ProseRole::SceneText,
        },
    )
    .expect("get_prose");
    let write = |base: &str| {
        prose_management_commands::set_prose(
            &ctx,
            &SetProseDto {
                item_id: scene,
                role: ProseRole::SceneText,
                run: read.run.clone(),
                block: read.block.clone(),
                document: read.document.clone(),
                base_revision: Some(base.to_string()),
                ..Default::default()
            },
        )
    };
    write(&read.revision).expect("the reading is current");

    let outdated = "0".repeat(read.revision.len());
    let refused = write(&outdated).expect_err("an outdated reading");
    let text = text_of(&refused);
    assert_eq!(
        stale_revision(&text),
        Some(read.revision.as_str()),
        "{text}"
    );
    assert!(text.starts_with("set_prose: "), "{text}");
    assert_eq!(tag_of(&text), None, "not one of the binder's refusals");

    // Any other failure gives no revision.
    let missing = prose_management_commands::get_prose(
        &ctx,
        &GetProseDto {
            item_id: 9_999_999,
            role: ProseRole::SceneText,
        },
    )
    .expect_err("no such item");
    assert_eq!(stale_revision(&text_of(&missing)), None);
}

/// A scene of its own after the others, holding `text`.
fn scene_with(ctx: &AppContext, binder: u64, text: &str) -> u64 {
    let scene = binder_item_commands::create_binder_item(
        ctx,
        None,
        &CreateBinderItemDto {
            status: None,
            title: "Another".into(),
            role: BinderItemRole::Item,
            sub_role: BinderItemSubRole::Scene,
            indent: 1,
            activated: true,
            is_exportable: true,
            ..Default::default()
        },
        binder,
        2,
    )
    .expect("scene")
    .id;
    content_commands::create_content(
        ctx,
        None,
        &CreateContentDto {
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            uid: frontend::common::uid::new_uid(),
            activated: true,
            role: ContentRole::SceneText,
            data: text.into(),
        },
        scene,
        -1,
    )
    .expect("prose");
    scene
}

#[test]
fn a_reindent_that_moves_nothing_says_so_in_its_text() {
    let (ctx, _work, binder, scene) = project();
    let book = binder_commands::get_binder_relationship(
        &ctx,
        &binder,
        &frontend::common::direct_access::binder::BinderRelationshipField::BinderItems,
    )
    .expect("items")[0];
    // The Book stands at the top: it cannot be outdented.
    let refused = binder_item_management_commands::reindent(
        &ctx,
        None,
        &frontend::binder_item_management::ReindentDto {
            item_ids: vec![book],
            delta: -1,
        },
    )
    .expect_err("nothing to outdent");
    let text = text_of(&refused);
    assert_eq!(tag_of(&text), Some(Refusal::NothingToDo), "{text}");
    assert!(text.starts_with("reindent: "), "{text}");
    assert_eq!(text.matches("reindent").count(), 1, "{text}");
    let _ = scene;
}

#[test]
fn a_merge_whose_joined_text_is_refused_says_so_in_its_text() {
    let (ctx, work, binder, _scene) = project();
    let lists =
        |inside: usize, word: &str| format!("{}{}{word}", " ".repeat(inside), "- ".repeat(60));
    let first = scene_with(&ctx, binder, &lists(0, "first"));
    let second = scene_with(&ctx, binder, &lists(120, "second"));
    let refused = binder_item_management_commands::merge_two_scenes(
        &ctx,
        None,
        &frontend::binder_item_management::MergeTwoScenesDto {
            work_id: work,
            target_id: first,
            source_id: second,
        },
    )
    .expect_err("the joined text is refused");
    let text = text_of(&refused);
    assert_eq!(tag_of(&text), Some(Refusal::TextNotStorable), "{text}");
    assert_eq!(text.matches("merge_two_scenes").count(), 1, "{text}");
}

/// A rename undone and done again is the same command: a rename after it that changes
/// nothing still says so, named once.
#[test]
fn a_rename_undone_and_redone_still_says_its_refusal_once() {
    use frontend::commands::undo_redo_commands;
    let (ctx, _work, _binder, scene) = project();
    let stack = Some(0);
    let rename = |title: &str| {
        binder_item_management_commands::rename(
            &ctx,
            stack,
            &RenameDto {
                item_id: scene,
                title: title.into(),
            },
        )
    };
    rename("Dawn").expect("rename");
    undo_redo_commands::undo(&ctx, stack).expect("undo");
    undo_redo_commands::redo(&ctx, stack).expect("redo");
    let text = text_of(&rename("Dawn").expect_err("already so"));
    assert_eq!(tag_of(&text), Some(Refusal::NothingToDo), "{text}");
    assert_eq!(text.matches("rename").count(), 1, "{text}");
}
