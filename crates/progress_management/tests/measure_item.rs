// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `measure_item`: what an item and its subtree measure against a goal, by the rules the
//! goal readouts use.

use std::sync::Arc;

use common::database::db_context::DbContext;
use common::entities::{BinderItemRole, BinderItemSubRole, ContentRole, GoalUnit};
use common::event::EventHub;
use common::types::EntityId;
use common::undo_redo::UndoRedoManager;
use direct_access::binder::binder_controller;
use direct_access::binder::dtos::CreateBinderDto;
use direct_access::binder_item::binder_item_controller;
use direct_access::binder_item::dtos::CreateBinderItemDto;
use direct_access::content::content_controller;
use direct_access::content::dtos::CreateContentDto;
use direct_access::root::dtos::CreateRootDto;
use direct_access::root::root_controller;
use direct_access::work::dtos::CreateWorkDto;
use direct_access::work::work_controller;
use progress_management::progress_management_controller::measure_item;
use progress_management::{MeasureCountingMethod, MeasureItemDto, MeasureUnit, MeasuredItemDto};

struct Ctx {
    db: DbContext,
    hub: Arc<EventHub>,
    undo: UndoRedoManager,
    work: EntityId,
    binder: EntityId,
}

impl Ctx {
    fn new(unit: GoalUnit) -> Self {
        Self::new_in(unit, &[])
    }

    /// A project whose own language list is `language`.
    fn new_in(unit: GoalUnit, language: &[&str]) -> Self {
        let db = DbContext::new().expect("store");
        let hub = Arc::new(EventHub::new());
        let mut undo = UndoRedoManager::new();
        let root = root_controller::create_orphan(&db, &hub, &CreateRootDto::default())
            .expect("root")
            .id;
        let work = work_controller::create(
            &db,
            &hub,
            &mut undo,
            None,
            &CreateWorkDto {
                goal_unit: unit,
                dict_language: language.iter().map(|tag| tag.to_string()).collect(),
                ..Default::default()
            },
            root,
            -1,
        )
        .expect("work")
        .id;
        let binder = binder_controller::create(
            &db,
            &hub,
            &mut undo,
            None,
            &CreateBinderDto {
                activated: true,
                ..Default::default()
            },
            work,
            -1,
        )
        .expect("binder")
        .id;
        Ctx {
            db,
            hub,
            undo,
            work,
            binder,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        role: BinderItemRole,
        sub_role: BinderItemSubRole,
        indent: i64,
        exportable: bool,
        goal: i64,
        prose: Option<&str>,
    ) -> EntityId {
        let id = binder_item_controller::create(
            &self.db,
            &self.hub,
            &mut self.undo,
            None,
            &CreateBinderItemDto {
                status: None,
                role,
                sub_role,
                indent,
                activated: true,
                is_exportable: exportable,
                word_count_goal: goal,
                char_count_goal: goal * 6,
                ..Default::default()
            },
            self.binder,
            -1,
        )
        .expect("row")
        .id;
        if let Some(prose) = prose {
            content_controller::create(
                &self.db,
                &self.hub,
                &mut self.undo,
                None,
                &CreateContentDto {
                    role: ContentRole::SceneText,
                    activated: true,
                    data: prose.into(),
                    ..Default::default()
                },
                id,
                -1,
            )
            .expect("prose");
        }
        id
    }

    /// An exported scene at `indent` holding `prose`, in the language list `language`.
    fn scene_in(&mut self, indent: i64, language: &[&str], prose: &str) -> EntityId {
        let id = binder_item_controller::create(
            &self.db,
            &self.hub,
            &mut self.undo,
            None,
            &CreateBinderItemDto {
                status: None,
                role: BinderItemRole::Item,
                sub_role: BinderItemSubRole::Scene,
                indent,
                activated: true,
                is_exportable: true,
                dict_language: language.iter().map(|tag| tag.to_string()).collect(),
                ..Default::default()
            },
            self.binder,
            -1,
        )
        .expect("row")
        .id;
        content_controller::create(
            &self.db,
            &self.hub,
            &mut self.undo,
            None,
            &CreateContentDto {
                role: ContentRole::SceneText,
                activated: true,
                data: prose.into(),
                ..Default::default()
            },
            id,
            -1,
        )
        .expect("prose");
        id
    }

    /// The project's total, as `count_words` reports it.
    fn count_words(&self) -> i64 {
        let mut operations = common::long_operation::LongOperationManager::new();
        let op = progress_management::progress_management_controller::count_words(
            &self.db,
            &self.hub,
            &mut operations,
            &progress_management::CountWordsDto { work_id: self.work },
        )
        .expect("start the count");
        assert!(
            operations
                .completion_signal()
                .wait_for(&op, Some(std::time::Duration::from_secs(30))),
            "the count finishes"
        );
        progress_management::progress_management_controller::get_count_words_result(
            &operations,
            &op,
        )
        .expect("read the result")
        .expect("a finished count has a result")
        .total_word_count
    }

    fn measure_auto(&self, item: EntityId) -> MeasuredItemDto {
        measure_item(
            &self.db,
            &self.hub,
            &MeasureItemDto {
                work_id: self.work,
                item_id: item,
                counting_method: MeasureCountingMethod::Auto,
            },
        )
        .expect("measure")
    }

    fn measure(&self, item: EntityId) -> anyhow::Result<MeasuredItemDto> {
        measure_item(
            &self.db,
            &self.hub,
            &MeasureItemDto {
                work_id: self.work,
                item_id: item,
                counting_method: MeasureCountingMethod::Whitespace,
            },
        )
    }
}

#[test]
fn a_chapter_measures_its_live_exported_prose_and_reports_its_own_goal() {
    use BinderItemRole::{Folder, Item};
    use BinderItemSubRole::{ChapterScene, Note, Scene};
    let mut ctx = Ctx::new(GoalUnit::Words);
    let chapter = ctx.row(
        Folder,
        ChapterScene,
        0,
        true,
        2000,
        Some("Chapter opening words."),
    );
    let scene = ctx.row(Item, Scene, 1, true, 800, Some("One two three four."));
    ctx.row(Item, Scene, 1, false, 0, Some("Excluded from the export."));
    ctx.row(Item, Note, 1, true, 50, Some("A note is not manuscript."));
    let after = ctx.row(Folder, ChapterScene, 0, true, 0, Some("Next chapter."));

    let m = ctx.measure(chapter).expect("measure");
    assert!(m.has_own_prose);
    assert_eq!(m.own_words, 3);
    assert_eq!(
        m.subtree_words, 7,
        "its own three and the exported scene's four"
    );
    assert_eq!(
        m.subtree_chars,
        ("Chapter opening words.".len() + "One two three four.".len()) as i64
    );
    assert_eq!(m.unit, MeasureUnit::Words);
    assert_eq!(m.goal, 2000);
    assert_eq!((m.descendant_goal_total, m.descendant_goal_items), (800, 1));

    let leaf = ctx.measure(scene).expect("measure");
    assert_eq!((leaf.own_words, leaf.subtree_words, leaf.goal), (4, 4, 800));
    assert_eq!(ctx.measure(after).expect("measure").subtree_words, 2);
    assert!(ctx.measure(9_999_999).is_err());
}

#[test]
fn the_goal_is_in_the_projects_unit() {
    use BinderItemRole::Item;
    let mut ctx = Ctx::new(GoalUnit::Characters);
    let scene = ctx.row(
        Item,
        BinderItemSubRole::Scene,
        0,
        true,
        100,
        Some("Six chars"),
    );
    let m = ctx.measure(scene).expect("measure");
    assert_eq!(m.unit, MeasureUnit::Characters);
    assert_eq!(
        m.goal, 600,
        "the character target, never the word one converted"
    );
    assert_eq!(m.subtree_chars, 9);
}

/// One rule for every count: an item is counted by its own language, and by the
/// project's when it names none. `measure_item` counted an item naming none as if the
/// project had no language, and `count_words` counted every item by the project's
/// whatever its own, so a book's goal and the project's total gave two numbers for the
/// same words.
#[test]
fn an_item_and_the_project_total_count_by_the_same_language() {
    use BinderItemRole::Folder;
    // Two words by the Unicode rule, eleven where each character is one.
    let katakana = "カタカナ コンピューター";
    let mut ctx = Ctx::new_in(GoalUnit::Words, &["ja"]);
    let book = ctx.row(Folder, BinderItemSubRole::Book, 0, true, 0, None);
    let untagged = ctx.scene_in(1, &[], katakana);
    let english = ctx.scene_in(1, &["en"], katakana);

    assert_eq!(
        ctx.measure_auto(untagged).own_words,
        11,
        "no language of its own: the project's, Japanese"
    );
    assert_eq!(
        ctx.measure_auto(english).own_words,
        2,
        "its own language, whatever the project's"
    );
    assert_eq!(ctx.measure_auto(book).subtree_words, 13);
    assert_eq!(
        ctx.count_words(),
        13,
        "the project's total is the sum of what each item reads"
    );
}

/// An item is meant to hold one row of scene prose. Where a file gives it two, the one
/// measured is the first, the row an editor opens: the last one used to be taken, so the
/// figure beside a text was not that text's.
#[test]
fn an_item_with_two_rows_of_prose_is_measured_by_the_one_an_editor_opens() {
    let mut ctx = Ctx::new(GoalUnit::Words);
    let scene = ctx.scene_in(0, &["en-US"], "One two three.");
    content_controller::create(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        None,
        &CreateContentDto {
            role: ContentRole::SceneText,
            activated: true,
            data: "A second row, of eight words in all.".into(),
            ..Default::default()
        },
        scene,
        -1,
    )
    .expect("second row");
    let measured = ctx.measure_auto(scene);
    assert_eq!(measured.own_words, 3);
    assert_eq!(measured.subtree_words, 3);
    assert_eq!(
        ctx.count_words(),
        3,
        "the project's total counts the same row, not the sum of both"
    );
}
