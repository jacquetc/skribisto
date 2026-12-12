// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `create_item`, `reindent` and `rename`: the binder's own create, indent and rename
//! rules as use cases, each one undo step.

use std::sync::Arc;

use binder_item_management::binder_item_management_controller as feature;
use binder_item_management::{
    CreateItemDto, CreateItemResultDto, CreateItemType, CreateRelation, ReindentDto, RenameDto,
};
use common::database::db_context::DbContext;
use common::direct_access::binder::BinderRelationshipField;
use common::direct_access::binder_item::BinderItemRelationshipField;
use common::entities::{BinderItemRole, BinderItemSubRole, ChapterMode, ContentRole};
use common::event::EventHub;
use common::types::EntityId;
use common::undo_redo::UndoRedoManager;
use direct_access::binder::binder_controller;
use direct_access::binder::dtos::CreateBinderDto;
use direct_access::binder_item::binder_item_controller;
use direct_access::binder_item::dtos::{BinderItemDto, CreateBinderItemDto};
use direct_access::content::content_controller;
use direct_access::content::dtos::{ContentDto, CreateContentDto};
use direct_access::root::dtos::CreateRootDto;
use direct_access::root::root_controller;
use direct_access::work::dtos::CreateWorkDto;
use direct_access::work::work_controller;

struct Ctx {
    db: DbContext,
    hub: Arc<EventHub>,
    undo: UndoRedoManager,
    work: EntityId,
    binder: EntityId,
    stack: u64,
}

impl Ctx {
    fn new(mode: ChapterMode) -> Self {
        let db = DbContext::new().expect("store");
        let hub = Arc::new(EventHub::new());
        let mut undo = UndoRedoManager::new();
        undo.set_event_hub(&hub);
        let root = root_controller::create_orphan(&db, &hub, &CreateRootDto::default())
            .expect("root")
            .id;
        let work = work_controller::create(
            &db,
            &hub,
            &mut undo,
            None,
            &CreateWorkDto {
                chapter_mode: mode,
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
        let stack = undo.create_new_stack();
        Ctx {
            db,
            hub,
            undo,
            work,
            binder,
            stack,
        }
    }

    /// Append a row straight through direct access, as a loaded project holds it.
    fn row(&mut self, role: BinderItemRole, sub_role: BinderItemSubRole, indent: i64) -> EntityId {
        binder_item_controller::create(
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
                is_exportable: true,
                ..Default::default()
            },
            self.binder,
            -1,
        )
        .expect("row")
        .id
    }

    fn order(&self) -> Vec<EntityId> {
        binder_controller::get_relationship(
            &self.db,
            &self.binder,
            &BinderRelationshipField::BinderItems,
        )
        .expect("order")
    }

    fn item(&self, id: EntityId) -> BinderItemDto {
        binder_item_controller::get(&self.db, &id)
            .expect("read")
            .expect("item")
    }

    fn create(
        &mut self,
        anchor: Option<EntityId>,
        create_type: CreateItemType,
        relation: CreateRelation,
    ) -> anyhow::Result<CreateItemResultDto> {
        feature::create_item(
            &self.db,
            &self.hub,
            &mut self.undo,
            Some(self.stack),
            &CreateItemDto {
                work_id: self.work,
                anchor_id: anchor,
                anchor_is_binder: false,
                create_type,
                relation,
                title: "New".into(),
            },
        )
    }

    fn reindent(&mut self, ids: &[EntityId], delta: i64) -> anyhow::Result<Vec<EntityId>> {
        feature::reindent(
            &self.db,
            &self.hub,
            &mut self.undo,
            Some(self.stack),
            &ReindentDto {
                item_ids: ids.to_vec(),
                delta,
            },
        )
        .map(|r| r.changed_ids)
    }

    fn rename(&mut self, id: EntityId, title: &str) -> anyhow::Result<()> {
        feature::rename(
            &self.db,
            &self.hub,
            &mut self.undo,
            Some(self.stack),
            &RenameDto {
                item_id: id,
                title: title.into(),
            },
        )
    }

    fn rows_of(&self, id: EntityId) -> Vec<ContentDto> {
        let ids = binder_item_controller::get_relationship(
            &self.db,
            &id,
            &BinderItemRelationshipField::Contents,
        )
        .expect("contents");
        content_controller::get_multi(&self.db, &ids)
            .expect("rows")
            .into_iter()
            .flatten()
            .collect()
    }

    fn undo(&mut self) {
        self.undo.undo(Some(self.stack)).expect("undo");
    }

    fn redo(&mut self) {
        self.undo.redo(Some(self.stack)).expect("redo");
    }
}

// ── create_item ──────────────────────────────────────────────────────────────────

#[test]
fn a_chapter_added_to_a_book_lands_before_its_end_and_takes_the_chapter_mode() {
    for (mode, role) in [
        (ChapterMode::Folder, BinderItemRole::Folder),
        (ChapterMode::Flat, BinderItemRole::Item),
    ] {
        let mut ctx = Ctx::new(mode);
        let book = ctx.row(BinderItemRole::Folder, BinderItemSubRole::Book, 0);
        let end = ctx.row(BinderItemRole::Item, BinderItemSubRole::BookEnd, 1);
        let made = ctx
            .create(Some(book), CreateItemType::Chapter, CreateRelation::Child)
            .expect("create");
        assert_eq!(
            ctx.order(),
            vec![book, made.item_id, end],
            "End of Book stays last"
        );
        assert_eq!(
            (made.position, made.indent, made.binder_id),
            (1, 1, ctx.binder)
        );
        let item = ctx.item(made.item_id);
        assert_eq!(
            (item.role, item.sub_role),
            (role, BinderItemSubRole::ChapterScene)
        );
        assert!(item.is_exportable);
        assert!(item.activated);
        assert_eq!(item.title, "New");
        assert!(!item.uid.is_nil());
        assert_eq!(item.uid, made.uid);
        assert!(
            ctx.rows_of(made.item_id).is_empty(),
            "no content row is made with it"
        );
    }
}

#[test]
fn a_note_starts_out_of_the_export() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let folder = ctx.row(BinderItemRole::Folder, BinderItemSubRole::Note, 0);
    // A story-bible entry is a note in its tail of offers: a sibling, never a child.
    for (create_type, relation) in [
        (CreateItemType::Note, CreateRelation::Child),
        (CreateItemType::StoryBibleEntry, CreateRelation::Sibling),
    ] {
        let made = ctx
            .create(Some(folder), create_type, relation)
            .expect("create");
        assert!(!ctx.item(made.item_id).is_exportable);
    }
    let made = ctx
        .create(
            Some(folder),
            CreateItemType::NoteFolder,
            CreateRelation::Sibling,
        )
        .expect("create");
    assert!(
        !ctx.item(made.item_id).is_exportable,
        "a note folder is a note too"
    );
}

#[test]
fn only_what_the_anchor_offers_can_be_created() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let book = ctx.row(BinderItemRole::Folder, BinderItemSubRole::Book, 0);
    let scene = ctx.row(BinderItemRole::Item, BinderItemSubRole::Scene, 1);
    // A scene offers no child.
    assert!(
        ctx.create(Some(scene), CreateItemType::Scene, CreateRelation::Child)
            .is_err()
    );
    // A book offers one End of Book, and not a second.
    ctx.create(Some(book), CreateItemType::EndOfBook, CreateRelation::Child)
        .expect("the first end");
    assert!(
        ctx.create(Some(book), CreateItemType::EndOfBook, CreateRelation::Child)
            .is_err()
    );
    assert!(
        ctx.create(
            Some(scene),
            CreateItemType::EndOfBook,
            CreateRelation::Sibling
        )
        .is_err(),
        "not from inside the book either"
    );
    assert!(
        ctx.create(
            Some(9_999_999),
            CreateItemType::Scene,
            CreateRelation::Sibling
        )
        .is_err()
    );
}

#[test]
fn siblings_follow_the_whole_subtree_and_a_parent_sibling_closes_the_chapter() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let chapter = ctx.row(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 0);
    let s1 = ctx.row(BinderItemRole::Item, BinderItemSubRole::Scene, 1);
    let s2 = ctx.row(BinderItemRole::Item, BinderItemSubRole::Scene, 1);
    let next = ctx
        .create(Some(s1), CreateItemType::Scene, CreateRelation::Sibling)
        .expect("scene");
    assert_eq!(ctx.order(), vec![chapter, s1, next.item_id, s2]);
    assert_eq!(next.indent, 1);
    let after = ctx
        .create(
            Some(s1),
            CreateItemType::Chapter,
            CreateRelation::ParentSibling,
        )
        .expect("chapter");
    assert_eq!(
        ctx.order(),
        vec![chapter, s1, next.item_id, s2, after.item_id]
    );
    assert_eq!(after.indent, 0);
}

#[test]
fn without_an_anchor_or_on_a_binder_an_item_goes_to_the_top_level() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let first = ctx.row(BinderItemRole::Folder, BinderItemSubRole::Book, 0);
    let made = ctx
        .create(None, CreateItemType::Book, CreateRelation::Sibling)
        .expect("create");
    assert_eq!(ctx.order(), vec![first, made.item_id]);
    assert_eq!(made.indent, 0);
    let on_binder = feature::create_item(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        Some(ctx.stack),
        &CreateItemDto {
            work_id: ctx.work,
            anchor_id: Some(ctx.binder),
            anchor_is_binder: true,
            create_type: CreateItemType::Folder,
            relation: CreateRelation::Sibling,
            title: String::new(),
        },
    )
    .expect("create on the binder");
    assert_eq!(ctx.order().last(), Some(&on_binder.item_id));
    // On a binder, a child goes to the binder's top, as the outline places it.
    let top = feature::create_item(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        Some(ctx.stack),
        &CreateItemDto {
            work_id: ctx.work,
            anchor_id: Some(ctx.binder),
            anchor_is_binder: true,
            create_type: CreateItemType::Folder,
            relation: CreateRelation::Child,
            title: String::new(),
        },
    )
    .expect("create at the top");
    assert_eq!(ctx.order().first(), Some(&top.item_id));
    // A binder of another work is refused.
    let foreign = feature::create_item(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        Some(ctx.stack),
        &CreateItemDto {
            work_id: ctx.work,
            anchor_id: Some(9_999_999),
            anchor_is_binder: true,
            create_type: CreateItemType::Folder,
            relation: CreateRelation::Sibling,
            title: String::new(),
        },
    );
    assert!(foreign.is_err());
}

#[test]
fn an_anchor_in_another_work_is_refused() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let mut other = Ctx::new(ChapterMode::Folder);
    let foreign = other.row(BinderItemRole::Item, BinderItemSubRole::Scene, 0);
    // Two stores: the id does not exist in this one at all.
    assert!(
        ctx.create(
            Some(foreign),
            CreateItemType::Scene,
            CreateRelation::Sibling
        )
        .is_err()
    );
}

#[test]
fn a_create_is_one_undo_step_and_its_redo_brings_back_the_same_row() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let scene = ctx.row(BinderItemRole::Item, BinderItemSubRole::Scene, 0);
    let made = ctx
        .create(Some(scene), CreateItemType::Scene, CreateRelation::Sibling)
        .expect("create");
    ctx.undo();
    assert_eq!(ctx.order(), vec![scene]);
    assert!(
        binder_item_controller::get(&ctx.db, &made.item_id)
            .expect("read")
            .is_none()
    );
    ctx.redo();
    assert_eq!(ctx.order(), vec![scene, made.item_id]);
    assert_eq!(ctx.item(made.item_id).uid, made.uid);
}

/// Nothing is created from a row in the trash: it is not on screen to create from, and
/// what lands beside or inside it is born in the trash's subtree.
#[test]
fn a_trashed_anchor_is_refused() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let chapter = ctx.row(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 0);
    let scene = ctx.row(BinderItemRole::Item, BinderItemSubRole::Scene, 1);
    for id in [chapter, scene] {
        let mut dto: direct_access::binder_item::dtos::UpdateBinderItemDto = ctx.item(id).into();
        dto.activated = false;
        binder_item_controller::update(&ctx.db, &ctx.hub, &mut ctx.undo, None, &dto)
            .expect("trash");
    }
    let before = ctx.order();
    for (anchor, create_type, relation) in [
        (chapter, CreateItemType::Scene, CreateRelation::Child),
        (chapter, CreateItemType::Chapter, CreateRelation::Sibling),
        (scene, CreateItemType::Scene, CreateRelation::Sibling),
        (
            scene,
            CreateItemType::Chapter,
            CreateRelation::ParentSibling,
        ),
    ] {
        let refused = ctx.create(Some(anchor), create_type, relation);
        assert!(refused.is_err(), "from trashed row {anchor}");
    }
    assert_eq!(ctx.order(), before);
}

/// An End of Book is created where a book is open, and nowhere else: not in a binder
/// with no book, not after a book that already ends, not beside a row outside any book.
/// At the top level it ends the last book when that one is still open, which is what
/// the outline's root menu offers it for.
#[test]
fn an_end_of_book_needs_a_book_to_end() {
    let end = |ctx: &mut Ctx, anchor: Option<EntityId>, on_binder: bool, relation| {
        feature::create_item(
            &ctx.db,
            &ctx.hub,
            &mut ctx.undo,
            Some(ctx.stack),
            &CreateItemDto {
                work_id: ctx.work,
                anchor_id: anchor,
                anchor_is_binder: on_binder,
                create_type: CreateItemType::EndOfBook,
                relation,
                title: String::new(),
            },
        )
    };

    // No book at all: nothing to end, from any door.
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let note = ctx.row(BinderItemRole::Item, BinderItemSubRole::Note, 0);
    let binder = ctx.binder;
    assert!(end(&mut ctx, None, false, CreateRelation::Sibling).is_err());
    assert!(end(&mut ctx, Some(binder), true, CreateRelation::Sibling).is_err());
    assert!(end(&mut ctx, Some(binder), true, CreateRelation::Child).is_err());
    assert!(
        end(&mut ctx, Some(note), false, CreateRelation::Sibling).is_err(),
        "beside a note outside any book"
    );
    assert_eq!(ctx.order(), vec![note]);

    // A book still open: the top level ends it, at the binder's end.
    let book = ctx.row(BinderItemRole::Folder, BinderItemSubRole::Book, 0);
    let chapter = ctx.row(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 1);
    assert!(
        end(&mut ctx, Some(binder), true, CreateRelation::Child).is_err(),
        "at the binder's top, before the book opens"
    );
    let made = end(&mut ctx, None, false, CreateRelation::Sibling).expect("the book is open");
    assert_eq!(ctx.order(), vec![note, book, chapter, made.item_id]);
    assert_eq!(ctx.item(made.item_id).sub_role, BinderItemSubRole::BookEnd);

    // It ends now: no second end, from the top level or from inside.
    assert!(end(&mut ctx, None, false, CreateRelation::Sibling).is_err());
    assert!(end(&mut ctx, Some(binder), true, CreateRelation::Sibling).is_err());
    assert!(end(&mut ctx, Some(book), false, CreateRelation::Child).is_err());
    assert!(end(&mut ctx, Some(chapter), false, CreateRelation::Sibling).is_err());

    // A trashed end closes nothing: the book is open again.
    let mut dto: direct_access::binder_item::dtos::UpdateBinderItemDto =
        ctx.item(made.item_id).into();
    dto.activated = false;
    binder_item_controller::update(&ctx.db, &ctx.hub, &mut ctx.undo, None, &dto).expect("trash");
    end(&mut ctx, Some(book), false, CreateRelation::Child).expect("the book's own end");

    // A book opened by a Book Begin row, which has no folder around its chapters.
    let mut flat = Ctx::new(ChapterMode::Flat);
    let begin = flat.row(BinderItemRole::Item, BinderItemSubRole::BookBegin, 0);
    let chapter = flat.row(BinderItemRole::Item, BinderItemSubRole::ChapterScene, 0);
    let closed = end(&mut flat, Some(chapter), false, CreateRelation::Sibling).expect("open");
    assert_eq!(flat.order(), vec![begin, chapter, closed.item_id]);
    assert!(
        end(&mut flat, Some(chapter), false, CreateRelation::Sibling).is_err(),
        "the flat book ends already: the gate on a Book folder did not see it"
    );
}

/// A book whose own End of Book, the one inside it, went to the trash is open again:
/// it can be given a new end from inside, from the book or from one of its chapters.
/// The gate on a Book folder counted the trashed row and refused.
#[test]
fn a_book_whose_end_is_in_the_trash_can_be_given_a_new_one() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let book = ctx.row(BinderItemRole::Folder, BinderItemSubRole::Book, 0);
    let chapter = ctx.row(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 1);
    let first = ctx
        .create(Some(book), CreateItemType::EndOfBook, CreateRelation::Child)
        .expect("the book is open");
    assert_eq!(ctx.item(first.item_id).indent, 1, "inside the book");
    assert!(
        ctx.create(Some(book), CreateItemType::EndOfBook, CreateRelation::Child)
            .is_err(),
        "one end a book"
    );

    let mut dto: direct_access::binder_item::dtos::UpdateBinderItemDto =
        ctx.item(first.item_id).into();
    dto.activated = false;
    binder_item_controller::update(&ctx.db, &ctx.hub, &mut ctx.undo, None, &dto).expect("trash");

    let second = ctx
        .create(Some(book), CreateItemType::EndOfBook, CreateRelation::Child)
        .expect("the trashed end closes nothing");
    assert_eq!(
        ctx.item(second.item_id).sub_role,
        BinderItemSubRole::BookEnd
    );
    assert!(ctx.order().contains(&chapter));
    assert!(
        ctx.create(Some(book), CreateItemType::EndOfBook, CreateRelation::Child)
            .is_err(),
        "and the new one ends it"
    );
}

// ── reindent ─────────────────────────────────────────────────────────────────────

/// A parent and its child indented together stay parent and child, in whichever order
/// they are named: the rows are taken as the binder lists them. Named child first,
/// the child was capped on the parent before it moved and came out beside it.
#[test]
fn a_parent_and_its_child_indent_together_in_whichever_order_they_are_named() {
    for child_first in [false, true] {
        let mut ctx = Ctx::new(ChapterMode::Folder);
        let above = ctx.row(BinderItemRole::Folder, BinderItemSubRole::None, 0);
        let parent = ctx.row(BinderItemRole::Folder, BinderItemSubRole::None, 0);
        let child = ctx.row(BinderItemRole::Item, BinderItemSubRole::Note, 1);
        let named = if child_first {
            [child, parent]
        } else {
            [parent, child]
        };
        let changed = ctx.reindent(&named, 1).expect("indent");
        assert_eq!(changed.len(), 2, "child first: {child_first}");
        assert_eq!(ctx.item(above).indent, 0);
        assert_eq!(ctx.item(parent).indent, 1, "child first: {child_first}");
        assert_eq!(ctx.item(child).indent, 2, "child first: {child_first}");
        // And back, as one step each way.
        ctx.reindent(&named, -1).expect("outdent");
        assert_eq!((ctx.item(parent).indent, ctx.item(child).indent), (0, 1));
    }
}

#[test]
fn indent_caps_on_the_row_above_and_outdent_stops_at_the_top() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let a = ctx.row(BinderItemRole::Folder, BinderItemSubRole::None, 0);
    let b = ctx.row(BinderItemRole::Item, BinderItemSubRole::Note, 0);
    let c = ctx.row(BinderItemRole::Item, BinderItemSubRole::Note, 1);

    assert!(
        ctx.reindent(&[a], 1).is_err(),
        "the first row has nothing to nest under"
    );
    assert_eq!(ctx.reindent(&[b], 1).expect("indent"), vec![b]);
    assert_eq!(ctx.item(b).indent, 1);
    // c is at 1 under b (now at 1): it may go to 2, and no further.
    assert_eq!(ctx.reindent(&[c], 1).expect("indent"), vec![c]);
    assert!(ctx.reindent(&[c], 1).is_err());
    assert_eq!(ctx.item(c).indent, 2);

    // Outdent moves the row alone: its subtree keeps its indents, as in the outline.
    assert_eq!(ctx.reindent(&[b], -1).expect("outdent"), vec![b]);
    assert_eq!((ctx.item(b).indent, ctx.item(c).indent), (0, 2));
    assert!(ctx.reindent(&[a], -1).is_err(), "already at the top");
    assert!(ctx.reindent(&[b], 2).is_err(), "one level at a time");
}

#[test]
fn indent_steps_in_front_of_a_trashed_row_rather_than_into_it() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let b = ctx.row(BinderItemRole::Folder, BinderItemSubRole::None, 0);
    let trashed = ctx.row(BinderItemRole::Folder, BinderItemSubRole::None, 0);
    let d = ctx.row(BinderItemRole::Item, BinderItemSubRole::Note, 0);
    let d_child = ctx.row(BinderItemRole::Item, BinderItemSubRole::Note, 1);
    let mut row = ctx.item(trashed);
    row.activated = false;
    binder_item_controller::update(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        None,
        &direct_access::binder_item::dtos::UpdateBinderItemDto::from(row),
    )
    .expect("trash it");

    assert_eq!(ctx.reindent(&[d], 1).expect("indent"), vec![d]);
    assert_eq!(
        ctx.order(),
        vec![b, d, d_child, trashed],
        "moved with its subtree"
    );
    assert_eq!((ctx.item(d).indent, ctx.item(d_child).indent), (1, 1));

    ctx.undo();
    assert_eq!(ctx.order(), vec![b, trashed, d, d_child]);
    assert_eq!((ctx.item(d).indent, ctx.item(d_child).indent), (0, 1));
    ctx.redo();
    assert_eq!(ctx.order(), vec![b, d, d_child, trashed]);
}

#[test]
fn several_items_reindent_as_one_undo_step() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let a = ctx.row(BinderItemRole::Folder, BinderItemSubRole::None, 0);
    let b = ctx.row(BinderItemRole::Item, BinderItemSubRole::Note, 0);
    let c = ctx.row(BinderItemRole::Item, BinderItemSubRole::Note, 0);
    assert_eq!(ctx.reindent(&[b, c], 1).expect("indent"), vec![b, c]);
    assert_eq!((ctx.item(b).indent, ctx.item(c).indent), (1, 1));
    ctx.undo();
    assert_eq!(
        (ctx.item(a).indent, ctx.item(b).indent, ctx.item(c).indent),
        (0, 0, 0)
    );
}

// ── rename ───────────────────────────────────────────────────────────────────────

#[test]
fn a_rename_writes_the_title_and_creates_the_title_row_as_one_undo_step() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let chapter = ctx.row(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 0);
    ctx.rename(chapter, "The Storm").expect("rename");
    assert_eq!(ctx.item(chapter).title, "The Storm");
    let rows = ctx.rows_of(chapter);
    let row = rows
        .iter()
        .find(|c| c.role == ContentRole::ChapterTitle)
        .expect("the title row was created");
    assert_eq!(row.data, "The Storm");
    assert!(!row.uid.is_nil());
    let uid = row.uid;

    ctx.undo();
    assert_eq!(ctx.item(chapter).title, "");
    assert!(
        ctx.rows_of(chapter)
            .iter()
            .all(|c| c.role != ContentRole::ChapterTitle)
    );
    ctx.redo();
    assert_eq!(ctx.item(chapter).title, "The Storm");
    let row = ctx
        .rows_of(chapter)
        .into_iter()
        .find(|c| c.role == ContentRole::ChapterTitle)
        .expect("back");
    assert_eq!((row.data.as_str(), row.uid), ("The Storm", uid));
}

#[test]
fn a_rename_updates_an_existing_title_row_in_place_and_leaves_the_prose_alone() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let chapter = ctx.row(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 0);
    let title = content_controller::create(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        None,
        &CreateContentDto {
            role: ContentRole::ChapterTitle,
            activated: true,
            data: "Old".into(),
            uid: common::uid::new_uid(),
            ..Default::default()
        },
        chapter,
        -1,
    )
    .expect("title row");
    let prose = content_controller::create(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        None,
        &CreateContentDto {
            role: ContentRole::SceneText,
            activated: true,
            data: "Prose.".into(),
            ..Default::default()
        },
        chapter,
        -1,
    )
    .expect("prose row");
    ctx.rename(chapter, "New").expect("rename");
    let row = content_controller::get(&ctx.db, &title.id)
        .expect("read")
        .expect("row");
    assert_eq!((row.data.as_str(), row.uid), ("New", title.uid));
    // Prose written since the rename survives its undo.
    let mut typed = content_controller::get(&ctx.db, &prose.id)
        .expect("read")
        .expect("row");
    typed.data = "Prose, typed since.".into();
    content_controller::update(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        Some(common::undo_redo::UNTRACKED_STACK_ID),
        &direct_access::content::dtos::UpdateContentDto::from(typed),
    )
    .expect("type");
    ctx.undo();
    assert_eq!(
        content_controller::get(&ctx.db, &title.id)
            .expect("read")
            .expect("row")
            .data,
        "Old"
    );
    assert_eq!(
        content_controller::get(&ctx.db, &prose.id)
            .expect("read")
            .expect("row")
            .data,
        "Prose, typed since."
    );
}

/// Undoing a rename gives the title row back as it was, switched off if it was: the
/// undo used to leave every title row activated.
#[test]
fn undoing_a_rename_gives_back_a_title_row_that_was_switched_off() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let chapter = ctx.row(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 0);
    content_controller::create(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        None,
        &CreateContentDto {
            role: ContentRole::ChapterTitle,
            activated: false,
            data: "Old".into(),
            uid: common::uid::new_uid(),
            ..Default::default()
        },
        chapter,
        -1,
    )
    .expect("title row");
    let title_row = |ctx: &Ctx| {
        let rows = ctx.rows_of(chapter);
        assert_eq!(rows.len(), 1);
        (rows[0].data.clone(), rows[0].activated)
    };

    ctx.rename(chapter, "New").expect("rename");
    assert_eq!(title_row(&ctx), ("New".to_string(), true));
    ctx.undo();
    assert_eq!(title_row(&ctx), ("Old".to_string(), false));
    ctx.redo();
    assert_eq!(title_row(&ctx), ("New".to_string(), true));
    ctx.undo();
    assert_eq!(title_row(&ctx), ("Old".to_string(), false));
}

#[test]
fn a_scene_has_no_title_row_to_write() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let scene = ctx.row(BinderItemRole::Item, BinderItemSubRole::Scene, 0);
    ctx.rename(scene, "Dawn").expect("rename");
    assert_eq!(ctx.item(scene).title, "Dawn");
    assert!(ctx.rows_of(scene).is_empty());
    assert!(ctx.rename(9_999_999, "x").is_err());
}

/// Two renames of a chapter that had no title row, undone and redone: one title row.
///
/// Each rename remembered the title row by its id. Undoing the rename that created the
/// row removes it and redoing creates it again under another id, which the second
/// rename, still on the stack, did not know: its redo found no row under the id it held
/// and created a second one, with the same identity as the first.
#[test]
fn renames_undone_and_redone_leave_one_title_row() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let chapter = ctx.row(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 0);
    let titles = |ctx: &Ctx| -> Vec<(String, uuid::Uuid)> {
        ctx.rows_of(chapter)
            .into_iter()
            .filter(|c| c.role == ContentRole::ChapterTitle)
            .map(|c| (c.data, c.uid))
            .collect()
    };

    ctx.rename(chapter, "One").expect("rename");
    let uid = titles(&ctx)[0].1;
    ctx.rename(chapter, "Two").expect("rename");
    ctx.undo();
    assert_eq!(titles(&ctx), vec![("One".to_string(), uid)]);
    ctx.undo();
    assert!(titles(&ctx).is_empty());
    ctx.redo();
    assert_eq!(titles(&ctx), vec![("One".to_string(), uid)]);
    ctx.redo();
    assert_eq!(ctx.item(chapter).title, "Two");
    assert_eq!(titles(&ctx), vec![("Two".to_string(), uid)]);

    // And back down again, to the chapter with no title row it started as.
    ctx.undo();
    assert_eq!(titles(&ctx), vec![("One".to_string(), uid)]);
    ctx.undo();
    assert!(titles(&ctx).is_empty());
    assert_eq!(ctx.item(chapter).title, "");
}

/// The same with a reindent on the stack above the rename. A reindent is undone and
/// redone by putting its binder back, title rows included, under the ids they had when
/// it ran, which a rename undone and redone beneath it no longer holds.
#[test]
fn a_rename_under_a_reindent_is_undone_and_redone_to_one_title_row() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let _folder = ctx.row(BinderItemRole::Folder, BinderItemSubRole::None, 0);
    let chapter = ctx.row(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 0);
    let titles = |ctx: &Ctx| -> Vec<String> {
        ctx.rows_of(chapter)
            .into_iter()
            .filter(|c| c.role == ContentRole::ChapterTitle)
            .map(|c| c.data)
            .collect()
    };

    ctx.rename(chapter, "One").expect("rename");
    ctx.reindent(&[chapter], 1).expect("indent");
    for _ in 0..2 {
        ctx.undo();
        ctx.undo();
        assert!(titles(&ctx).is_empty());
        assert_eq!(
            (ctx.item(chapter).title.as_str(), ctx.item(chapter).indent),
            ("", 0)
        );
        ctx.redo();
        ctx.redo();
        assert_eq!(titles(&ctx), vec!["One".to_string()]);
        assert_eq!(
            (ctx.item(chapter).title.as_str(), ctx.item(chapter).indent),
            ("One", 1)
        );
    }
}

// ── a call that changes nothing ──────────────────────────────────────────────────

/// An id named twice is one row to move, by one level.
/// A reindent restores a snapshot of the binder, and a rename made since, on another
/// undo stack, is not in it. Undoing and redoing the reindent leaves the name as the
/// rename wrote it, in both of its homes: the item's title and its title row.
#[test]
fn a_name_given_since_a_reindent_outlives_its_undo_and_redo_in_both_homes() {
    // With a title row already, with none (the rename makes it), and with one that
    // was switched off (the rename shows it again).
    for had_a_title_row in ["shown", "none", "switched off"] {
        let mut ctx = Ctx::new(ChapterMode::Folder);
        let _above = ctx.row(BinderItemRole::Folder, BinderItemSubRole::Part, 0);
        let chapter = ctx.row(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 0);
        match had_a_title_row {
            "shown" => ctx.rename(chapter, "Old").expect("first name"),
            "switched off" => {
                content_controller::create(
                    &ctx.db,
                    &ctx.hub,
                    &mut ctx.undo,
                    None,
                    &CreateContentDto {
                        role: ContentRole::ChapterTitle,
                        activated: false,
                        data: "Old".into(),
                        uid: common::uid::new_uid(),
                        ..Default::default()
                    },
                    chapter,
                    -1,
                )
                .expect("title row");
            }
            _ => {}
        }
        let named = |ctx: &Ctx| {
            let rows: Vec<(String, bool)> = ctx
                .rows_of(chapter)
                .into_iter()
                .filter(|row| row.role == ContentRole::ChapterTitle)
                .map(|row| (row.data, row.activated))
                .collect();
            (ctx.item(chapter).title, rows)
        };
        let old = named(&ctx);
        let new = ("New".to_string(), vec![("New".to_string(), true)]);

        // The reindent is recorded on a stack of its own, the rename on the usual one.
        let aside = ctx.undo.create_new_stack();
        feature::reindent(
            &ctx.db,
            &ctx.hub,
            &mut ctx.undo,
            Some(aside),
            &ReindentDto {
                item_ids: vec![chapter],
                delta: 1,
            },
        )
        .expect("indent");
        assert_eq!(ctx.item(chapter).indent, 1);
        ctx.rename(chapter, "New").expect("rename");
        assert_eq!(named(&ctx), new);

        ctx.undo.undo(Some(aside)).expect("undo the indent");
        assert_eq!(ctx.item(chapter).indent, 0);
        assert_eq!(named(&ctx), new, "had a title row: {had_a_title_row}");
        ctx.undo.redo(Some(aside)).expect("redo the indent");
        assert_eq!(ctx.item(chapter).indent, 1);
        assert_eq!(named(&ctx), new, "had a title row: {had_a_title_row}");

        // The rename's own undo still takes the name back, and its redo gives it again.
        ctx.undo();
        assert_eq!(named(&ctx), old, "had a title row: {had_a_title_row}");
        ctx.redo();
        assert_eq!(named(&ctx), new, "had a title row: {had_a_title_row}");
        ctx.undo.undo(Some(aside)).expect("undo the indent");
        assert_eq!(named(&ctx), new, "had a title row: {had_a_title_row}");
    }
}

#[test]
fn an_item_named_twice_is_reindented_once() {
    let mut ctx = Ctx::new(ChapterMode::Folder);
    let _a = ctx.row(BinderItemRole::Folder, BinderItemSubRole::None, 0);
    let b = ctx.row(BinderItemRole::Folder, BinderItemSubRole::None, 1);
    let c = ctx.row(BinderItemRole::Item, BinderItemSubRole::Note, 0);
    // Under b at 1, c may go as deep as 2: twice in the list took it there in one call.
    assert_eq!(ctx.reindent(&[c, c], 1).expect("indent"), vec![c]);
    assert_eq!(ctx.item(c).indent, 1);
    // What changed is told in the binder's order, as the rows are taken.
    assert_eq!(ctx.reindent(&[c, b, c], -1).expect("outdent"), vec![b, c]);
    assert_eq!((ctx.item(c).indent, ctx.item(b).indent), (0, 0));
}

/// Renaming an item to the title it has changes nothing: no undo step, and an error a
/// caller can tell from a failure, the same one a reindent with no row to move gives.
#[test]
fn a_call_that_changes_nothing_records_nothing_and_says_so() {
    use binder_item_management::NothingToDo;

    let mut ctx = Ctx::new(ChapterMode::Folder);
    let chapter = ctx.row(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 0);
    let scene = ctx.row(BinderItemRole::Item, BinderItemSubRole::Scene, 1);
    ctx.rename(chapter, "One").expect("rename");
    ctx.rename(scene, "Dawn").expect("rename");
    let steps = ctx.undo.get_stack_size(ctx.stack);

    for item in [chapter, scene] {
        let title = ctx.item(item).title;
        let same = ctx.rename(item, &title).expect_err("nothing to rename");
        assert!(same.downcast_ref::<NothingToDo>().is_some(), "{same:#}");
    }
    let top = ctx
        .reindent(&[chapter], -1)
        .expect_err("already at the top");
    assert!(top.downcast_ref::<NothingToDo>().is_some(), "{top:#}");
    assert_eq!(
        ctx.undo.get_stack_size(ctx.stack),
        steps,
        "no step recorded"
    );

    // A real failure is not that error.
    let missing = ctx.rename(9_999_999, "x").expect_err("no such item");
    assert!(missing.downcast_ref::<NothingToDo>().is_none());
    let wrong = ctx
        .reindent(&[chapter], 2)
        .expect_err("one level at a time");
    assert!(wrong.downcast_ref::<NothingToDo>().is_none());

    // The title field alone already right, its row missing: that is work to do.
    let bare = ctx.row(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 0);
    let mut dto: direct_access::binder_item::dtos::UpdateBinderItemDto = ctx.item(bare).into();
    dto.title = "Two".into();
    binder_item_controller::update(&ctx.db, &ctx.hub, &mut ctx.undo, None, &dto).expect("title");
    ctx.rename(bare, "Two")
        .expect("the title row is still to write");
    assert_eq!(ctx.rows_of(bare)[0].data, "Two");

    // The step the renames recorded is still the one undo takes.
    ctx.undo();
    assert!(ctx.rows_of(bare).is_empty());
}

/// A title is stored in NFC whichever way its letters were typed, in the item and in
/// its title row, and one sent in another form than the one held is the same title.
#[test]
fn a_title_is_stored_in_nfc_and_the_same_title_in_another_form_changes_nothing() {
    use binder_item_management::NothingToDo;
    let typed = "E\u{301}te\u{301} \u{1112}\u{1161}\u{11ab}";
    let stored = "\u{c9}t\u{e9} \u{d55c}";

    let mut ctx = Ctx::new(ChapterMode::Folder);
    let chapter = ctx.row(BinderItemRole::Folder, BinderItemSubRole::ChapterScene, 0);
    ctx.rename(chapter, typed).expect("rename");
    assert_eq!(ctx.item(chapter).title, stored);
    assert_eq!(ctx.rows_of(chapter)[0].data, stored);

    let steps = ctx.undo.get_stack_size(ctx.stack);
    for again in [typed, stored] {
        let same = ctx.rename(chapter, again).expect_err("already so");
        assert!(same.downcast_ref::<NothingToDo>().is_some(), "{same:#}");
    }
    assert_eq!(ctx.undo.get_stack_size(ctx.stack), steps);

    let made = feature::create_item(
        &ctx.db,
        &ctx.hub,
        &mut ctx.undo,
        Some(ctx.stack),
        &CreateItemDto {
            work_id: ctx.work,
            anchor_id: Some(chapter),
            anchor_is_binder: false,
            create_type: CreateItemType::Scene,
            relation: CreateRelation::Child,
            title: typed.into(),
        },
    )
    .expect("create");
    assert_eq!(ctx.item(made.item_id).title, stored);
}
