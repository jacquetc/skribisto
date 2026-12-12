// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

use super::*;
// What the real-backend tests below build their binders with (the outline itself no
// longer creates rows by hand: `binder_item_management::create_item` does).
#[cfg(not(feature = "mocks"))]
use frontend::commands::undo_redo_commands;
#[cfg(not(feature = "mocks"))]
use frontend::common::entities::BinderItemSubRole;
#[cfg(not(feature = "mocks"))]
use frontend::direct_access::CreateBinderItemDto;
#[cfg(not(feature = "mocks"))]
use skribisto_model::Relation;
#[cfg(feature = "mocks")]
use teksilo::data::TreeDataSource; // brings `visible_count` into scope

#[test]
fn outline_init_stack_creates_a_stack_id() {
    let outline = OutlineViewModel::new_default(Rc::new(AppContext::new()), AppIds::default());
    assert!(outline.stack_id_signal().get().is_none());
    outline.init_stack();
    assert!(
        outline.stack_id_signal().get().is_some(),
        "init_stack opens the per-Work undo stack"
    );
}

/// Build a DTO with just the fields [`redundant_of`] reads.
fn dto(id: u64, title: &str, langs: &[&str]) -> frontend::direct_access::BinderItemDto {
    frontend::direct_access::BinderItemDto {
        id,
        title: title.to_string(),
        dict_language: langs.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    }
}

fn numbered(
    id: u64,
    level: skribisto_model::compile::StreamLevel,
    n: usize,
) -> (u64, skribisto_model::numbering::Numbered) {
    (
        id,
        skribisto_model::numbering::Numbered {
            level,
            book: n,
            part: n,
            chapter: n,
        },
    )
}

/// A title that only restates its own number is offered for tidying — and one that
/// says anything else, or names a *different* number, is left alone.
#[test]
fn only_titles_restating_their_own_number_are_offered() {
    use skribisto_model::compile::StreamLevel::Chapter;
    let items = vec![
        dto(1, "Chapter 3", &[]),
        dto(2, "The Storm", &[]),
        dto(3, "chapter 5.", &[]), // case + a trailing mark
        dto(4, "Chapter 9", &[]),  // names a number that is not its own
        dto(5, "", &[]),           // already blank: nothing to clear
    ];
    let numbers: HashMap<_, _> = [
        numbered(1, Chapter, 3),
        numbered(2, Chapter, 4),
        numbered(3, Chapter, 5),
        numbered(4, Chapter, 6),
        numbered(5, Chapter, 7),
    ]
    .into_iter()
    .collect();
    let got: Vec<u64> = redundant_of(&items, &numbers, &["en-US".to_string()])
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(got, vec![1, 3]);
}

/// Judged in the language the row is actually written in: a French chapter inside an
/// English project is recognised, and an English one is not mistaken for it.
#[test]
fn redundancy_is_judged_in_the_rows_own_language() {
    use skribisto_model::compile::StreamLevel::Chapter;
    let items = vec![
        dto(1, "Chapitre 3", &["fr-FR"]),
        dto(2, "Chapitre 4", &[]), // untagged: falls back to the Work's language
    ];
    let numbers: HashMap<_, _> = [numbered(1, Chapter, 3), numbered(2, Chapter, 4)]
        .into_iter()
        .collect();
    let got: Vec<u64> = redundant_of(&items, &numbers, &["en-US".to_string()])
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(got, vec![1], "only the row written in French matches");

    // …and with the Work itself in French, the untagged row matches too.
    let got: Vec<u64> = redundant_of(&items, &numbers, &["fr-FR".to_string()])
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(got, vec![1, 2]);
}

/// A row carrying no ordinal — a scene, a note, a prologue the writer excluded — is
/// never a candidate, however its title reads.
#[test]
fn a_row_without_an_ordinal_is_never_offered() {
    let items = vec![dto(1, "Chapter 3", &[])];
    assert!(redundant_of(&items, &HashMap::new(), &["en-US".to_string()]).is_empty());
}

#[test]
fn outline_actions_on_empty_selection_are_noops() {
    let outline = OutlineViewModel::new_default(Rc::new(AppContext::new()), AppIds::default());
    // No selection, no loaded Work — these must not panic and must do nothing.
    outline.trash_selected();
    outline.duplicate_selected();
    outline.indent_selected();
    outline.outdent_selected();
}

#[test]
fn outline_show_hide_toggle_track_side_visibility() {
    let outline = OutlineViewModel::new_default(Rc::new(AppContext::new()), AppIds::default());
    let visible = outline.is_visible();

    // Sides start hidden.
    assert!(!visible.get());

    outline.show();
    assert!(visible.get(), "show() makes the side visible");

    outline.toggle();
    assert!(!visible.get(), "toggle() hides a visible side");

    outline.toggle();
    assert!(visible.get(), "toggle() re-shows a hidden side");

    outline.hide();
    assert!(!visible.get(), "hide() hides the side");
}

// The mock tree has content (2 binders, 13 items) so these assert the
// switcher/search signals drive the model's re-source end-to-end.
#[cfg(feature = "mocks")]
#[test]
fn set_binder_filter_scopes_the_tree() {
    let outline = OutlineViewModel::new_default(Rc::new(AppContext::new()), AppIds::default());
    let model = outline.model();
    assert_eq!(model.visible_count(), 15); // all binders
    outline.set_binder_filter(Some(1));
    assert_eq!(model.visible_count(), 12); // Manuscript = binder + 11 items
    outline.set_binder_filter(None);
    assert_eq!(model.visible_count(), 15);
}

#[cfg(feature = "mocks")]
#[test]
fn search_query_filters_the_tree() {
    let outline = OutlineViewModel::new_default(Rc::new(AppContext::new()), AppIds::default());
    let model = outline.model();
    outline.search_query_signal().set("dawn".to_string());
    assert_eq!(model.visible_count(), 3); // Manuscript > Book One > Scene at dawn
    outline.clear_search();
    assert_eq!(model.visible_count(), 15);
}

// ── relation-aware creation (real backend: seed a Work/Binder/items and
// assert where `add_recommended` lands). Gated off `mocks`, whose tree model
// ignores `work_id` and re-sources a static fixture instead. ──
#[cfg(not(feature = "mocks"))]
mod recommend {
    use frontend::commands::content_commands;
    use frontend::common::direct_access::binder_item::BinderItemRelationshipField;

    use super::*;

    /// Seed an empty Work + Binder; return a VM wired to it (reloaded) and the
    /// binder id.
    pub(super) fn seed() -> (OutlineViewModel, u64) {
        let app_ctx = Rc::new(AppContext::new());
        let work = work_commands::create_orphan_work(
            &app_ctx,
            None,
            &frontend::direct_access::CreateWorkDto::default(),
        )
        .unwrap();
        let binder = binder_commands::create_binder(
            &app_ctx,
            None,
            &CreateBinderDto {
                name: "B".into(),
                activated: true,
                ..Default::default()
            },
            work.id,
            0,
        )
        .unwrap();
        let ids = AppIds::default();
        ids.work_id.set(Some(work.id));
        let outline = OutlineViewModel::new_default(app_ctx, ids);
        outline.reload();
        (outline, binder.id)
    }

    /// Append an item to `binder` at `index` (sequential = append) and reload.
    /// The tree key for a seeded item.
    ///
    /// The seed writes straight to the backend, so the tree has to re-source before
    /// the row (and therefore its key) exists — production gets that re-source from
    /// the `BinderItem(Created)` event, which a headless test has no source for.
    /// The tree key for a seeded binder.
    pub(super) fn binder_key_of(outline: &OutlineViewModel, binder_id: u64) -> BinderTreeKey {
        outline.reload();
        outline
            .key_for_binder(binder_id)
            .expect("the seeded binder must have a row in the tree")
    }

    pub(super) fn key_of(outline: &OutlineViewModel, item_id: u64) -> BinderTreeKey {
        outline.reload();
        outline
            .key_for_item(item_id)
            .expect("the seeded item must have a row in the tree")
    }

    pub(super) fn seed_item(
        outline: &OutlineViewModel,
        binder: u64,
        role: BinderItemRole,
        sub_role: BinderItemSubRole,
        indent: i64,
        index: i32,
    ) -> u64 {
        let dto = CreateBinderItemDto {
            status: None,
            title: format!("{role:?}/{sub_role:?}"),
            role,
            sub_role,
            activated: true,
            is_exportable: true,
            indent,
            ..Default::default()
        };
        let id =
            binder_item_commands::create_binder_item(&outline.app_ctx, None, &dto, binder, index)
                .unwrap()
                .id;
        outline.reload();
        id
    }

    pub(super) fn order_of(outline: &OutlineViewModel, binder: u64) -> Vec<u64> {
        binder_commands::get_binder_relationship(
            &outline.app_ctx,
            &binder,
            &BinderRelationshipField::BinderItems,
        )
        .unwrap()
    }

    use skribisto_model::CreateType;

    pub(super) fn rec(create_type: CreateType, relation: Relation) -> Recommendation {
        Recommendation {
            create_type,
            relation,
        }
    }

    #[test]
    fn chapter_creates_a_folder_chapter_in_folder_mode() {
        let (outline, binder) = seed();
        let book = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::Book,
            0,
            0,
        );
        outline.add_recommended(
            Some(key_of(&outline, book)),
            &rec(CreateType::Chapter, Relation::Child),
        );
        let new = *order_of(&outline, binder).last().unwrap();
        let dto = outline.item_dto(new).unwrap();
        // Default (folder) mode → a Chapter is a Folder/ChapterScene.
        assert_eq!(dto.role, BinderItemRole::Folder);
        assert_eq!(dto.sub_role, BinderItemSubRole::ChapterScene);
    }

    #[test]
    fn child_appends_inside_a_book_before_its_book_end() {
        let (outline, binder) = seed();
        let book = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::Book,
            0,
            0,
        );
        let ch1 = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::ChapterScene,
            1,
            1,
        );
        let end = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::BookEnd,
            1,
            2,
        );

        outline.add_recommended(
            Some(key_of(&outline, book)),
            &rec(CreateType::Chapter, Relation::Child),
        );

        let order = order_of(&outline, binder);
        assert_eq!(order.len(), 4);
        let new = order[2];
        // New chapter lands after the existing chapter but *before* BookEnd.
        assert_eq!(order, vec![book, ch1, new, end]);
        // …and at the book's child indent.
        assert_eq!(outline.item_dto(new).unwrap().indent, 1);
    }

    #[test]
    fn sibling_lands_after_the_anchor_folders_whole_subtree() {
        let (outline, binder) = seed();
        let chapter = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::ChapterScene,
            0,
            0,
        );
        let s1 = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            1,
            1,
        );
        let s2 = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            1,
            2,
        );

        outline.add_recommended(
            Some(key_of(&outline, chapter)),
            &rec(CreateType::Chapter, Relation::Sibling),
        );

        let order = order_of(&outline, binder);
        let new = *order.last().unwrap();
        // After both scenes (not nested between the chapter and its children).
        assert_eq!(order, vec![chapter, s1, s2, new]);
        assert_eq!(outline.item_dto(new).unwrap().indent, 0);
    }

    #[test]
    fn parent_sibling_targets_the_enclosing_chapters_level() {
        let (outline, binder) = seed();
        let book = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::Book,
            0,
            0,
        );
        let chapter = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::ChapterScene,
            1,
            1,
        );
        let s1 = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            2,
            2,
        );
        let s2 = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            2,
            3,
        );

        // Anchored on a deep scene: a new Chapter should start after the whole
        // enclosing chapter, at the chapter's own indent — not nested in it.
        outline.add_recommended(
            Some(key_of(&outline, s1)),
            &rec(CreateType::Chapter, Relation::ParentSibling),
        );

        let order = order_of(&outline, binder);
        let new = *order.last().unwrap();
        assert_eq!(order, vec![book, chapter, s1, s2, new]);
        assert_eq!(outline.item_dto(new).unwrap().indent, 1);
    }

    #[test]
    fn book_end_recommendation_is_gated_once_the_book_has_one() {
        let (outline, binder) = seed();
        let book = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::Book,
            0,
            0,
        );
        let _end = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::BookEnd,
            1,
            1,
        );

        let recs = outline.recommendations_for_key(Some(key_of(&outline, book)));
        assert!(
            recs.iter().all(|r| r.create_type != CreateType::EndOfBook),
            "End of Book should be hidden when the book already has one"
        );
    }

    /// The top level offers every type, and an End of Book only while the binder's
    /// last book is open: with no book, or after a book that ends, the entry would
    /// create nothing (`create_item` refuses it), so it is not offered.
    #[test]
    fn binder_and_empty_selection_use_the_root_recommendations() {
        let (outline, binder) = seed();
        let all = skribisto_model::recommendations_root();
        let without_end: Vec<_> = all
            .iter()
            .copied()
            .filter(|r| r.create_type != CreateType::EndOfBook)
            .collect();
        let offered = |outline: &OutlineViewModel| {
            let on_binder = outline.recommendations_for_key(Some(binder_key_of(outline, binder)));
            assert_eq!(outline.recommendations_for_key(None), on_binder);
            on_binder
        };

        assert_eq!(offered(&outline), without_end, "no book to end");

        let _book = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::Book,
            0,
            0,
        );
        assert_eq!(offered(&outline), all, "an open book");
        // What is offered is what is created.
        let made = outline
            .add_recommended_returning_id(None, &rec(CreateType::EndOfBook, Relation::Sibling))
            .expect("the offered End of Book is created");
        assert_eq!(
            outline.item_dto(made).unwrap().sub_role,
            BinderItemSubRole::BookEnd
        );
        assert_eq!(offered(&outline), without_end, "the book ends now");
        assert!(
            outline
                .add_recommended_returning_id(None, &rec(CreateType::EndOfBook, Relation::Sibling))
                .is_none(),
            "and a second end is refused"
        );
    }

    /// A book whose own End of Book is in the trash is offered a new one, and the
    /// offer creates it; what a refused create says is an error the caller shows, and
    /// the menu of offers has a signal that moves with the binder's rows.
    #[test]
    fn a_book_whose_end_is_trashed_is_offered_one_and_a_refusal_is_reported() {
        let (outline, binder) = seed();
        let book = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::Book,
            0,
            0,
        );
        let end = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::BookEnd,
            1,
            1,
        );
        let book_key = key_of(&outline, book);
        let offers_end = |outline: &OutlineViewModel| {
            outline
                .recommendations_for_key(Some(book_key))
                .into_iter()
                .find(|r| r.create_type == CreateType::EndOfBook)
        };
        assert!(offers_end(&outline).is_none(), "the book ends");
        let refused = outline
            .create_recommended(Some(book_key), &rec(CreateType::EndOfBook, Relation::Child));
        assert!(refused.is_err(), "and says so when asked all the same");

        let before = outline.rows_version_signal().get();
        outline.trash_keys(&[key_of(&outline, end)]);
        assert_ne!(
            outline.rows_version_signal().get(),
            before,
            "a menu of offers is rebuilt when the rows change"
        );
        let offered = offers_end(&outline).expect("the trashed end closes nothing");
        let made = outline
            .create_recommended(Some(book_key), &offered)
            .expect("what is offered is created");
        assert_eq!(
            outline.item_dto(made).unwrap().sub_role,
            BinderItemSubRole::BookEnd
        );
        assert!(offers_end(&outline).is_none());
    }

    #[test]
    fn promote_flips_scene_to_note() {
        let (outline, binder) = seed();
        let scene = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            0,
            0,
        );
        outline.promote(key_of(&outline, scene), PromoteTarget::Note);
        let dto = outline.item_dto(scene).unwrap();
        assert_eq!(dto.role, BinderItemRole::Item);
        assert_eq!(dto.sub_role, BinderItemSubRole::Note);
    }

    #[test]
    fn promote_flips_chapterscene_to_chapter_folder() {
        let (outline, binder) = seed();
        let cs = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::ChapterScene,
            0,
            0,
        );
        outline.promote(key_of(&outline, cs), PromoteTarget::ChapterFolder);
        let dto = outline.item_dto(cs).unwrap();
        assert_eq!(dto.role, BinderItemRole::Folder);
        assert_eq!(dto.sub_role, BinderItemSubRole::ChapterScene);
    }

    #[test]
    fn demote_blocked_children_counts_the_subtree() {
        let (outline, binder) = seed();
        let chapter = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::ChapterScene,
            0,
            0,
        );
        let s1 = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            1,
            1,
        );
        let _s2 = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            1,
            2,
        );
        // The chapter folder holds two scenes, so collapsing it into a flat chapter
        // is blocked...
        assert_eq!(
            outline.demote_blocked_children(key_of(&outline, chapter), PromoteTarget::FlatChapter),
            2
        );
        // ...but becoming another *folder* is not: nothing is being collapsed.
        assert_eq!(
            outline.demote_blocked_children(key_of(&outline, chapter), PromoteTarget::PartFolder),
            0
        );
        // A leaf scene has no container to empty.
        assert_eq!(
            outline.demote_blocked_children(key_of(&outline, s1), PromoteTarget::Note),
            0
        );
    }

    /// A trashed child is not "in" the chapter any more — `activated = !trashed` and a
    /// trashed row keeps its slot and indent in the binder order, so counting the raw
    /// subtree span made the guard block a chapter the writer had already emptied. The
    /// prompt itself says "move or trash them", so trashing them all must unblock it.
    #[test]
    fn trashed_children_do_not_block_the_demote() {
        let (outline, binder) = seed();
        let chapter = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::ChapterScene,
            0,
            0,
        );
        let s1 = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            1,
            1,
        );
        let s2 = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            1,
            2,
        );
        let blocked = |o: &OutlineViewModel| {
            o.demote_blocked_children(key_of(o, chapter), PromoteTarget::FlatChapter)
        };
        assert_eq!(blocked(&outline), 2);

        // Trash one: the other still blocks, and the count is now honest about it.
        outline.trash_keys(&[key_of(&outline, s1)]);
        assert_eq!(blocked(&outline), 1);

        // Trash the last one: the chapter is empty as far as the writer is concerned,
        // so the conversion goes through.
        outline.trash_keys(&[key_of(&outline, s2)]);
        assert_eq!(blocked(&outline), 0);

        // And it really converts — the guard was the only thing standing in the way.
        outline.promote(key_of(&outline, chapter), PromoteTarget::FlatChapter);
        let dto = outline.item_dto(chapter).unwrap();
        assert_eq!(dto.role, BinderItemRole::Item);
    }

    /// The other half of letting trashed children through the demote guard: those rows
    /// keep their indent, so the chapter they were nested in is now a *leaf* sitting
    /// right above them. Restoring one in place would strand a live row nested under a
    /// leaf — silently, since nothing else re-checks that. `restore_items` must instead
    /// report it `orphaned` and leave it indexed, which is what makes the trash dock
    /// open its destination picker.
    #[test]
    fn restoring_into_a_demoted_chapter_is_reported_orphaned() {
        let (outline, binder) = seed();
        let chapter = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::ChapterScene,
            0,
            0,
        );
        let scene = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            1,
            1,
        );
        outline.trash_keys(&[key_of(&outline, scene)]);

        let work_id = outline.ids.work_id.get().unwrap();
        let infos = || {
            work_commands::get_work_relationship(
                &outline.app_ctx,
                &work_id,
                &WorkRelationshipField::TrashInfos,
            )
            .unwrap()
        };
        let restore = || {
            trash_management_commands::restore_items(
                &outline.app_ctx,
                None,
                &frontend::trash_management::RestoreItemsDto {
                    work_id,
                    trash_info_ids: infos().iter().map(|&x| x as i64).collect(),
                },
            )
            .unwrap()
        };

        // While the chapter is still a folder, the scene restores in place as before.
        let res = restore();
        assert!(
            !res.orphaned,
            "a live folder is a valid place to restore into"
        );
        assert_eq!(res.restored_count, 1);
        assert!(outline.item_dto(scene).unwrap().activated);
        assert!(infos().is_empty(), "a consumed TrashInfo is unlinked");

        // Now trash it again and collapse the chapter under it.
        outline.trash_keys(&[key_of(&outline, scene)]);
        outline.promote(key_of(&outline, chapter), PromoteTarget::FlatChapter);
        assert_eq!(
            outline.item_dto(chapter).unwrap().role,
            BinderItemRole::Item
        );

        let res = restore();
        assert!(
            res.orphaned,
            "the chapter is a leaf now — the scene has nowhere to be restored *into*"
        );
        assert_eq!(res.restored_count, 0);
        assert!(
            !outline.item_dto(scene).unwrap().activated,
            "it must stay trashed rather than come back nested under a leaf"
        );
        assert_eq!(
            infos().len(),
            1,
            "its TrashInfo stays indexed — that is what drives the destination picker"
        );
    }

    /// An item's name has two homes: `BinderItem.title`, which the outline tree and
    /// the tab show, and a title `Content` row, which compiles into the manuscript.
    /// **Renaming through either door must reach both.**
    ///
    /// Renaming a chapter in the tree used to write only the entity field, leaving the
    /// manuscript compiling the old title; renaming it in its editor wrote only the
    /// content row, leaving the tree and the tab showing the old name. Both now go
    /// through `SingleBinderItem::set_title`.
    #[test]
    fn a_rename_reaches_both_homes_of_the_title() {
        let (outline, binder) = seed();
        let ch = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::ChapterScene,
            0,
            0,
        );

        outline.rename(key_of(&outline, ch), "The Long Road");

        // The entity field the tree and the tab read...
        assert_eq!(outline.item_dto(ch).unwrap().title, "The Long Road");
        // ...and the content row the manuscript compiles.
        let content_ids = binder_item_commands::get_binder_item_relationship(
            outline.app_ctx(),
            &ch,
            &BinderItemRelationshipField::Contents,
        )
        .unwrap();
        let chapter_title = content_commands::get_content_multi(outline.app_ctx(), &content_ids)
            .unwrap()
            .into_iter()
            .flatten()
            .find(|c| c.role == ContentRole::ChapterTitle)
            .map(|c| c.data);
        assert_eq!(
            chapter_title.as_deref(),
            Some("The Long Road"),
            "a tree rename must reach the title the manuscript compiles"
        );
    }

    /// The headline of this feature: outline in bare folders, then declare what each
    /// one is. A plain folder carries only a synopsis, which every folder type allows,
    /// so every one of these conversions is lossless.
    #[test]
    fn a_plain_folder_becomes_any_other_kind_of_folder() {
        for (target, want) in [
            (
                PromoteTarget::ChapterFolder,
                BinderItemSubRole::ChapterScene,
            ),
            (PromoteTarget::PartFolder, BinderItemSubRole::Part),
            (PromoteTarget::BookFolder, BinderItemSubRole::Book),
            (PromoteTarget::NoteFolder, BinderItemSubRole::Note),
        ] {
            let (outline, binder) = seed();
            let f = seed_item(
                &outline,
                binder,
                BinderItemRole::Folder,
                BinderItemSubRole::None,
                0,
                0,
            );
            assert!(
                outline
                    .promote_targets_of(key_of(&outline, f))
                    .contains(&target),
                "a plain folder must offer {target:?}"
            );
            outline.promote(key_of(&outline, f), target);
            let dto = outline.item_dto(f).unwrap();
            assert_eq!(dto.role, BinderItemRole::Folder);
            assert_eq!(dto.sub_role, want, "promoting to {target:?}");
        }
    }

    // ── the created row is named for its type, and is actually visible ──

    use teksilo::data::TreeDataSource;

    /// Every creatable type the writer *names* gets its own default title. The bug
    /// this pins: the title used to be derived from `role` alone, which cannot tell a
    /// chapter from a book from a note folder — they are all `Folder` — so
    /// six of the eight types came out as the same "New Folder".
    ///
    /// Book/Part/Chapter and Scene are deliberately absent: they are born untitled,
    /// which `a_structural_row_is_born_untitled` below pins. The two halves are one
    /// rule — `create_labels::initial_title`.
    #[test]
    fn a_created_row_is_titled_for_its_type_not_generically() {
        let mut seen: Vec<String> = Vec::new();
        for create_type in [CreateType::Note, CreateType::NoteFolder, CreateType::Folder] {
            let (outline, binder) = seed();
            outline.add_recommended(None, &rec(create_type, Relation::Child));
            let created = order_of(&outline, binder);
            assert_eq!(
                created.len(),
                1,
                "{create_type:?} must create exactly one row"
            );
            let title = outline.item_dto(created[0]).unwrap().title;
            assert!(
                !title.is_empty(),
                "{create_type:?} must not be created untitled"
            );
            // The row carries this type's own default, resolved to data at
            // creation — not a title derived from `role`, which collapses six
            // distinct types onto one string.
            let want: String = crate::binder::create_labels::default_title(create_type).into();
            assert_eq!(
                title, want,
                "{create_type:?} must be titled from its own vocabulary"
            );
            assert_ne!(
                title, "New Item",
                "{create_type:?} still falls back to the old generic title"
            );
            seen.push(title);
        }
        // Distinct types must read distinctly — otherwise "adapt the name to the
        // type" is satisfied only in the letter.
        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(
            unique.len(),
            seen.len(),
            "each type needs its own title, got duplicates in {seen:?}"
        );
    }

    /// A row whose stored title the **exporter prints** is born untitled — and so is a
    /// scene, which the binder names by its place in its chapter — while every other
    /// row is born named. Derived from the writing model rather than from a hand-kept
    /// list, so a `CreateType` added later fails here instead of shipping a placeholder
    /// into somebody's book.
    ///
    /// The defect this pins: a chapter created with ＋Create stored "New Chapter",
    /// `HeadingScheme::NumberAndTitle` composed it with the generated word, and a
    /// French project exported `Chapitre 1 — New Chapter`. Not a locale bug — a
    /// French interface printed `Chapitre 1 — Nouveau chapitre` just the same, and
    /// `headings::is_redundant_number_title` folds against `"{word} {n}"` and the
    /// bare numeral only, so it cannot recognise either.
    #[test]
    fn a_structural_row_is_born_untitled() {
        use frontend::common::entities::ChapterMode;
        use skribisto_model::numbering::level_of;

        for create_type in CreateType::ALL {
            // Both encodings: only `Chapter` differs between them, and it must be
            // untitled under either, since `level_of` is `role`-agnostic.
            for mode in [ChapterMode::Folder, ChapterMode::Flat] {
                let (_role, sub_role) = create_type.combo(mode.clone());
                let printed = level_of(&sub_role).is_some();
                let named_by_place = sub_role == BinderItemSubRole::Scene;
                let stored = crate::binder::create_labels::initial_title(create_type);
                assert_eq!(
                    stored.is_empty(),
                    printed || named_by_place,
                    "{create_type:?} ({mode:?}): a stored title is printed by the exporter \
                     iff the row opens a structural level, and a scene is named by its \
                     place, so exactly those must be born untitled — got {stored:?}"
                );
            }
        }
    }

    /// The other half of the same rule, through the real creation path rather than
    /// the pure function: the row that lands in the binder carries no title.
    #[test]
    fn creating_a_chapter_lands_an_untitled_row() {
        for create_type in [
            CreateType::Book,
            CreateType::Part,
            CreateType::Chapter,
            CreateType::Scene,
        ] {
            let (outline, binder) = seed();
            outline.add_recommended(None, &rec(create_type, Relation::Child));
            let created = order_of(&outline, binder);
            assert_eq!(
                created.len(),
                1,
                "{create_type:?} must create exactly one row"
            );
            let title = outline.item_dto(created[0]).unwrap().title;
            assert!(
                title.is_empty(),
                "{create_type:?} must be born untitled — the exporter prints this field \
                 into the book, so a placeholder here reaches the reader; got {title:?}"
            );
        }
    }

    /// **C1a: the story-bible entry vocabulary item creates its row immediately,
    /// exactly like every other sibling, and never defers creation behind a
    /// modal.** `add_recommended_returning_id` is the mechanism the caller in
    /// `app::commands::binder` opens the story-bible configuration modal from,
    /// so this is the guarantee that no modal stands between the click and the
    /// row existing: the row is already a real, titled, correctly-typed member
    /// of the binder by the time this call returns, and the returned id names
    /// exactly that row.
    #[test]
    fn story_bible_entry_creates_immediately_and_returns_its_row_id() {
        let (outline, binder) = seed();

        let created = outline
            .add_recommended_returning_id(None, &rec(CreateType::StoryBibleEntry, Relation::Child))
            .expect("a story-bible entry must create its row immediately, not defer to a modal");

        let order = order_of(&outline, binder);
        assert_eq!(
            order,
            vec![created],
            "the row must already be in the binder"
        );

        let item = outline
            .item_dto(created)
            .expect("the row must be readable back");
        assert_eq!(item.role, BinderItemRole::Item);
        assert_eq!(item.sub_role, BinderItemSubRole::Note);
        let want_title: String =
            crate::binder::create_labels::default_title(CreateType::StoryBibleEntry).into();
        assert_eq!(
            item.title, want_title,
            "titled from its own vocabulary entry, not a generic placeholder"
        );
    }

    /// The reported bug: creating the **first** child of a container left the
    /// parent collapsed, so the new row was real, selected, and invisible.
    /// A container with no children has never been expanded — there was no
    /// twist to open — so nothing put it in the expanded set.
    #[test]
    fn creating_a_first_child_expands_the_parent_that_had_none() {
        let (outline, binder) = seed();
        let chapter = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::ChapterScene,
            0,
            0,
        );
        let chapter_key = key_of(&outline, chapter);
        assert!(
            !outline.model.is_expanded(&chapter_key),
            "precondition: a childless container starts collapsed"
        );

        outline.add_recommended(Some(chapter_key), &rec(CreateType::Scene, Relation::Child));

        assert!(
            outline.model.is_expanded(&chapter_key),
            "the parent must be expanded so its first child is visible"
        );
        // …and the new row is what the writer is now pointed at.
        let scene = *order_of(&outline, binder)
            .iter()
            .find(|id| **id != chapter)
            .expect("the scene must exist");
        assert_eq!(
            outline.selection.selected_keys().first().copied(),
            Some(key_of(&outline, scene)),
            "the newly created row must be selected"
        );
    }

    /// Creating must not drag the outline dock open. The same create path
    /// serves the Corkboard and Overview header buttons, so forcing the dock
    /// forward on every create interrupts a writer who is working elsewhere.
    /// Expanding + selecting is the whole job; showing is `reveal_item`'s.
    #[test]
    fn creating_selects_without_forcing_the_outline_open() {
        let (outline, binder) = seed();
        let chapter = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::ChapterScene,
            0,
            0,
        );
        outline.hide();
        assert!(
            !outline.is_visible().get(),
            "precondition: the outline is hidden"
        );

        outline.add_recommended(
            Some(key_of(&outline, chapter)),
            &rec(CreateType::Scene, Relation::Child),
        );

        assert!(
            !outline.is_visible().get(),
            "a create must not pop the outline open"
        );
        assert!(
            outline.model.is_expanded(&key_of(&outline, chapter)),
            "…but the parent must still be expanded"
        );
    }

    /// Expansion must reach *every* ancestor, not just the immediate parent —
    /// a create can land several levels below anything currently open.
    #[test]
    fn revealing_opens_the_whole_ancestor_chain() {
        let (outline, binder) = seed();
        let book = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::Book,
            0,
            0,
        );
        let part = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::Part,
            1,
            1,
        );
        let chapter = seed_item(
            &outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::ChapterScene,
            2,
            2,
        );
        for k in [
            key_of(&outline, book),
            key_of(&outline, part),
            key_of(&outline, chapter),
        ] {
            outline.model.set_expanded(&k, false);
        }

        outline.add_recommended(
            Some(key_of(&outline, chapter)),
            &rec(CreateType::Scene, Relation::Child),
        );

        for (id, what) in [(book, "book"), (part, "part"), (chapter, "chapter")] {
            assert!(
                outline.model.is_expanded(&key_of(&outline, id)),
                "the {what} ancestor must be expanded too"
            );
        }
    }
}

// ── "Set label" in the binder context menu ──
#[cfg(not(feature = "mocks"))]
mod set_label {
    use super::recommend::{binder_key_of, key_of, seed, seed_item};
    use super::*;

    const SET_LABEL: frontend::common::undo_redo::UndoLabel =
        frontend::common::undo_redo::UndoLabel::act("set_label");

    fn label_of(outline: &OutlineViewModel, id: u64) -> String {
        outline.item_dto(id).unwrap().label
    }

    fn two_scenes(outline: &OutlineViewModel, binder: u64) -> (u64, u64) {
        let a = seed_item(
            outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            0,
            0,
        );
        let b = seed_item(
            outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            0,
            1,
        );
        (a, b)
    }

    /// A binder row carries no label: it is never a target, and right-clicking one does
    /// not offer "Set label" even inside a selection holding items. Offered there, the
    /// dialog would open empty (a binder has no label to seed it) and OK would clear
    /// every selected item's label without having shown any of them.
    #[test]
    fn set_label_is_offered_on_item_rows_only() {
        let (outline, binder) = seed();
        let (a, _) = two_scenes(&outline, binder);
        let binder_key = binder_key_of(&outline, binder);
        let a_key = key_of(&outline, a);

        assert!(outline.offers_set_label(a_key));
        assert!(!outline.offers_set_label(binder_key));
        assert!(outline.label_targets(&[binder_key]).is_empty());
        assert_eq!(outline.label_targets(&[binder_key, a_key]), vec![a]);
    }

    /// The batch convention of Duplicate and Trash: every item in the batch gets the
    /// label, a binder row among them is skipped, and the whole set is one Ctrl+Z that
    /// gives each item back the label it had, not an empty one.
    #[test]
    fn a_batch_gets_the_label_in_one_undo_step() {
        let (outline, binder) = seed();
        outline.init_stack();
        let (a, b) = two_scenes(&outline, binder);
        let keys = [
            binder_key_of(&outline, binder),
            key_of(&outline, a),
            key_of(&outline, b),
        ];
        let stack = outline.stack();
        outline.set_label_keys(&keys[2..], "Old");

        outline.set_label_keys(&keys, "Draft 2");
        assert_eq!(label_of(&outline, a), "Draft 2");
        assert_eq!(label_of(&outline, b), "Draft 2");
        assert_eq!(
            undo_redo_commands::undo_label(&outline.app_ctx, stack),
            Some(SET_LABEL),
            "Edit ▸ Undo names the batch a label change"
        );

        undo_redo_commands::undo(&outline.app_ctx, stack).unwrap();
        assert_eq!(
            label_of(&outline, a),
            "",
            "one undo reverses the whole batch"
        );
        assert_eq!(
            label_of(&outline, b),
            "Old",
            "each item gets its own label back"
        );

        undo_redo_commands::undo(&outline.app_ctx, stack).unwrap();
        assert_eq!(
            label_of(&outline, b),
            "",
            "the earlier single set was its own step"
        );
        assert!(
            !undo_redo_commands::can_undo(&outline.app_ctx, stack),
            "the batch was a single entry"
        );
    }

    /// Setting the label an item already has changes nothing and leaves nothing to
    /// undo; an emptied field clears the label, as an undoable step of its own.
    #[test]
    fn an_unchanged_label_adds_no_undo_step_and_an_empty_one_clears() {
        let (outline, binder) = seed();
        outline.init_stack();
        let (a, _) = two_scenes(&outline, binder);
        let key = key_of(&outline, a);
        let stack = outline.stack();

        outline.set_label_keys(&[key], "Check");
        assert_eq!(label_of(&outline, a), "Check");
        assert_eq!(
            undo_redo_commands::undo_label(&outline.app_ctx, stack),
            Some(SET_LABEL),
            "one item is named a label change too, not a rename"
        );
        outline.set_label_keys(&[key], "Check");
        assert_eq!(label_of(&outline, a), "Check");

        outline.set_label_keys(&[key], "");
        assert_eq!(label_of(&outline, a), "", "an empty label clears it");

        undo_redo_commands::undo(&outline.app_ctx, stack).unwrap();
        assert_eq!(
            label_of(&outline, a),
            "Check",
            "the clear undoes on its own"
        );
        undo_redo_commands::undo(&outline.app_ctx, stack).unwrap();
        assert_eq!(
            label_of(&outline, a),
            "",
            "the second undo reaches the first set: the repeat pushed nothing"
        );
        assert!(!undo_redo_commands::can_undo(&outline.app_ctx, stack));
    }

    /// The menu wiring end to end: `begin_set_label` presents the dialog pre-filled
    /// with the right-clicked row's label, and OK writes the new one to the batch.
    #[test]
    fn the_dialog_is_prefilled_from_the_anchor_and_ok_labels_the_batch() {
        use teksilo::core::ModalContent;
        use teksilo::core::accessibility::widget_id_to_node_id;
        use teksilo::core::widget_id::WidgetId;
        use teksilo::core::widget_tree::WidgetTree;
        use teksilo::i18n::lit;
        use teksilo::widgets::Button;

        fn collect(tree: &WidgetTree, root: WidgetId, needle: &str, out: &mut Vec<WidgetId>) {
            if tree
                .widget_type_name(root)
                .is_some_and(|t| t.contains(needle))
            {
                out.push(root);
            }
            for c in tree.children(root) {
                collect(tree, c, needle, out);
            }
        }

        let (outline, binder) = seed();
        let (a, b) = two_scenes(&outline, binder);
        let (a_key, b_key) = (key_of(&outline, a), key_of(&outline, b));
        outline.set_label_keys(&[a_key], "Old");

        // Mirrors `binder_context_menu`'s "Set label" `MenuItem`.
        let vm = outline.clone();
        let mut tree = WidgetTree::new().with_theme(intui::light());
        let trigger = tree.add(
            Button::new(lit!("set label"))
                .on_activate_fn(move |ctx| vm.begin_set_label(a_key, vec![a_key, b_key], ctx)),
        );
        tree.layout(SizeProposal::exact(420.0, 60.0));
        tree.dispatch_event(WidgetEvent::AccessAction {
            action: teksilo::core::accesskit::Action::Click,
            target: Some(trigger),
            target_node: widget_id_to_node_id(trigger),
            data: None,
        });

        assert!(tree.has_pending_modal_requests(), "the dialog must appear");
        let request = tree.drain_pending_modal_requests().pop().unwrap().request;
        let ModalContent::Deferred(builder) = request.content else {
            panic!("InputDialog must present as deferred content");
        };
        let content_id = builder(&mut tree);
        tree.layout(SizeProposal::exact(420.0, 180.0));

        let mut fields = Vec::new();
        collect(&tree, content_id, "TextInputField", &mut fields);
        let field = *fields.first().expect("the dialog must mount its field");
        {
            let update = tree.sync_accessibility();
            let field_node = widget_id_to_node_id(field);
            let value = update
                .nodes
                .iter()
                .find(|(id, _)| *id == field_node)
                .and_then(|(_, n)| n.value());
            assert_eq!(value, Some("Old"), "pre-filled from the anchor's label");
        }

        tree.dispatch_event(WidgetEvent::AccessAction {
            action: teksilo::core::accesskit::Action::SetValue,
            target: Some(field),
            target_node: widget_id_to_node_id(field),
            data: Some(teksilo::core::accesskit::ActionData::Value(
                "  Revise  ".into(),
            )),
        });
        // The field's edit reaches the dialog's signal on a frame tick.
        tree.request_frame();
        tree.tick_animations(std::time::Duration::from_millis(16));
        tree.layout(SizeProposal::exact(420.0, 180.0));

        let mut buttons = Vec::new();
        collect(&tree, content_id, "Button", &mut buttons);
        // Footer order is Cancel, then OK.
        let ok = *buttons.last().expect("the dialog must mount OK/Cancel");
        tree.dispatch_event(WidgetEvent::AccessAction {
            action: teksilo::core::accesskit::Action::Click,
            target: Some(ok),
            target_node: widget_id_to_node_id(ok),
            data: None,
        });

        assert_eq!(label_of(&outline, a), "Revise", "trimmed and applied");
        assert_eq!(
            label_of(&outline, b),
            "Revise",
            "applied to the whole batch"
        );
    }
}

// ── explicit language propagation ("Apply to children") ──
//
// Nothing inherits a language from a container any more (`skribisto_model::language`
// resolves an item's own tag, else the Work's), so this button is the *only* way a
// language reaches a subtree. These assert the write itself; `skribisto_model` owns the
// resolution rule these values then feed.
#[cfg(not(feature = "mocks"))]
mod apply_language {
    use super::recommend::{seed, seed_item};
    use super::*;
    /// Space-separated in the tests, a list in storage — one parser, shared.
    /// Scoped to this module: it is the only one that uses it, and at the
    /// `tests` level it read as unused under `--features mocks`, where the
    /// module is compiled out.
    use skribisto_model::language::parse_legacy_list as tags;
    use std::collections::HashMap;

    /// Book > Chapter > Scene, plus an outsider after the chapter's subtree, so the
    /// blast radius is observable in both directions.
    fn seed_tree(outline: &OutlineViewModel, binder: u64) -> (u64, u64, u64, u64) {
        let book = seed_item(
            outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::Book,
            0,
            0,
        );
        let chapter = seed_item(
            outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::ChapterScene,
            1,
            1,
        );
        let scene = seed_item(
            outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            2,
            2,
        );
        // A sibling scene back at the Book's level — NOT part of the chapter's subtree.
        let outsider = seed_item(
            outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            1,
            3,
        );
        (book, chapter, scene, outsider)
    }

    fn lang_of(outline: &OutlineViewModel, id: u64) -> Vec<String> {
        outline
            .item_dto(id)
            .map(|d| d.dict_language)
            .unwrap_or_default()
    }

    #[test]
    fn writes_every_descendant_and_leaves_everything_else_alone() {
        let (outline, binder) = seed();
        let (book, chapter, scene, outsider) = seed_tree(&outline, binder);

        outline.apply_dict_language_to_subtree(chapter, &tags("tr-TR"));

        assert_eq!(
            lang_of(&outline, scene),
            tags("tr-TR"),
            "the descendant is written"
        );
        assert_eq!(
            lang_of(&outline, book),
            tags(""),
            "an ancestor is untouched"
        );
        assert_eq!(
            lang_of(&outline, outsider),
            tags(""),
            "a non-descendant is untouched"
        );
        assert_eq!(
            lang_of(&outline, chapter),
            tags(""),
            "the item itself is untouched — the pill field beside the button owns that"
        );
    }

    /// The whole point of the composite: an over-broad apply is one Ctrl+Z, not one per
    /// descendant.
    #[test]
    fn is_a_single_undo_step() {
        let (outline, binder) = seed();
        outline.init_stack();
        let (_book, chapter, scene, _outsider) = seed_tree(&outline, binder);
        let stack = outline.stack();

        outline.apply_dict_language_to_subtree(chapter, &tags("tr-TR"));
        assert_eq!(lang_of(&outline, scene), tags("tr-TR"));

        undo_redo_commands::undo(&outline.app_ctx, stack).unwrap();
        assert_eq!(
            lang_of(&outline, scene),
            tags(""),
            "one undo reverses the whole apply, not just the last descendant"
        );

        undo_redo_commands::redo(&outline.app_ctx, stack).unwrap();
        assert_eq!(
            lang_of(&outline, scene),
            tags("tr-TR"),
            "and redo puts it back"
        );
    }

    /// An empty list is a legitimate value to push: it resets the subtree to inheriting
    /// the Work's language — the only way to undo an over-broad apply after the fact
    /// without visiting every child by hand.
    #[test]
    fn an_empty_list_resets_descendants_to_the_work_language() {
        let (outline, binder) = seed();
        let (_book, chapter, scene, _outsider) = seed_tree(&outline, binder);
        outline.apply_dict_language_to_subtree(chapter, &tags("tr-TR"));
        assert_eq!(lang_of(&outline, scene), tags("tr-TR"));

        outline.apply_dict_language_to_subtree(chapter, &tags(""));
        assert_eq!(
            lang_of(&outline, scene),
            tags(""),
            "cleared back to inheriting"
        );

        // And the resolver then hands it the Work's language — the two halves meeting.
        let items = vec![frontend::common::entities::BinderItem {
            id: scene,
            dict_language: lang_of(&outline, scene),
            ..Default::default()
        }];
        let mut out = HashMap::new();
        skribisto_model::language::tags_in_binder(&tags("en-US"), &items, &mut out);
        assert_eq!(out[&scene], tags("en-US"));
    }

    /// A leaf has no subtree, so the button is never offered — and the call is inert if
    /// it somehow fires anyway.
    #[test]
    fn a_leaf_has_no_descendants_and_the_call_is_a_noop() {
        let (outline, binder) = seed();
        let (_book, _chapter, scene, _outsider) = seed_tree(&outline, binder);
        assert!(
            outline.subtree_descendants(scene).is_empty(),
            "the button's own gate"
        );
        outline.apply_dict_language_to_subtree(scene, &tags("tr-TR"));
        assert_eq!(
            lang_of(&outline, scene),
            tags(""),
            "an inert call writes nothing"
        );
    }
}

// ── explicit Book-filing propagation ("Apply to children") ──
//
// `books` is a **relationship** (a junction table), not a scalar list like
// `dict_language`, so unlike `apply_language` above this also proves the
// write actually reaches the junction rather than the entity's own scalar
// field; see `set_descendants_books_uc`'s own header for why the scalar
// `GetMulti`/`UpdateMulti` path would silently no-op for this field.
#[cfg(not(feature = "mocks"))]
mod apply_books {
    use super::recommend::{seed, seed_item};
    use super::*;

    /// Book > Chapter > Scene, plus an outsider after the chapter's subtree.
    /// Same shape as `apply_language`'s `seed_tree`, plus two more `Folder/
    /// Book` rows to serve as filing targets. Any live `BinderItem` id is a
    /// legal target for `books` (nothing in the schema enforces that a
    /// target actually resolves to a `Folder/Book`; see the field's own doc
    /// comment), but using real Book rows keeps the fixture honest.
    fn seed_tree(outline: &OutlineViewModel, binder: u64) -> (u64, u64, u64, u64, u64, u64) {
        let book = seed_item(
            outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::Book,
            0,
            0,
        );
        let chapter = seed_item(
            outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::ChapterScene,
            1,
            1,
        );
        let scene = seed_item(
            outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            2,
            2,
        );
        // A sibling scene back at the Book's level: NOT part of the chapter's subtree.
        let outsider = seed_item(
            outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            1,
            3,
        );
        let book_one = seed_item(
            outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::Book,
            0,
            4,
        );
        let book_two = seed_item(
            outline,
            binder,
            BinderItemRole::Folder,
            BinderItemSubRole::Book,
            0,
            5,
        );
        (book, chapter, scene, outsider, book_one, book_two)
    }

    fn books_of(outline: &OutlineViewModel, id: u64) -> Vec<u64> {
        outline.item_dto(id).map(|d| d.books).unwrap_or_default()
    }

    #[test]
    fn writes_every_descendant_and_leaves_everything_else_alone() {
        let (outline, binder) = seed();
        let (book, chapter, scene, outsider, book_one, book_two) = seed_tree(&outline, binder);

        outline.apply_books_to_subtree(chapter, &[book_one, book_two]);

        assert_eq!(
            books_of(&outline, scene),
            vec![book_one, book_two],
            "the descendant is written"
        );
        assert!(
            books_of(&outline, book).is_empty(),
            "an ancestor is untouched"
        );
        assert!(
            books_of(&outline, outsider).is_empty(),
            "a non-descendant is untouched"
        );
        assert!(
            books_of(&outline, chapter).is_empty(),
            "the item itself is untouched: the Inspector's own Books section owns that"
        );
    }

    /// The whole point of the composite: an over-broad apply is one Ctrl+Z, not
    /// one per descendant.
    #[test]
    fn is_a_single_undo_step() {
        let (outline, binder) = seed();
        outline.init_stack();
        let (_book, chapter, scene, _outsider, book_one, _book_two) = seed_tree(&outline, binder);
        let stack = outline.stack();

        outline.apply_books_to_subtree(chapter, &[book_one]);
        assert_eq!(books_of(&outline, scene), vec![book_one]);

        undo_redo_commands::undo(&outline.app_ctx, stack).unwrap();
        assert!(
            books_of(&outline, scene).is_empty(),
            "one undo reverses the whole apply, not just the last descendant"
        );

        undo_redo_commands::redo(&outline.app_ctx, stack).unwrap();
        assert_eq!(
            books_of(&outline, scene),
            vec![book_one],
            "and redo puts it back"
        );
    }

    /// An empty list is a legitimate value to push, matching
    /// `apply_dict_language_to_subtree`'s own documented behaviour: it clears
    /// the subtree back to "not yet filed," the only way to undo an
    /// over-broad apply after the fact without visiting every child by hand.
    #[test]
    fn an_empty_list_clears_the_subtree() {
        let (outline, binder) = seed();
        let (_book, chapter, scene, _outsider, book_one, _book_two) = seed_tree(&outline, binder);
        outline.apply_books_to_subtree(chapter, &[book_one]);
        assert_eq!(books_of(&outline, scene), vec![book_one]);

        outline.apply_books_to_subtree(chapter, &[]);
        assert!(
            books_of(&outline, scene).is_empty(),
            "cleared back to not filed"
        );
    }

    /// A descendant that already carries its own filing loses it to the
    /// parent's current value: `apply` overwrites, it does not merge.
    #[test]
    fn overwrites_a_descendant_that_already_had_its_own_filing() {
        let (outline, binder) = seed();
        let (_book, chapter, scene, _outsider, book_one, book_two) = seed_tree(&outline, binder);
        outline.apply_books_to_subtree(chapter, &[book_one]);
        assert_eq!(books_of(&outline, scene), vec![book_one]);

        outline.apply_books_to_subtree(chapter, &[book_two]);
        assert_eq!(
            books_of(&outline, scene),
            vec![book_two],
            "the parent's current value replaces the child's own, it does not join it"
        );
    }

    /// A leaf has no subtree, so the button is never offered. The call is
    /// inert too, if it somehow fires anyway.
    #[test]
    fn a_leaf_has_no_descendants_and_the_call_is_a_noop() {
        let (outline, binder) = seed();
        let (_book, _chapter, scene, _outsider, book_one, _book_two) = seed_tree(&outline, binder);
        assert!(
            outline.subtree_descendants(scene).is_empty(),
            "the button's own gate"
        );
        outline.apply_books_to_subtree(scene, &[book_one]);
        assert!(
            books_of(&outline, scene).is_empty(),
            "an inert call writes nothing"
        );
    }
}

// ── "New binder…": the name is asked for BEFORE anything is written ──
//
// The regression these pin: `new_binder` used to create the binder outright and
// then open the *rename* dialog on it, so both of that dialog's buttons left a
// binder behind. Cancel meant "keep the one I just made, called New Binder",
// which is not what Cancel says.
#[cfg(not(feature = "mocks"))]
mod new_binder {
    use super::recommend::seed;
    use super::*;

    use teksilo::core::ModalContent;
    use teksilo::core::accessibility::widget_id_to_node_id;
    use teksilo::core::widget_id::WidgetId;
    use teksilo::core::widget_tree::WidgetTree;
    use teksilo::i18n::lit;
    use teksilo::widgets::Button;

    fn binders_of(outline: &OutlineViewModel) -> Vec<u64> {
        let work_id = outline.ids.work_id.get().expect("the seeded Work");
        work_commands::get_work_relationship(
            &outline.app_ctx,
            &work_id,
            &WorkRelationshipField::Binders,
        )
        .unwrap()
    }

    fn name_of(outline: &OutlineViewModel, binder: u64) -> String {
        binder_commands::get_binder(&outline.app_ctx, &binder)
            .unwrap()
            .expect("the binder must exist")
            .name
    }

    /// Descendants of `root` whose type name contains `needle`. Locale-independent,
    /// unlike hunting the OK/Cancel buttons by their translated label. Same walk as
    /// `the_rename_dialog_appears_and_a_submitted_title_actually_renames`.
    fn collect(tree: &WidgetTree, root: WidgetId, needle: &str, out: &mut Vec<WidgetId>) {
        if tree
            .widget_type_name(root)
            .is_some_and(|t| t.contains(needle))
        {
            out.push(root);
        }
        for c in tree.children(root) {
            collect(tree, c, needle, out);
        }
    }

    fn click(tree: &mut WidgetTree, target: WidgetId) {
        tree.dispatch_event(WidgetEvent::AccessAction {
            action: teksilo::core::accesskit::Action::Click,
            target: Some(target),
            target_node: widget_id_to_node_id(target),
            data: None,
        });
    }

    /// Mirror `new_binder_row`'s wiring exactly (`.on_activate_fn(move |ctx|
    /// outline.new_binder(ctx))`), activate it, and mount the dialog it queues.
    /// Returns the tree and the dialog body's root.
    fn present(outline: &OutlineViewModel) -> (WidgetTree, WidgetId) {
        let vm = outline.clone();
        let mut tree = WidgetTree::new().with_theme(intui::light());
        let trigger =
            tree.add(Button::new(lit!("new binder")).on_activate_fn(move |ctx| vm.new_binder(ctx)));
        tree.layout(SizeProposal::exact(420.0, 60.0));
        click(&mut tree, trigger);

        assert!(
            tree.has_pending_modal_requests(),
            "the row must ask before it writes: a modal request has to be queued"
        );
        let request = tree.drain_pending_modal_requests().pop().unwrap().request;
        let ModalContent::Deferred(builder) = request.content else {
            panic!("InputDialog must present as deferred content");
        };
        let content_id = builder(&mut tree);
        tree.layout(SizeProposal::exact(420.0, 180.0));
        (tree, content_id)
    }

    /// Footer order is Cancel, then OK (`InputDialogBody::build`).
    fn footer_buttons(tree: &WidgetTree, content_id: WidgetId) -> (WidgetId, WidgetId) {
        let mut buttons = Vec::new();
        collect(tree, content_id, "Button", &mut buttons);
        assert_eq!(
            buttons.len(),
            2,
            "the InputDialog footer is exactly Cancel then OK"
        );
        (buttons[0], buttons[1])
    }

    /// **The reported bug.** Cancel must leave the project exactly as it was.
    #[test]
    fn cancel_creates_nothing() {
        let (outline, binder) = seed();
        assert_eq!(binders_of(&outline), vec![binder], "the seed's one binder");

        let (mut tree, content_id) = present(&outline);
        let (cancel, _ok) = footer_buttons(&tree, content_id);
        click(&mut tree, cancel);

        assert_eq!(
            binders_of(&outline),
            vec![binder],
            "Cancel must not leave a stray binder behind"
        );
        assert_eq!(
            outline.filters.binder.get(),
            None,
            "and the switcher stays where it was"
        );
    }

    /// The other half: OK is what creates it, appended to the Work's ordered list,
    /// named as typed, and shown in the switcher.
    #[test]
    fn ok_creates_the_binder_under_the_typed_name() {
        let (outline, binder) = seed();
        let (mut tree, content_id) = present(&outline);

        let mut fields = Vec::new();
        collect(&tree, content_id, "TextInputField", &mut fields);
        let field = *fields
            .first()
            .expect("the InputDialog must mount its text field");
        tree.dispatch_event(WidgetEvent::AccessAction {
            action: teksilo::core::accesskit::Action::SetValue,
            target: Some(field),
            target_node: widget_id_to_node_id(field),
            data: Some(teksilo::core::accesskit::ActionData::Value(
                "Research".into(),
            )),
        });
        // The field debounces onto its outer `Signal<String>` on a frame tick, so OK
        // cannot see the edit until one happens.
        tree.request_frame();
        tree.tick_animations(std::time::Duration::from_millis(16));
        tree.layout(SizeProposal::exact(420.0, 180.0));

        let (_cancel, ok) = footer_buttons(&tree, content_id);
        click(&mut tree, ok);

        let created = *binders_of(&outline)
            .last()
            .expect("the Work must have binders");
        assert_eq!(
            binders_of(&outline),
            vec![binder, created],
            "appended after the existing binder, not inserted before it"
        );
        assert_eq!(name_of(&outline, created), "Research", "named as typed");
        assert_eq!(
            outline.filters.binder.get(),
            Some(created),
            "the switcher moves to the new binder"
        );
    }

    /// The dialog is pre-filled, so a writer who wants the default just presses
    /// Enter. The default is translated too, unlike the hardcoded "New Binder"
    /// this replaces.
    #[test]
    fn the_dialog_is_prefilled_with_a_usable_default() {
        let (outline, _binder) = seed();
        let (mut tree, content_id) = present(&outline);

        let mut fields = Vec::new();
        collect(&tree, content_id, "TextInputField", &mut fields);
        let field = *fields.first().expect("the dialog mounts its text field");
        let update = tree.sync_accessibility();
        let field_node = widget_id_to_node_id(field);
        let value = update
            .nodes
            .iter()
            .find(|(id, _)| *id == field_node)
            .and_then(|(_, n)| n.value())
            .map(|v| v.to_string());
        assert_eq!(
            value.as_deref(),
            Some(&*String::from(tr!(binder_default_name()))),
            "pre-filled with the translated default name"
        );
    }

    /// A blank name is refused, the same guard `begin_rename` applies to a binder.
    /// The dialog's validator greys OK out; this is the backstop under it.
    #[test]
    fn a_blank_name_creates_nothing() {
        let (outline, binder) = seed();
        assert_eq!(outline.create_binder("   "), None);
        assert_eq!(binders_of(&outline), vec![binder]);
        assert_eq!(
            outline.filters.binder.get(),
            None,
            "and the switcher is left where it was"
        );
    }

    /// A name is trimmed on the way in, so no binder is named " Research ".
    #[test]
    fn the_name_is_trimmed() {
        let (outline, _binder) = seed();
        let created = outline.create_binder("  Research  ").expect("created");
        assert_eq!(name_of(&outline, created), "Research");
    }

    /// With no project open there is nothing to append to, so the row is inert.
    #[test]
    fn with_no_work_open_nothing_is_created() {
        let outline = OutlineViewModel::new_default(Rc::new(AppContext::new()), AppIds::default());
        assert_eq!(outline.create_binder("Research"), None);
    }
}

#[cfg(not(feature = "mocks"))]
mod reveal {
    use super::recommend::{key_of, seed, seed_item};
    use super::*;
    use teksilo::widgets::{
        DockOpenLocation, DockSide, DockWidget, DockWidgetId, DockingLayout, RectWidget,
    };

    /// "Reveal in outline" brings the binder itself in front, not merely the left
    /// side: with Search in front, the row it selected was in a panel nobody saw.
    #[test]
    fn revealing_an_item_brings_the_binder_in_front_of_another_left_panel() {
        let (outline, binder) = seed();
        let scene = seed_item(
            &outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            0,
            0,
        );
        let docking = outline.docking();
        let search = DockWidgetId::from_raw(crate::docks::SEARCH_DOCK_ID);
        // `DockingLayout::dock` registers at builder time, so the builder can be
        // dropped at once: no widget tree needed.
        drop(
            DockingLayout::new(docking.clone())
                .dock(DockWidget::new(outline.dock_id(), lit!("Binder"), |_| {
                    RectWidget::new()
                }))
                .dock(DockWidget::new(search, lit!("Search"), |_| {
                    RectWidget::new()
                })),
        );
        outline.open_in_layout();
        docking.open_dock(search, DockOpenLocation::side(DockSide::Leading).new_tab());
        docking.reveal_dock(search);
        let binder_tab = docking
            .dock_location(outline.dock_id())
            .expect("the binder is on the desk")
            .tab_idx;
        assert_ne!(
            docking.side_selected_tab(DockSide::Leading),
            binder_tab,
            "precondition: Search is in front"
        );

        outline.reveal_item(key_of(&outline, scene));

        assert_eq!(
            docking.side_selected_tab(DockSide::Leading),
            binder_tab,
            "the binder must come in front of Search"
        );
        assert!(outline.is_visible().get(), "and the left side must show");
    }
}

// ── Indent next to the trash ──
//
// A trashed row keeps its place in the binder, hidden. Indenting a row against it, or
// leaving it inside its subtree, stored a structure the writer never saw: the row showed
// under the live row above, and emptying the trash deleted it with the hidden one.

#[cfg(not(feature = "mocks"))]
mod indent_next_to_the_trash {
    use super::recommend::{key_of, seed, seed_item};
    use super::*;
    use frontend::trash_management::EmptyTrashDto;

    fn order_of(outline: &OutlineViewModel, binder: u64) -> Vec<u64> {
        binder_commands::get_binder_relationship(
            &outline.app_ctx,
            &binder,
            &BinderRelationshipField::BinderItems,
        )
        .unwrap()
    }

    #[test]
    fn a_row_indented_after_a_trashed_chapter_nests_under_the_live_one_and_survives_the_trash() {
        let (outline, binder) = seed();
        outline.init_stack();
        let folder = |indent, index| {
            seed_item(
                &outline,
                binder,
                BinderItemRole::Folder,
                BinderItemSubRole::ChapterScene,
                indent,
                index,
            )
        };
        let b = folder(0, 0);
        let c = folder(0, 1);
        let d = folder(0, 2);
        outline.trash_keys(&[key_of(&outline, c)]);
        let stack = outline.stack();

        outline.selection.select(key_of(&outline, d));
        outline.indent_selected();

        let dto = |id| outline.item_dto(id).unwrap();
        assert_eq!(
            dto(d).indent,
            1,
            "D nests under B, the row the writer sees above it"
        );
        assert_eq!(
            order_of(&outline, binder),
            vec![b, d, c],
            "and is stored there: in front of the trashed chapter, not inside it"
        );
        assert!(!dto(c).activated);
        assert_eq!(dto(c).indent, 0);

        // One undo step puts everything back.
        undo_redo_commands::undo(&outline.app_ctx, stack).unwrap();
        assert_eq!(order_of(&outline, binder), vec![b, c, d]);
        assert_eq!(dto(d).indent, 0);
        undo_redo_commands::redo(&outline.app_ctx, stack).unwrap();
        assert_eq!(order_of(&outline, binder), vec![b, d, c]);
        assert_eq!(dto(d).indent, 1);

        let work_id = outline.ids.work_id.get().unwrap();
        trash_management_commands::empty_trash(&outline.app_ctx, stack, &EmptyTrashDto { work_id })
            .unwrap();
        assert!(outline.item_dto(c).is_none(), "the trashed chapter goes");
        assert!(
            outline.item_dto(d).is_some(),
            "the row the writer sees stays"
        );
        assert_eq!(order_of(&outline, binder), vec![b, d]);
    }
}

// ── renaming in place, in the real tree (real backend: the rows have to exist) ──
#[cfg(not(feature = "mocks"))]
mod in_place {
    use std::cell::RefCell;

    use super::recommend::{binder_key_of, key_of, order_of, rec, seed, seed_item};
    use super::*;
    use skribisto_model::CreateType;
    use teksilo::core::widget_tree::WidgetTree;

    const VIEW: SizeProposal = SizeProposal {
        width: Some(320.0),
        height: Some(600.0),
    };

    /// The binder tree exactly as the dock builds it, mounted headless, with the rows
    /// the writer opened recorded.
    struct Binder {
        outline: OutlineViewModel,
        tree: WidgetTree,
        root: WidgetId,
        opened: Rc<RefCell<Vec<u64>>>,
    }

    impl Binder {
        fn mount(outline: &OutlineViewModel) -> Self {
            let opened: Rc<RefCell<Vec<u64>>> = Rc::new(RefCell::new(Vec::new()));
            let record = opened.clone();
            let on_open: crate::binder::dock::OpenItemFn =
                Rc::new(move |id, _title, _ctx| record.borrow_mut().push(id));
            let mut tree = crate::test_support::tree_with_events(&outline.app_ctx);
            let root = tree.add_boxed(Box::new(crate::binder::dock::binder_tree(
                outline.clone(),
                outline.app_ctx.clone(),
                on_open,
                Signal::new(None),
                Signal::new(Default::default()),
            )));
            let mut binder = Self {
                outline: outline.clone(),
                tree,
                root,
                opened,
            };
            binder.settle();
            binder
        }

        /// Lay out and run what the build queued for after mount (the field taking the
        /// keyboard) until it stops changing.
        fn settle(&mut self) {
            for _ in 0..4 {
                self.tree.layout(VIEW);
                self.tree
                    .run_mount_actions(&mut teksilo::core::NoopWindowOps);
            }
            self.tree.layout(VIEW);
        }

        fn tree_id(&self) -> WidgetId {
            self.outline
                .rename
                .tree_id()
                .expect("the tree must have told the view-model where it is")
        }

        /// The keyboard on the tree, as a click on it or Tab into it leaves it.
        fn focus_tree(&mut self) {
            let id = self.tree_id();
            self.tree.focus(id);
            self.settle();
        }

        fn press(&mut self, key: Key) {
            self.tree.press_key(key, Modifiers::NONE);
            self.settle();
        }

        fn type_text(&mut self, text: &str) {
            let id = self.tree_id();
            self.tree.type_text(id, text);
            self.settle();
        }

        /// The rename field holding the keyboard, if one does.
        fn focused_field(&self) -> Option<WidgetId> {
            self.tree.focused().filter(|id| {
                self.tree
                    .widget_type_name(*id)
                    .is_some_and(|n| n.contains("TextInputField"))
            })
        }

        fn field(&self) -> WidgetId {
            self.focused_field()
                .expect("the rename field must hold the keyboard")
        }

        /// The drawn titles of the rows, top to bottom.
        fn titles(&self) -> Vec<WidgetId> {
            let mut out = Vec::new();
            let mut stack = vec![self.root];
            while let Some(id) = stack.pop() {
                if self
                    .tree
                    .widget_type_name(id)
                    .is_some_and(|n| n.ends_with("RowTitle"))
                {
                    out.push(id);
                }
                stack.extend(self.tree.children(id));
            }
            out.sort_by(|a, b| self.tree.bounds(*a).y.total_cmp(&self.tree.bounds(*b).y));
            out
        }

        /// The centre of the `row`th row's title (0 is the binder's own row).
        fn title_at(&self, row: usize) -> teksilo::canvas::Point {
            let titles = self.titles();
            self.tree.bounds(titles[row]).center()
        }

        /// One plain click at `at`, and the frame after it.
        fn click_at(&mut self, at: teksilo::canvas::Point) {
            self.tree.pointer_move(at);
            self.tree.pointer_down_button(at, PointerButton::Primary);
            self.tree.pointer_up_button(at, PointerButton::Primary);
            self.settle();
        }
    }

    fn title(outline: &OutlineViewModel, id: u64) -> String {
        outline.item_dto(id).unwrap().title
    }

    fn scene(outline: &OutlineViewModel, binder: u64, index: i32) -> u64 {
        seed_item(
            outline,
            binder,
            BinderItemRole::Item,
            BinderItemSubRole::Scene,
            0,
            index,
        )
    }

    /// F2 opens a field in the row, holding the title, all of it selected and with the
    /// keyboard in it: what is typed replaces the title, and Enter keeps it and hands
    /// the keyboard back to the tree with the row still selected.
    ///
    /// Replaces the old modal dialog's end-to-end test, and keeps what it guarded: the
    /// write is resolved through the live tree by key, after the edit, not by a key
    /// captured before it.
    #[test]
    fn f2_renames_the_row_in_place_and_enter_gives_the_keyboard_back() {
        let (outline, binder) = seed();
        let item = scene(&outline, binder, 0);
        let key = key_of(&outline, item);
        outline.selection().select(key);
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        b.press(Key::F2);
        assert_eq!(outline.renaming(), Some(key));
        b.field();
        assert_eq!(outline.rename_buffer().get(), "Item/Scene");

        // Typing replaces the whole title: it was selected.
        b.type_text("Rain");
        b.press(Key::Enter);

        assert_eq!(title(&outline, item), "Rain");
        assert_eq!(outline.renaming(), None, "Enter ends the edit");
        assert_eq!(
            b.tree.focused(),
            Some(b.tree_id()),
            "the keyboard goes back to the tree"
        );
        assert_eq!(outline.selection().selected_keys(), vec![key]);
        assert!(
            b.opened.borrow().is_empty(),
            "Enter in the field must not also open the row"
        );
    }

    /// Escape leaves the title as it was, writes nothing, and gives the keyboard back.
    #[test]
    fn escape_leaves_the_title() {
        let (outline, binder) = seed();
        outline.init_stack();
        let item = scene(&outline, binder, 0);
        let key = key_of(&outline, item);
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        outline.begin_rename(key);
        b.settle();
        b.type_text("Thunder");
        b.press(Key::Escape);

        assert_eq!(title(&outline, item), "Item/Scene");
        assert_eq!(outline.renaming(), None);
        assert_eq!(b.tree.focused(), Some(b.tree_id()));
        assert!(
            !undo_redo_commands::can_undo(&outline.app_ctx, outline.stack()),
            "a cancelled rename leaves nothing to undo"
        );
    }

    /// Leaving the field for something else keeps what was typed, as clicking away
    /// from the corkboard's title does, and leaves the keyboard where the writer went.
    #[test]
    fn leaving_the_field_keeps_the_new_title() {
        let (outline, binder) = seed();
        let item = scene(&outline, binder, 0);
        let mut b = Binder::mount(&outline);
        let elsewhere = b.tree.add(teksilo::widgets::Button::new(lit!("elsewhere")));
        b.focus_tree();
        outline.begin_rename(key_of(&outline, item));
        b.settle();
        b.type_text("Dusk");

        b.tree.focus(elsewhere);
        b.settle();

        assert_eq!(title(&outline, item), "Dusk");
        assert_eq!(outline.renaming(), None);
        assert_eq!(
            b.tree.focused(),
            Some(elsewhere),
            "focus stays where it went"
        );
    }

    /// Right-clicking the field opens its own Cut, Copy and Paste menu, which takes the
    /// keyboard. That used to count as leaving the field: the edit was stored and the
    /// field rebuilt away, so what the menu then did was lost. The edit now stays open
    /// through the menu, and the keyboard comes back to the field when it closes.
    #[test]
    fn the_fields_own_menu_keeps_the_edit_open() {
        let (outline, binder) = seed();
        let item = scene(&outline, binder, 0);
        let key = key_of(&outline, item);
        let mut b = Binder::mount(&outline);
        b.focus_tree();
        outline.begin_rename(key);
        b.settle();
        b.type_text("Rain");
        let field = b.field();

        let at = b.tree.bounds(field).center();
        b.tree.pointer_move(at);
        b.tree.pointer_down_button(at, PointerButton::Secondary);
        b.tree.pointer_up_button(at, PointerButton::Secondary);
        b.settle();
        assert_ne!(b.tree.focused(), Some(field), "the menu took the keyboard");
        assert_eq!(
            outline.renaming(),
            Some(key),
            "opening the menu ended the edit"
        );
        assert_eq!(
            title(&outline, item),
            "Item/Scene",
            "the menu stored the title"
        );

        // Escape closes the menu, and the keyboard is back in the same field.
        b.press(Key::Escape);
        assert_eq!(b.focused_field(), Some(field));
        assert_eq!(outline.renaming(), Some(key));
        b.type_text("y");
        b.press(Key::Enter);
        assert_eq!(title(&outline, item), "Rainy");
    }

    /// With the pointer resting over the field, Tab still leaves it and ends the edit:
    /// only a pointer press keeps it open for the field's own menu.
    #[test]
    fn tab_ends_the_edit_with_the_pointer_over_the_field() {
        let (outline, binder) = seed();
        let item = scene(&outline, binder, 0);
        let mut b = Binder::mount(&outline);
        b.tree.add(teksilo::widgets::Button::new(lit!("elsewhere")));
        b.focus_tree();
        outline.begin_rename(key_of(&outline, item));
        b.settle();
        b.type_text("Dusk");
        let field = b.field();
        b.tree.pointer_move(b.tree.bounds(field).center());
        b.settle();

        b.press(Key::Tab);

        assert_ne!(b.tree.focused(), Some(field), "Tab did not leave the field");
        assert_eq!(outline.renaming(), None);
        assert_eq!(title(&outline, item), "Dusk");
    }

    /// A right-click on another row is a real departure: the edit ends and keeps what
    /// was typed.
    #[test]
    fn a_right_click_elsewhere_ends_the_edit() {
        let (outline, binder) = seed();
        let item = scene(&outline, binder, 0);
        // A second row, below the first, to right-click.
        scene(&outline, binder, 1);
        let mut b = Binder::mount(&outline);
        b.focus_tree();
        outline.begin_rename(key_of(&outline, item));
        b.settle();
        b.type_text("Dusk");
        let field = b.field();
        let below = b.tree.bounds(field).center();
        let at = teksilo::prelude::Point {
            x: below.x,
            y: below.y + 3.0 * b.tree.bounds(field).height,
        };
        b.tree.pointer_move(at);
        b.tree.pointer_down_button(at, PointerButton::Secondary);
        b.tree.pointer_up_button(at, PointerButton::Secondary);
        b.settle();

        assert_eq!(outline.renaming(), None);
        assert_eq!(title(&outline, item), "Dusk");
    }

    /// While the keyboard is in the field, the shortcuts that act on the binder's
    /// selection do nothing: Ctrl+D would copy the row under the edit, and Ctrl+Enter
    /// would open it to the side.
    #[test]
    fn the_selection_shortcuts_stay_out_of_an_edit() {
        let (outline, binder) = seed();
        let item = scene(&outline, binder, 0);
        let key = key_of(&outline, item);
        outline.selection().select(key);
        let mut b = Binder::mount(&outline);
        b.focus_tree();
        assert!(outline.selected_item().is_some());
        outline.begin_rename(key);
        b.settle();
        let rows = order_of(&outline, binder).len();

        outline.duplicate_selected();
        b.settle();
        assert_eq!(
            order_of(&outline, binder).len(),
            rows,
            "Ctrl+D copied the row"
        );
        assert_eq!(
            outline.selected_item(),
            None,
            "Ctrl+Enter would open the row"
        );
        assert_eq!(outline.renaming(), Some(key));

        b.press(Key::Escape);
        assert_eq!(outline.selected_item().map(|(id, _)| id), Some(item));
    }

    /// Enter on an untouched title writes nothing, so it leaves no undo step.
    #[test]
    fn an_unchanged_title_adds_no_undo_step() {
        let (outline, binder) = seed();
        outline.init_stack();
        let item = scene(&outline, binder, 0);
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        outline.begin_rename(key_of(&outline, item));
        b.settle();
        b.press(Key::Enter);

        assert_eq!(outline.renaming(), None);
        assert!(!undo_redo_commands::can_undo(
            &outline.app_ctx,
            outline.stack()
        ));
    }

    /// An untitled chapter opens its field empty, with its generated name as the
    /// placeholder; and emptying a titled chapter gives it its generated name back.
    #[test]
    fn an_emptied_chapter_title_falls_back_to_its_generated_name() {
        let (outline, binder) = seed();
        outline.add_recommended(None, &rec(CreateType::Chapter, Relation::Child));
        let chapter = order_of(&outline, binder)[0];
        let key = key_of(&outline, chapter);
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        outline.begin_rename(key);
        b.settle();
        b.field();
        assert_eq!(outline.rename_buffer().get(), "", "the stored title, empty");
        let generated = outline
            .rename_placeholder()
            .expect("an untitled chapter shows its generated name as the placeholder");
        assert!(!generated.is_empty());

        b.type_text("The Crossing");
        b.press(Key::Enter);
        assert_eq!(title(&outline, chapter), "The Crossing");

        outline.begin_rename(key);
        b.settle();
        b.press(Key::Backspace);
        b.press(Key::Enter);
        assert_eq!(
            title(&outline, chapter),
            "",
            "an emptied item title is kept"
        );
        assert_eq!(
            outline.model.node(&key).and_then(|n| n.fallback_label),
            Some(generated),
            "and the row reads its generated name again"
        );
    }

    /// A binder has no generated name to fall back on: an emptied name is refused and
    /// the old one stands.
    #[test]
    fn an_emptied_binder_name_is_refused() {
        let (outline, binder) = seed();
        let key = binder_key_of(&outline, binder);
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        outline.begin_rename(key);
        b.settle();
        b.press(Key::Backspace);
        b.press(Key::Enter);

        assert_eq!(
            outline.node_item(key).map(|(_, name)| name).as_deref(),
            Some("B")
        );
        assert_eq!(outline.renaming(), None);
    }

    /// While the field has the keyboard, the tree's own keys do not reach the tree:
    /// Delete edits the text and does not trash the row, the arrows move the caret and
    /// not the selection, and F2 does not restart anything.
    #[test]
    fn the_trees_keys_stay_out_of_the_field() {
        let (outline, binder) = seed();
        let first = scene(&outline, binder, 0);
        let second = scene(&outline, binder, 1);
        let key = key_of(&outline, first);
        outline.selection().select(key);
        let mut b = Binder::mount(&outline);
        b.focus_tree();
        b.press(Key::F2);
        let field = b.field();

        for k in [
            Key::Delete,
            Key::ArrowDown,
            Key::ArrowUp,
            Key::ArrowRight,
            Key::PageDown,
            Key::Home,
            Key::End,
            Key::F2,
        ] {
            b.press(k);
        }
        b.tree.press_key(Key::Character(']'), Modifiers::CTRL);
        b.settle();

        assert_eq!(outline.renaming(), Some(key), "still renaming the same row");
        assert_eq!(b.tree.focused(), Some(field), "the field kept the keyboard");
        assert_eq!(outline.selection().selected_keys(), vec![key]);
        assert_eq!(
            order_of(&outline, binder),
            vec![first, second],
            "nothing was trashed or moved"
        );
        assert!(outline.item_dto(first).unwrap().activated);
    }

    /// A click in the field places the caret: it does not open the row in a tab. And
    /// press-move-release in it selects text: it does not drag the row away.
    #[test]
    fn a_click_or_a_drag_in_the_field_stays_in_the_field() {
        let (outline, binder) = seed();
        let first = scene(&outline, binder, 0);
        let second = scene(&outline, binder, 1);
        let third = scene(&outline, binder, 2);
        let key = key_of(&outline, first);
        let mut b = Binder::mount(&outline);
        b.focus_tree();
        outline.begin_rename(key);
        b.settle();
        let field = b.field();

        b.tree.click(field);
        b.settle();
        assert!(b.opened.borrow().is_empty(), "the row was opened");
        assert_eq!(outline.renaming(), Some(key));
        assert_eq!(b.tree.focused(), Some(field));

        // Down the rows, well past any drag threshold, and let go below the last one.
        let from = b.tree.bounds(field).center();
        b.tree.pointer_down_button(from, PointerButton::Primary);
        for step in 1..=12 {
            b.tree.pointer_move(teksilo::canvas::Point::new(
                from.x + 2.0,
                from.y + step as f32 * 10.0,
            ));
        }
        let to = teksilo::canvas::Point::new(from.x + 2.0, from.y + 120.0);
        b.tree.pointer_up_button(to, PointerButton::Primary);
        b.settle();

        assert_eq!(
            order_of(&outline, binder),
            vec![first, second, third],
            "a drag in the field moved the row"
        );
        assert!(b.opened.borrow().is_empty());
    }

    /// The headline of rename-on-create, through the real timing: the new row exists
    /// in the model when the create returns, but its widgets only on the next build. The
    /// field still ends up holding the keyboard with the placeholder name selected.
    ///
    /// Creating then naming is two undo steps, the name first.
    #[test]
    fn a_note_created_in_the_binder_asks_for_its_name() {
        let (outline, binder) = seed();
        outline.init_stack();
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        outline.add_recommended_in_binder(None, &rec(CreateType::Note, Relation::Child));
        let note = order_of(&outline, binder)[0];
        let placeholder: String =
            crate::binder::create_labels::default_title(CreateType::Note).into();
        assert_eq!(outline.renaming(), Some(key_of(&outline, note)));
        b.settle();
        b.field();

        b.type_text("Ideas");
        b.press(Key::Enter);
        assert_eq!(title(&outline, note), "Ideas");

        let stack = outline.stack();
        undo_redo_commands::undo(&outline.app_ctx, stack).unwrap();
        assert_eq!(
            title(&outline, note),
            placeholder,
            "the first undo takes the name back"
        );
        undo_redo_commands::undo(&outline.app_ctx, stack).unwrap();
        outline.reload();
        assert!(
            outline.key_for_item(note).is_none(),
            "the second undo takes the note back"
        );
    }

    /// Escape on the new row keeps the placeholder name, and the create is then the one
    /// and only undo step.
    #[test]
    fn escape_on_a_new_note_keeps_its_default_name_and_one_undo_step() {
        let (outline, binder) = seed();
        outline.init_stack();
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        outline.add_recommended_in_binder(None, &rec(CreateType::Folder, Relation::Child));
        b.settle();
        b.field();
        b.press(Key::Escape);

        let folder = order_of(&outline, binder)[0];
        let want: String = crate::binder::create_labels::default_title(CreateType::Folder).into();
        assert_eq!(title(&outline, folder), want);
        let stack = outline.stack();
        undo_redo_commands::undo(&outline.app_ctx, stack).unwrap();
        assert!(
            !undo_redo_commands::can_undo(&outline.app_ctx, stack),
            "the create was the only step"
        );
    }

    /// Turn the seeded Work's chapter numbering on or off.
    fn set_numbering(outline: &OutlineViewModel, on: bool) {
        let work_id = outline.ids.work_id.get().unwrap();
        let mut work = work_commands::get_work(&outline.app_ctx, &work_id)
            .unwrap()
            .unwrap();
        work.number_chapters = on;
        work_commands::update_work(&outline.app_ctx, None, &work.into()).unwrap();
        outline.reload();
    }

    /// A row born untitled and named by its place does not ask for a name, even from
    /// the binder; and a create from anywhere else never does.
    #[test]
    fn only_a_named_type_created_in_the_binder_asks_for_its_name() {
        let (outline, _binder) = seed();
        set_numbering(&outline, true);
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        outline.add_recommended_in_binder(None, &rec(CreateType::Chapter, Relation::Child));
        b.settle();
        assert_eq!(outline.renaming(), None, "a chapter is named by its place");
        assert_eq!(b.tree.focused(), Some(b.tree_id()));

        // The door the Overview and the corkboard reach, through `binder.new_item`
        // with `in_binder: false`.
        outline.add_recommended(None, &rec(CreateType::Note, Relation::Child));
        b.settle();
        assert_eq!(
            outline.renaming(),
            None,
            "a note created outside the binder must not take the keyboard"
        );
        assert_eq!(b.tree.focused(), Some(b.tree_id()));
    }

    /// With numbering on, the types that ask are the ones born with a placeholder.
    /// With it off, a book, a part and a chapter ask too, though they are born
    /// untitled: nothing names them apart. A scene never asks.
    #[test]
    fn the_types_the_writer_names_are_the_types_born_with_a_placeholder() {
        use crate::binder::create_labels::{initial_title, named_on_creation};
        for create_type in CreateType::ALL {
            let asks = named_on_creation(create_type, true);
            if create_type == CreateType::StoryBibleEntry {
                assert!(!asks, "a story bible entry asks in its own step");
                assert!(!named_on_creation(create_type, false));
                continue;
            }
            let named =
                !initial_title(create_type).is_empty() && create_type != CreateType::EndOfBook;
            assert_eq!(asks, named, "{create_type:?}");
            let structural = matches!(
                create_type,
                CreateType::Book | CreateType::Part | CreateType::Chapter
            );
            assert_eq!(
                named_on_creation(create_type, false),
                named || structural,
                "{create_type:?}, numbering off"
            );
        }
    }

    /// In a book that does not number its chapters, a chapter created in the binder
    /// asks for its name, as a note does. The field opens empty, with the word the
    /// row shows ("Chapter") as its placeholder; Escape leaves the chapter untitled,
    /// and what is typed is its title. Created anywhere else, it still takes nothing.
    #[test]
    fn an_unnumbered_chapter_created_in_the_binder_asks_for_its_name() {
        let (outline, binder) = seed();
        set_numbering(&outline, false);
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        outline.add_recommended_in_binder(None, &rec(CreateType::Chapter, Relation::Child));
        let chapter = order_of(&outline, binder)[0];
        let key = key_of(&outline, chapter);
        assert_eq!(outline.renaming(), Some(key));
        b.settle();
        b.field();
        assert_eq!(
            outline.rename_buffer().get(),
            "",
            "nothing is stored to show"
        );
        let shown = outline.model.node(&key).and_then(|n| n.fallback_label);
        assert!(shown.as_deref().is_some_and(|s| !s.is_empty()));
        assert_eq!(
            outline.rename_placeholder(),
            shown,
            "the placeholder is what the row shows"
        );

        b.press(Key::Escape);
        assert_eq!(title(&outline, chapter), "", "Escape leaves it untitled");

        outline.selection().clear();
        outline.add_recommended_in_binder(None, &rec(CreateType::Chapter, Relation::Child));
        let second = *order_of(&outline, binder)
            .iter()
            .find(|id| **id != chapter)
            .unwrap();
        b.settle();
        b.type_text("The Crossing");
        b.press(Key::Enter);
        assert_eq!(title(&outline, second), "The Crossing");

        outline.add_recommended(None, &rec(CreateType::Chapter, Relation::Child));
        b.settle();
        assert_eq!(
            outline.renaming(),
            None,
            "a chapter created outside the binder must not take the keyboard"
        );
    }

    /// An outside change to the row being renamed (an undo, another view renaming it,
    /// the row trashed) ends the edit and writes nothing: what the field holds is about
    /// a row that no longer reads that way. A reload that leaves the row as it was (the
    /// echo of the very create that started the edit, say) keeps it, with what was typed.
    #[test]
    fn an_outside_change_ends_the_edit_without_a_write() {
        let (outline, binder) = seed();
        let first = scene(&outline, binder, 0);
        let second = scene(&outline, binder, 1);
        let key = key_of(&outline, first);
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        outline.begin_rename(key);
        b.settle();
        b.type_text("Mine");
        outline.reload();
        b.settle();
        assert_eq!(
            outline.renaming(),
            Some(key),
            "a reload that changes nothing keeps it"
        );
        assert_eq!(outline.rename_buffer().get(), "Mine");
        b.field();

        // Renamed elsewhere, then the tree reloads as the store event makes it.
        let probe = SingleBinderItem::new(outline.app_ctx.clone());
        probe.set_id(Some(first));
        probe.set_title("Theirs", None).unwrap();
        outline.reload();
        b.settle();

        assert_eq!(outline.renaming(), None);
        assert_eq!(
            title(&outline, first),
            "Theirs",
            "the stale text was not written"
        );
        assert_eq!(
            title(&outline, second),
            "Item/Scene",
            "nor into another row"
        );
        assert!(
            b.focused_field().is_none(),
            "no field is left holding the keyboard"
        );
        // The keyboard is not left on nothing: the framework hands it from the
        // destroyed field to the nearest focusable above it, the tree.
        assert_eq!(b.tree.focused(), Some(b.tree_id()));

        // The row trashed under the edit.
        outline.begin_rename(key_of(&outline, second));
        b.settle();
        b.type_text("Gone");
        outline.trash_keys(&[key_of(&outline, second)]);
        b.settle();
        assert_eq!(outline.renaming(), None);
        assert_eq!(title(&outline, first), "Theirs");
        assert!(b.focused_field().is_none());
        assert_eq!(b.tree.focused(), Some(b.tree_id()));
    }

    /// A double-click on a row's title renames it in place, as F2 does: the first
    /// click opens the row as a click always has, the second puts the field in the row
    /// with the keyboard in it and the title selected, and does not open it again.
    #[test]
    fn a_double_click_on_the_title_renames_the_row() {
        let (outline, binder) = seed();
        let item = scene(&outline, binder, 0);
        let key = key_of(&outline, item);
        outline.model.expand_ancestors(&key);
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        let at = b.title_at(1);
        b.click_at(at);
        assert_eq!(
            *b.opened.borrow(),
            vec![item],
            "the first click opens the row"
        );
        assert_eq!(outline.renaming(), None, "one click is not a rename");
        b.click_at(b.title_at(1));

        assert_eq!(outline.renaming(), Some(key));
        b.field();
        assert_eq!(
            *b.opened.borrow(),
            vec![item],
            "the second click did not open it again"
        );

        // The title was selected: typing replaces it.
        b.type_text("Harbour");
        b.press(Key::Enter);
        assert_eq!(title(&outline, item), "Harbour");
    }

    /// Two clicks further apart than a double-click are two clicks: the row opens
    /// twice and nothing is renamed.
    #[test]
    fn two_slow_clicks_on_the_title_only_open_the_row() {
        let (outline, binder) = seed();
        let item = scene(&outline, binder, 0);
        outline.model.expand_ancestors(&key_of(&outline, item));
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        b.click_at(b.title_at(1));
        b.tree.advance_time(std::time::Duration::from_secs(1));
        b.click_at(b.title_at(1));

        assert_eq!(outline.renaming(), None);
        assert_eq!(*b.opened.borrow(), vec![item, item]);
    }

    /// A double-click on the rest of the row (its icon) still only opens it: the
    /// rename belongs to the title.
    #[test]
    fn a_double_click_beside_the_title_only_opens_the_row() {
        let (outline, binder) = seed();
        let item = scene(&outline, binder, 0);
        outline.model.expand_ancestors(&key_of(&outline, item));
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        let title = b.tree.bounds(b.titles()[1]);
        // Left of the title, on the icon.
        let icon = teksilo::canvas::Point::new(title.x - 12.0, title.y + title.height / 2.0);
        b.click_at(icon);
        b.click_at(icon);

        assert_eq!(outline.renaming(), None);
        assert_eq!(*b.opened.borrow(), vec![item, item]);
    }

    /// One click on the title and one on the next row's title are not a double-click
    /// on either.
    #[test]
    fn clicks_on_two_rows_are_not_a_double_click() {
        let (outline, binder) = seed();
        let first = scene(&outline, binder, 0);
        let second = scene(&outline, binder, 1);
        outline.model.expand_ancestors(&key_of(&outline, second));
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        b.click_at(b.title_at(1));
        b.click_at(b.title_at(2));

        assert_eq!(outline.renaming(), None);
        assert_eq!(*b.opened.borrow(), vec![first, second]);
    }

    /// A binder's own row has nothing to open, and a double-click on its name renames
    /// it like F2 does.
    #[test]
    fn a_double_click_on_a_binder_name_renames_it() {
        let (outline, binder) = seed();
        let key = binder_key_of(&outline, binder);
        let mut b = Binder::mount(&outline);
        b.focus_tree();

        b.click_at(b.title_at(0));
        b.click_at(b.title_at(0));

        assert_eq!(outline.renaming(), Some(key));
        b.field();
        assert!(b.opened.borrow().is_empty());
    }
}
