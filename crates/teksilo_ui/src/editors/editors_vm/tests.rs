// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

use super::test_support::{
    editors, editors_with, push_tab, seed_doc, test_typography, with_event_context,
};
use super::*;
use crate::tabs;
use frontend::common::entities::{BinderItemRole, BinderItemSubRole};

/// The pane tab and the surface tab differ on exactly one axis, and it is the
/// one that decides which typography bundle and which column width the
/// writer actually sees.
///
/// This is the shape that replaces the defect: the flag is fixed for the
/// lifetime of the tab that reads it, rather than a live signal a mounted
/// pane was supposed to re-read and never did.
#[test]
fn a_surface_tab_is_distraction_free_and_a_pane_tab_never_is() {
    let app_ctx = Rc::new(AppContext::new());
    let save_state = SaveStateViewModel::new(app_ctx.clone(), AppIds::new());
    let vm = editors_with(app_ctx, save_state);
    // The shared fixture gives every bundle the same face; give the
    // distraction-free one its own so the two are distinguishable.
    vm.typography
        .distraction_free
        .font_family
        .set("Distraction Serif".to_string());
    seed_doc(&vm, 1);

    let surface = vm
        .open_surface_tab(
            1,
            vm.show_synopsis(),
            crate::shared::CaretHighlightSettings::off(),
        )
        .expect("the store holds item 1");
    assert_eq!(
        surface.main_typography().font_family.get(),
        "Distraction Serif"
    );
    assert_eq!(surface.main_column_width().get(), 620.0);

    let pane = vm.make_tab(
        vm.docs.peek(1).unwrap(),
        vm.distraction_free.clone(),
        vm.show_synopsis.clone(),
        vm.synopsis_placement.clone(),
        vm.caret_highlight.clone(),
    );
    assert_eq!(pane.main_typography().font_family.get(), "Literata");
    assert_eq!(pane.main_column_width().get(), 700.0);
}

/// The surface's refcount is its own to give back.
///
/// `release_own_open_docs` — the only release that runs on a real window
/// close — walks the two panes' tab lists, so a document the surface holds
/// open is invisible to it. If the surface ever forgets to release, that
/// item is pinned in the store forever and never gets its flush-on-evict.
#[test]
fn a_surface_tab_takes_a_refcount_that_release_gives_back() {
    let app_ctx = Rc::new(AppContext::new());
    let save_state = SaveStateViewModel::new(app_ctx.clone(), AppIds::new());
    let vm = editors_with(app_ctx, save_state);
    seed_doc(&vm, 1);
    let before = vm.docs.refs_for_test(1).expect("seeded");

    let tab = vm
        .open_surface_tab(
            1,
            vm.show_synopsis(),
            crate::shared::CaretHighlightSettings::off(),
        )
        .expect("the store holds item 1");
    assert_eq!(
        vm.docs.refs_for_test(1),
        Some(before + 1),
        "opening a surface tab must take a reference"
    );

    drop(tab);
    vm.release_surface_tab(1, None);
    assert_eq!(
        vm.docs.refs_for_test(1),
        Some(before),
        "releasing must give exactly one reference back, not more or fewer"
    );
}

/// The caption rule itself, at the seam every tab caption goes through.
#[test]
fn a_row_with_no_title_of_its_own_is_captioned_by_its_generated_name() {
    let chapter_3 = || Some("Chapter 3".to_string());
    // A title the writer typed wins over anything derived.
    assert_eq!(
        EditorsViewModel::caption_of("The Storm", chapter_3()).resolve_now(),
        "The Storm"
    );
    // **The bug this fixes.** An untitled chapter is named by its ordinal here, as it
    // already was in the binder, the stream, the corkboard and the exported book.
    assert_eq!(
        EditorsViewModel::caption_of("", chapter_3()).resolve_now(),
        "Chapter 3"
    );
    // Whitespace is not a title — `fallback_label_for` trims too, so treating it as
    // one here would caption the tab " " while every other surface says "Chapter 3".
    assert_eq!(
        EditorsViewModel::caption_of("   ", chapter_3()).resolve_now(),
        "Chapter 3"
    );
    // A note has no name to generate. The tree leaves that row blank; a tab cannot,
    // or there would be nothing left to click.
    assert_eq!(
        EditorsViewModel::caption_of("", None).resolve_now(),
        tr!(untitled()).resolve_now()
    );
}

/// Tab captions over a **real** manuscript: what an untitled chapter's tab is called,
/// and what renames it. Gated off `mocks`, whose every fixture row is titled (and whose
/// item probe answers for ids no test seeded).
#[cfg(not(feature = "mocks"))]
mod captions {
    use super::*;
    use frontend::commands::{binder_commands, binder_item_commands, work_commands};
    use frontend::direct_access::{CreateBinderDto, CreateBinderItemDto, CreateWorkDto};

    /// A numbering manuscript with one binder, and `vm` pointed at it.
    fn seed_work(vm: &EditorsViewModel) -> u64 {
        let work = work_commands::create_orphan_work(
            &vm.app_ctx,
            None,
            &CreateWorkDto {
                statuses: Vec::new(),
                // The two fields naming derives from. Numbering *off* is a real state
                // too — covered by `an_unnumbered_untitled_chapter_says_what_it_is`.
                number_chapters: true,
                dict_language: vec!["en".into()],
                ..Default::default()
            },
        )
        .unwrap();
        vm.ids.work_id.set(Some(work.id));
        binder_commands::create_binder(
            &vm.app_ctx,
            None,
            &CreateBinderDto {
                name: "Manuscript".into(),
                activated: true,
                ..Default::default()
            },
            work.id,
            0,
        )
        .unwrap()
        .id
    }

    /// Append (or, with an explicit `index`, insert) an item into `binder`.
    fn seed_item(
        vm: &EditorsViewModel,
        binder: u64,
        title: &str,
        sub_role: BinderItemSubRole,
        index: i32,
    ) -> u64 {
        binder_item_commands::create_binder_item(
            &vm.app_ctx,
            None,
            &CreateBinderItemDto {
                status: None,
                title: title.into(),
                role: BinderItemRole::Item,
                sub_role,
                activated: true,
                is_exportable: true,
                ..Default::default()
            },
            binder,
            index,
        )
        .unwrap()
        .id
    }

    /// The caption an open tab is showing, resolved.
    ///
    /// `TabInfo` keeps its title field crate-private and exposes no getter, but its
    /// `Debug` renders the *resolved* string — so this reads it back from there rather
    /// than asserting on the helper that produced it, which would pass even if
    /// `open_in` stopped calling that helper at all. Swap this for
    /// `TabInfo::title_text()` if teksilo ever grows one.
    fn caption_of_tab(vm: &EditorsViewModel, side: Side, item_id: u64) -> Option<String> {
        let pane = vm.pane(side);
        let rendered = (0..pane.tabs.len()).find_map(|i| {
            pane.tabs
                .with_item(i, |h| {
                    h.payload
                        .downcast_ref::<ContentTab>()
                        .filter(|t| t.item_id() == item_id)
                        .map(|_| format!("{:?}", h.info))
                })
                .flatten()
        })?;
        let open = rendered.find("resolved: \"")? + "resolved: \"".len();
        let rest = &rendered[open..];
        Some(rest[..rest.find('"')?].to_string())
    }

    /// **The bug.** Opening a chapter the writer never named used to caption its tab
    /// "Untitled" — so a manuscript of unnamed chapters (which is what a new project
    /// is, since numbering stopped writing "Chapter N" into titles) gave a strip of
    /// identical tabs with nothing to tell them apart.
    #[test]
    fn an_untitled_chapter_opens_in_a_tab_named_by_its_number() {
        let vm = editors();
        let binder = seed_work(&vm);
        let first = seed_item(&vm, binder, "", BinderItemSubRole::ChapterScene, -1);
        let second = seed_item(&vm, binder, "", BinderItemSubRole::ChapterScene, -1);

        vm.open_in(Side::Primary, first, "");
        vm.open_in(Side::Primary, second, "");
        assert_eq!(
            caption_of_tab(&vm, Side::Primary, first).as_deref(),
            Some("Chapter 1")
        );
        assert_eq!(
            caption_of_tab(&vm, Side::Primary, second).as_deref(),
            Some("Chapter 2")
        );
    }

    /// A title the writer typed is still the tab's name — the fallback must not
    /// overwrite one.
    #[test]
    fn a_named_chapter_keeps_the_name_its_writer_gave_it() {
        let vm = editors();
        let binder = seed_work(&vm);
        let id = seed_item(
            &vm,
            binder,
            "The Storm",
            BinderItemSubRole::ChapterScene,
            -1,
        );
        vm.open_in(Side::Primary, id, "The Storm");
        assert_eq!(
            caption_of_tab(&vm, Side::Primary, id).as_deref(),
            Some("The Storm")
        );
    }

    /// An untitled scene is named by its place in its chapter: a flat chapter's own text
    /// is scene 1, so the first scene row after it is "Scene 2". The tab menu's header
    /// row says the same.
    #[test]
    fn an_untitled_scene_is_named_by_its_place_in_its_chapter() {
        let vm = editors();
        let binder = seed_work(&vm);
        seed_item(&vm, binder, "", BinderItemSubRole::ChapterScene, -1);
        let id = seed_item(&vm, binder, "", BinderItemSubRole::Scene, -1);
        vm.open_in(Side::Primary, id, "");
        assert_eq!(
            caption_of_tab(&vm, Side::Primary, id).as_deref(),
            Some("Scene 2")
        );
        let tab = vm
            .find_open(Side::Primary, id)
            .expect("the scene's tab is open");
        assert_eq!(
            vm.tab_caption(Side::Primary, tab).as_deref(),
            Some("Scene 2")
        );
    }

    /// A scene in no chapter has no ordinal: its tab reads the bare word, not "Untitled".
    #[test]
    fn an_untitled_scene_outside_a_chapter_reads_scene() {
        let vm = editors();
        let binder = seed_work(&vm);
        let id = seed_item(&vm, binder, "", BinderItemSubRole::Scene, -1);
        vm.open_in(Side::Primary, id, "");
        assert_eq!(
            caption_of_tab(&vm, Side::Primary, id).as_deref(),
            Some("Scene")
        );
    }

    /// A sentence naming a document (the toast after a save that could not include it)
    /// names an untitled scene as its tab does, not "Untitled".
    #[test]
    fn a_document_is_named_in_a_sentence_as_its_tab_names_it() {
        let vm = editors();
        let binder = seed_work(&vm);
        seed_item(&vm, binder, "", BinderItemSubRole::ChapterScene, -1);
        let scene = seed_item(&vm, binder, "", BinderItemSubRole::Scene, -1);
        assert_eq!(vm.caption_text(scene, ""), "Scene 2");
        assert_eq!(vm.caption_text(scene, "Rain"), "Rain");
    }

    /// **Inserting a scene above renames the open tab**, exactly as a chapter does: the
    /// open scene is not touched, only its place in the chapter changes.
    #[test]
    fn inserting_a_scene_above_renames_the_open_scene_tab() {
        let vm = editors();
        let binder = seed_work(&vm);
        seed_item(&vm, binder, "", BinderItemSubRole::ChapterScene, -1);
        let open = seed_item(&vm, binder, "", BinderItemSubRole::Scene, -1);
        vm.open_in(Side::Primary, open, "");
        assert_eq!(
            caption_of_tab(&vm, Side::Primary, open).as_deref(),
            Some("Scene 2")
        );

        // Index 1: right after the chapter, above the open scene.
        seed_item(&vm, binder, "A titled scene", BinderItemSubRole::Scene, 1);
        vm.refresh_captions();
        assert_eq!(
            caption_of_tab(&vm, Side::Primary, open).as_deref(),
            Some("Scene 3"),
            "a titled scene above still takes an ordinal"
        );
    }

    /// With numbering off the row has no ordinal, so its tab says what it *is* —
    /// the same bare structural word the binder shows, not "Untitled".
    #[test]
    fn an_unnumbered_untitled_chapter_says_what_it_is() {
        let vm = editors();
        let binder = seed_work(&vm);
        let work_id = vm.ids.work_id.get().unwrap();
        let mut work = work_commands::get_work(&vm.app_ctx, &work_id)
            .unwrap()
            .unwrap();
        work.number_chapters = false;
        work_commands::update_work(&vm.app_ctx, None, &work.into()).unwrap();

        let id = seed_item(&vm, binder, "", BinderItemSubRole::ChapterScene, -1);
        vm.open_in(Side::Primary, id, "");
        assert_eq!(
            caption_of_tab(&vm, Side::Primary, id).as_deref(),
            Some("Chapter")
        );
    }

    /// **Renumbering renames.** Inserting a chapter above an open untitled one changes
    /// its name without touching the item at all — no rename, no `Updated` for it — so
    /// a caption pushed only on rename would go on saying "Chapter 1" while the binder,
    /// the stream and the book all said 2.
    #[test]
    fn inserting_a_chapter_above_renames_the_open_tab() {
        let vm = editors();
        let binder = seed_work(&vm);
        let open = seed_item(&vm, binder, "", BinderItemSubRole::ChapterScene, -1);
        vm.open_in(Side::Primary, open, "");
        assert_eq!(
            caption_of_tab(&vm, Side::Primary, open).as_deref(),
            Some("Chapter 1")
        );

        seed_item(&vm, binder, "", BinderItemSubRole::ChapterScene, 0);
        vm.refresh_captions();
        assert_eq!(
            caption_of_tab(&vm, Side::Primary, open).as_deref(),
            Some("Chapter 2"),
            "the open tab kept a number the manuscript no longer gives it"
        );
    }

    /// Clearing a chapter's title hands it back to the generated name; the sweep must
    /// therefore *replace* a caption, not merely fill an empty one.
    #[test]
    fn clearing_a_title_hands_the_tab_back_to_its_number() {
        let vm = editors();
        let binder = seed_work(&vm);
        let id = seed_item(
            &vm,
            binder,
            "The Storm",
            BinderItemSubRole::ChapterScene,
            -1,
        );
        vm.open_in(Side::Primary, id, "The Storm");

        let mut it = binder_item_commands::get_binder_item(&vm.app_ctx, &id)
            .unwrap()
            .unwrap();
        it.title = String::new();
        binder_item_commands::update_binder_item(&vm.app_ctx, None, &it.into()).unwrap();
        vm.items_updated(&[id]);

        assert_eq!(
            caption_of_tab(&vm, Side::Primary, id).as_deref(),
            Some("Chapter 1")
        );
    }

    /// The seam's richer view of the focused item, over a **real** manuscript:
    /// `binder_ops::item_dto` reads the store, so the uid and the
    /// `(role, sub_role)` only exist where real rows do. Gated off `mocks` for
    /// the same reason `captions` is.
    #[cfg(not(feature = "mocks"))]
    mod active_context {
        use super::captions::{seed_item, seed_work};
        use super::*;
        use frontend::commands::binder_item_commands;
        use frontend::direct_access::UpdateBinderItemDto;

        /// The dock-facing view must name the focused pane's item, carry its
        /// **durable** uid (an `EntityId` is re-minted by every `load_work`), and
        /// follow focus across a split.
        #[test]
        fn it_reflects_the_focused_panes_item() {
            let vm = editors();
            let binder = seed_work(&vm);
            let first = seed_item(&vm, binder, "One", BinderItemSubRole::Scene, -1);
            let second = seed_item(&vm, binder, "Two", BinderItemSubRole::Note, -1);

            assert_eq!(
                vm.active_context().get(),
                None,
                "nothing open, nothing focused"
            );

            vm.open_in(Side::Primary, first, "One");
            let a = vm.active_context().get().expect("an item is focused");
            assert_eq!(a.id, first);
            assert_eq!(a.sub_role, BinderItemSubRole::Scene);
            assert!(
                !a.uid.is_nil(),
                "a durable uid is the only key an extension may persist"
            );

            vm.set_split(true);
            vm.open_in(Side::Secondary, second, "Two");
            vm.set_focused(Side::Secondary);
            let b = vm.active_context().get().expect("the side pane is focused");
            assert_eq!(b.id, second);
            assert_eq!(b.sub_role, BinderItemSubRole::Note);
            assert_ne!(a.uid, b.uid);

            vm.close_all();
            assert_eq!(
                vm.active_context().get(),
                None,
                "closing every tab unfocuses"
            );
        }

        /// Two answers to one question must not drift: whatever else changes,
        /// the id in the seam's view is the id the app itself calls active.
        #[test]
        fn it_never_disagrees_with_active_item() {
            let vm = editors();
            let binder = seed_work(&vm);
            let one = seed_item(&vm, binder, "One", BinderItemSubRole::Scene, -1);
            let two = seed_item(&vm, binder, "Two", BinderItemSubRole::Scene, -1);
            let agree = |vm: &EditorsViewModel| {
                assert_eq!(
                    vm.active_item().get(),
                    vm.active_context().get().map(|c| c.id),
                    "the two views of `what is focused` disagree"
                );
            };

            agree(&vm);
            vm.open_in(Side::Primary, one, "One");
            agree(&vm);
            vm.set_split(true);
            vm.open_in(Side::Secondary, two, "Two");
            agree(&vm);
            vm.set_focused(Side::Primary);
            agree(&vm);
            vm.close_all();
            agree(&vm);
        }

        /// **The staleness Promote causes.** Retyping an item rewrites its
        /// `sub_role` in place: the id does not move, the pane does not change,
        /// the selection does not change. A `sub_role` cached on focus change
        /// alone would stay wrong until the writer happened to click elsewhere.
        #[test]
        fn retyping_the_focused_item_refreshes_its_sub_role() {
            let vm = editors();
            let binder = seed_work(&vm);
            let id = seed_item(&vm, binder, "One", BinderItemSubRole::Scene, -1);
            vm.open_in(Side::Primary, id, "One");
            assert_eq!(
                vm.active_context().get().map(|c| c.sub_role),
                Some(BinderItemSubRole::Scene)
            );

            binder_item_commands::update_binder_item(
                &vm.app_ctx,
                None,
                &UpdateBinderItemDto {
                    id,
                    sub_role: BinderItemSubRole::Note,
                    ..Default::default()
                },
            )
            .unwrap();
            // What `App`'s `BinderItem::Updated` subscription calls.
            vm.sync_active_item();

            assert_eq!(
                vm.active_context().get().map(|c| c.sub_role),
                Some(BinderItemSubRole::Note),
                "a Promote left the seam reporting the item's old type"
            );
        }
    }

    /// The per-item **roster** ([`crate::shared::ItemViewStates`]) seeding a
    /// freshly opened tab, and the writer's own close writing back into it.
    /// Gated off `mocks` for the same reason `captions` is: `uid_of` reads a
    /// real `BinderItem` through `binder_ops::item_dto`, which answers for no
    /// id a mock fixture did not seed.
    #[cfg(not(feature = "mocks"))]
    mod item_memory {
        use super::*;

        /// **The whole point of the roster.** `open_in`'s fresh-open branch must
        /// seed the new tab from whatever the project remembered for this item's
        /// durable uid, otherwise closing a tab and reopening it (or restarting
        /// the app) would always come back to the top of the document.
        #[test]
        fn open_in_seeds_a_freshly_opened_tab_from_the_per_item_roster() {
            let vm = editors();
            let binder = seed_work(&vm);
            let id = seed_item(&vm, binder, "One", BinderItemSubRole::Scene, -1);
            let uid = vm.uid_of(id).expect("a real item has a durable uid");

            let states = crate::shared::ItemViewStates::new();
            states.record(TabViewState {
                uid,
                caret: 77,
                scroll: 12.0,
                ..Default::default()
            });
            vm.set_item_view_states(states);

            vm.open_in(Side::Primary, id, "One");

            let captured = vm
                .with_tab(Side::Primary, id, |t| t.capture_view_state())
                .expect("just opened");
            assert_eq!(
                captured,
                crate::shared::ViewState {
                    caret: 77,
                    scroll: 12.0
                },
                "a freshly opened tab must start from the roster's remembered position"
            );

            let ports = vm
                .with_tab(Side::Primary, id, |t| t.view_state_ports())
                .unwrap();
            assert!(
                ports.take_reveal(),
                "a position that came from memory must arm the reveal one-shot, since a \
                 remembered scroll offset can have gone stale since it was recorded"
            );
        }

        /// The other half of the same seam: a tab opened with nothing remembered
        /// (a project that has never recorded anything, or an item visited for
        /// the first time) must not arm the reveal, there is no stale position
        /// to correct, and arming it anyway would be indistinguishable from a
        /// real restore to a writer who never asked for one.
        #[test]
        fn open_in_does_not_arm_the_reveal_when_nothing_was_remembered() {
            let vm = editors();
            let binder = seed_work(&vm);
            let id = seed_item(&vm, binder, "Two", BinderItemSubRole::Scene, -1);
            vm.set_item_view_states(crate::shared::ItemViewStates::new());

            vm.open_in(Side::Primary, id, "Two");

            let ports = vm
                .with_tab(Side::Primary, id, |t| t.view_state_ports())
                .expect("just opened");
            assert!(
                !ports.wants_after_mount(),
                "nothing was remembered for this item, so nothing should be armed"
            );
        }

        /// The writer's own close ([`EditorsViewModel::close_in`], which always
        /// flushes) must write the tab's live position into the roster, so
        /// reopening the same item comes back to it.
        #[test]
        fn closing_the_writers_way_records_the_position() {
            let vm = editors();
            let binder = seed_work(&vm);
            let states = crate::shared::ItemViewStates::new();
            vm.set_item_view_states(states.clone());

            let id = seed_item(&vm, binder, "One", BinderItemSubRole::Scene, -1);
            vm.open_in(Side::Primary, id, "One");
            vm.apply_view_state(
                id,
                crate::shared::ViewState {
                    caret: 55,
                    scroll: 9.0,
                },
            );
            let tab_id = vm.find_open(Side::Primary, id).expect("just opened above");
            vm.close_in(Side::Primary, tab_id);

            vm.open_in(Side::Primary, id, "One");
            let captured = vm
                .with_tab(Side::Primary, id, |t| t.capture_view_state())
                .expect("reopened");
            assert_eq!(
                captured,
                crate::shared::ViewState {
                    caret: 55,
                    scroll: 9.0
                },
                "the writer's own close must remember where they left off"
            );
        }

        /// **Collapsing the split is a close too.** `set_split(false)` tears the side
        /// pane down through `drain_pane`, a separate path from `close_tab`: it
        /// clears the tab list and releases the documents without ever going through
        /// the per-tab close. Recording only in `close_tab` therefore left one whole
        /// gesture silently losing the position, and not an obscure one. The side
        /// pane's own tab bar carries a "close split view" button, so a writer who
        /// opens a scene to the side, works in it, and collapses the split rather
        /// than closing the tab first got nothing written down at all. Capture cannot
        /// rescue it either: by the time it runs, `tab_item_ids(Secondary)` is empty.
        #[test]
        fn collapsing_the_split_records_the_side_tabs_position() {
            let vm = editors();
            let binder = seed_work(&vm);
            let states = crate::shared::ItemViewStates::new();
            vm.set_item_view_states(states.clone());

            let id = seed_item(&vm, binder, "Aside", BinderItemSubRole::Scene, -1);
            vm.set_split(true);
            vm.open_in(Side::Secondary, id, "Aside");
            vm.apply_view_state(
                id,
                crate::shared::ViewState {
                    caret: 42,
                    scroll: 7.0,
                },
            );

            vm.set_split(false);

            let uid = vm.uid_of(id).expect("a seeded item has a uid");
            let remembered = states
                .get(uid)
                .expect("collapsing the split must record the side pane's position");
            assert_eq!(
                (remembered.caret, remembered.scroll),
                (42, 7.0),
                "the position recorded on collapse must be the one the writer left"
            );
        }

        /// **The other direction must stay silent.** A hard removal (Delete
        /// Forever / Empty Trash of an item that was open) reaches the same
        /// `close_tab` through [`EditorsViewModel::items_removed`], but with
        /// `flush: false`, and recording a position is gated on that same flag.
        /// The item still resolves a real uid here (nothing is actually deleted
        /// from the backend), which is what makes this a test of the `flush`
        /// guard itself, not merely of `uid_of` returning `None` for a vanished
        /// entity.
        #[test]
        fn hard_removing_an_item_never_records_its_position() {
            let vm = editors();
            let binder = seed_work(&vm);
            let states = crate::shared::ItemViewStates::new();
            vm.set_item_view_states(states.clone());

            let id = seed_item(&vm, binder, "Two", BinderItemSubRole::Scene, -1);
            let uid = vm.uid_of(id).expect("a real item has a durable uid");
            vm.open_in(Side::Primary, id, "Two");
            vm.apply_view_state(
                id,
                crate::shared::ViewState {
                    caret: 30,
                    scroll: 4.0,
                },
            );

            vm.items_removed(&[id]);

            assert!(
                states.get(uid).is_none(),
                "a hard-removed item's position must never be written down"
            );
        }

        /// Fold one item's synopsis above the text and its column beside the text,
        /// as the writer would.
        fn fold_both(vm: &EditorsViewModel, id: u64) {
            vm.with_tab(Side::Primary, id, |t| {
                t.synopsis_expanded.set(false);
                t.side_splitter
                    .set_collapsed(crate::tabs::shared::editor::SYNOPSIS_PANE, true);
            })
            .expect("open");
        }

        /// Both folds as the reopened tab holds them: `(above folded, beside folded)`.
        fn folds_on_screen(vm: &EditorsViewModel, id: u64) -> (bool, bool) {
            vm.with_tab(Side::Primary, id, |t| {
                (
                    !t.synopsis_expanded.get(),
                    t.side_splitter
                        .is_collapsed(crate::tabs::shared::editor::SYNOPSIS_PANE),
                )
            })
            .expect("open")
        }

        /// **Each item keeps its own fold.** Folding one scene's synopsis, above the
        /// text and beside it, and closing it must bring it back folded, while a
        /// second scene the writer never folded opens unfolded.
        #[test]
        fn each_item_reopens_with_the_synopsis_folds_the_writer_left() {
            let vm = editors();
            let binder = seed_work(&vm);
            let states = crate::shared::ItemViewStates::new();
            vm.set_item_view_states(states.clone());

            let folded = seed_item(&vm, binder, "Folded", BinderItemSubRole::Scene, -1);
            let other = seed_item(&vm, binder, "Other", BinderItemSubRole::Scene, -1);
            vm.open_in(Side::Primary, folded, "Folded");
            fold_both(&vm, folded);
            let tab_id = vm.find_open(Side::Primary, folded).expect("just opened");
            vm.close_in(Side::Primary, tab_id);

            let uid = vm.uid_of(folded).expect("a real item has a durable uid");
            let remembered = states.get(uid).expect("the close records the item");
            assert_eq!(
                (remembered.synopsis_folded, remembered.side_synopsis_folded),
                (Some(true), Some(true)),
                "the close must write both folds down"
            );

            vm.open_in(Side::Primary, folded, "Folded");
            assert_eq!(
                folds_on_screen(&vm, folded),
                (true, true),
                "a reopened item must come back folded the way the writer left it"
            );

            vm.open_in(Side::Primary, other, "Other");
            assert_eq!(
                folds_on_screen(&vm, other),
                (false, false),
                "another item's fold is its own, and this one was never folded"
            );
        }

        /// An item the writer never folded records **no** fold, so it keeps
        /// following Settings ▸ "Start with the synopsis folded" when that changes.
        /// Recording the state it merely opened in would freeze it at the old setting.
        #[test]
        fn an_untouched_item_keeps_following_the_folded_by_default_setting() {
            let vm = editors();
            let binder = seed_work(&vm);
            let states = crate::shared::ItemViewStates::new();
            vm.set_item_view_states(states.clone());
            vm.page_fields.synopsis_folded.set(true);

            let id = seed_item(&vm, binder, "Plain", BinderItemSubRole::Scene, -1);
            vm.open_in(Side::Primary, id, "Plain");
            assert!(
                folds_on_screen(&vm, id).0,
                "the setting folds the synopsis above the text of a fresh item"
            );
            let tab_id = vm.find_open(Side::Primary, id).expect("just opened");
            vm.close_in(Side::Primary, tab_id);

            let uid = vm.uid_of(id).expect("a real item has a durable uid");
            assert_eq!(
                states.get(uid).map(|s| s.synopsis_folded),
                Some(None),
                "opening under the setting is not a fold the writer chose"
            );

            vm.page_fields.synopsis_folded.set(false);
            vm.open_in(Side::Primary, id, "Plain");
            assert!(
                !folds_on_screen(&vm, id).0,
                "with the setting off, the untouched item opens unfolded"
            );
        }

        /// A writer who unfolds one item under a "start folded" setting keeps it
        /// unfolded: the item's own choice wins over the default.
        #[test]
        fn an_item_unfolded_by_the_writer_stays_unfolded_under_the_setting() {
            let vm = editors();
            let binder = seed_work(&vm);
            vm.set_item_view_states(crate::shared::ItemViewStates::new());
            vm.page_fields.synopsis_folded.set(true);

            let id = seed_item(&vm, binder, "Open", BinderItemSubRole::Scene, -1);
            vm.open_in(Side::Primary, id, "Open");
            vm.with_tab(Side::Primary, id, |t| t.synopsis_expanded.set(true))
                .expect("open");
            let tab_id = vm.find_open(Side::Primary, id).expect("just opened");
            vm.close_in(Side::Primary, tab_id);

            vm.open_in(Side::Primary, id, "Open");
            assert!(
                !folds_on_screen(&vm, id).0,
                "the item's own unfold must win over the folded-by-default setting"
            );
        }

        /// A Promote rebuilds the item's tab from scratch. The folds must survive it,
        /// or the fresh tab's close would record "never folded" over the item's memory.
        #[test]
        fn a_promote_keeps_the_synopsis_folds_the_writer_chose() {
            let vm = editors();
            let binder = seed_work(&vm);
            let states = crate::shared::ItemViewStates::new();
            vm.set_item_view_states(states.clone());

            let id = seed_item(&vm, binder, "Promoted", BinderItemSubRole::Scene, -1);
            vm.open_in(Side::Primary, id, "Promoted");
            fold_both(&vm, id);

            frontend::commands::binder_item_commands::update_binder_item(
                &vm.app_ctx,
                None,
                &frontend::direct_access::UpdateBinderItemDto {
                    id,
                    sub_role: BinderItemSubRole::ChapterScene,
                    ..Default::default()
                },
            )
            .unwrap();
            vm.items_updated(&[id]);
            assert_eq!(
                vm.with_tab(Side::Primary, id, |t| t.sub_role().clone()),
                Some(BinderItemSubRole::ChapterScene),
                "the tab was rebuilt as the new type"
            );

            let tab_id = vm.find_open(Side::Primary, id).expect("still open");
            vm.close_in(Side::Primary, tab_id);
            let uid = vm.uid_of(id).expect("a real item has a durable uid");
            let remembered = states.get(uid).expect("recorded on close");
            assert_eq!(
                (remembered.synopsis_folded, remembered.side_synopsis_folded),
                (Some(true), Some(true)),
                "the rebuilt tab must carry the folds it replaced"
            );
        }

        /// A search hit landing in a folded synopsis unfolds it to show the match, but
        /// that is the app's doing, not the writer's: the item is still remembered as
        /// folded.
        #[test]
        fn a_search_hit_unfolds_the_synopsis_without_changing_what_is_remembered() {
            let vm = editors();
            let binder = seed_work(&vm);
            let states = crate::shared::ItemViewStates::new();
            vm.set_item_view_states(states.clone());

            let id = seed_item(&vm, binder, "Hit", BinderItemSubRole::Scene, -1);
            vm.open_in(Side::Primary, id, "Hit");
            fold_both(&vm, id);
            vm.with_tab(Side::Primary, id, |t| t.reveal_synopsis())
                .expect("open");
            assert_eq!(
                folds_on_screen(&vm, id),
                (false, false),
                "the match must be visible"
            );

            let tab_id = vm.find_open(Side::Primary, id).expect("just opened");
            vm.close_in(Side::Primary, tab_id);
            let uid = vm.uid_of(id).expect("a real item has a durable uid");
            let remembered = states.get(uid).expect("recorded on close");
            assert_eq!(
                (remembered.synopsis_folded, remembered.side_synopsis_folded),
                (Some(true), Some(true)),
                "the search's unfold must not overwrite the writer's fold"
            );
        }
    }
}

/// [`EditorsViewModel::release_own_open_docs`] is the on_removed-driven
/// teardown's release step: it must release exactly the items *this*
/// window's own tabs (both panes) held open, and never touch what a
/// sibling window sharing the same `OpenDocsStore` (Phase 3's
/// `AttachExisting`) has open — the whole reason it exists instead of
/// `close_all`'s `docs.clear()`.
#[test]
fn release_own_open_docs_releases_only_this_windows_items_never_a_siblings() {
    use crate::models::OpenDoc;
    use frontend::common::entities::{BinderItemRole, BinderItemSubRole};

    let app_ctx = Rc::new(AppContext::new());
    let save_state = SaveStateViewModel::new(app_ctx.clone(), AppIds::new());
    // One shared `OpenDocsStore` (Tier 2) — as it would be for two windows
    // onto the same Work.
    let docs = OpenDocsStore::new(app_ctx.clone());
    let ids_a = AppIds::new();
    let index_a = crate::mentions::MentionIndex::new(app_ctx.clone(), ids_a.clone());
    let tree_expansion_a = crate::settings::TreeExpansionViewModel::new(
        app_ctx.clone(),
        ids_a.clone(),
        crate::models::TreeExpansionService::in_memory_default(),
    );
    let window_a = EditorsViewModel::new(
        app_ctx.clone(),
        Signal::new(700.0),
        Signal::new(true),
        Signal::new(crate::shared::SynopsisPlacement::default()),
        Signal::new(crate::SYNOPSIS_SIDE_WIDTH_DEFAULT),
        crate::settings::PageFieldsDisplay::detached(),
        test_typography(),
        crate::shared::TypewriterSettings::off(),
        crate::shared::CaretHighlightSettings::off(),
        crate::shared::CaretDimSettings::off(),
        Signal::new(crate::stream::StreamIndent::default()),
        crate::settings::EditorViewMemory::detached(),
        crate::settings::CorkboardDefaults::detached(),
        ids_a.clone(),
        docs.clone(),
        Signal::new(false),
        save_state.clone(),
        Signal::new(false),
        tree_expansion_a,
        Signal::new(false),
        Signal::new(620.0),
        crate::go::GoAvailability::new(),
        crate::format::FormatViewModel::detached(),
        crate::writing_session::WritingGamesViewModel::detached(),
        Signal::new(GoalUnit::default()),
        crate::tags::TagsViewModel::detached(app_ctx.clone(), ids_a.clone()),
        crate::statuses::StatusesViewModel::new(app_ctx.clone(), ids_a.clone()),
        index_a,
        Signal::new(crate::shared::TabLimit::default()),
    );
    let ids_b = AppIds::new();
    let index_b = crate::mentions::MentionIndex::new(app_ctx.clone(), ids_b.clone());
    let tree_expansion_b = crate::settings::TreeExpansionViewModel::new(
        app_ctx.clone(),
        ids_b.clone(),
        crate::models::TreeExpansionService::in_memory_default(),
    );
    let window_b = EditorsViewModel::new(
        app_ctx.clone(),
        Signal::new(700.0),
        Signal::new(true),
        Signal::new(crate::shared::SynopsisPlacement::default()),
        Signal::new(crate::SYNOPSIS_SIDE_WIDTH_DEFAULT),
        crate::settings::PageFieldsDisplay::detached(),
        test_typography(),
        crate::shared::TypewriterSettings::off(),
        crate::shared::CaretHighlightSettings::off(),
        crate::shared::CaretDimSettings::off(),
        Signal::new(crate::stream::StreamIndent::default()),
        crate::settings::EditorViewMemory::detached(),
        crate::settings::CorkboardDefaults::detached(),
        ids_b.clone(),
        docs.clone(),
        Signal::new(false),
        save_state,
        Signal::new(false),
        tree_expansion_b,
        Signal::new(false),
        Signal::new(620.0),
        crate::go::GoAvailability::new(),
        crate::format::FormatViewModel::detached(),
        crate::writing_session::WritingGamesViewModel::detached(),
        Signal::new(GoalUnit::default()),
        crate::tags::TagsViewModel::detached(app_ctx.clone(), ids_b.clone()),
        crate::statuses::StatusesViewModel::new(app_ctx.clone(), ids_b.clone()),
        index_b,
        Signal::new(crate::shared::TabLimit::default()),
    );

    // Window A has item 1 in its primary pane and item 2 in its side pane;
    // window B (a sibling on the same Work) has item 3.
    push_tab(&window_a, Side::Primary, 1);
    push_tab(&window_a, Side::Secondary, 2);
    push_tab(&window_b, Side::Primary, 3);
    for id in [1u64, 2, 3] {
        docs.insert_for_test(Rc::new(OpenDoc::build(
            &app_ctx,
            id,
            &BinderItemRole::Item,
            &BinderItemSubRole::Scene,
            &[],
            docs.edited_any(),
            std::path::Path::new(""),
        )));
    }

    window_a.release_own_open_docs(None);

    assert!(
        docs.refs_for_test(1).is_none(),
        "window A's own primary-pane item must be released"
    );
    assert!(
        docs.refs_for_test(2).is_none(),
        "window A's own side-pane item must be released"
    );
    assert_eq!(
        docs.refs_for_test(3),
        Some(1),
        "window B's item must be untouched"
    );
}

#[test]
fn open_or_focus_dedupes_within_the_primary_pane() {
    let vm = editors();
    let id = push_tab(&vm, Side::Primary, 42);
    assert_eq!(vm.tabs(Side::Primary).len(), 1);
    vm.open_or_focus(42, "Scene"); // already open → focuses, no backend hit
    assert_eq!(vm.tabs(Side::Primary).len(), 1);
    assert_eq!(vm.selected(Side::Primary).get(), Some(id));
}

/// **The writer asked to go here.** `activate` on a tab that is already open but
/// whose pane was never mounted (no live `EditorHandle` published through
/// `ViewStatePorts`) must park a focus request rather than silently doing
/// nothing, `focus_main_editor`'s whole reason for parking instead of just
/// giving up. Without it, a click in the outline on an item sitting in a pane
/// that has not built yet would open/raise the tab and leave the keyboard
/// wherever it already was.
#[test]
fn activate_parks_a_focus_request_when_the_pane_has_never_been_built() {
    let vm = editors();
    push_tab(&vm, Side::Primary, 42);
    let ports = vm
        .with_tab(Side::Primary, 42, |t| t.view_state_ports())
        .expect("the pushed tab is open");
    assert!(
        !ports.wants_after_mount(),
        "a freshly pushed tab starts with no request armed"
    );

    let vm2 = vm.clone();
    with_event_context(move |ctx| vm2.activate(42, "Scene", ctx));

    assert!(
        ports.take_focus(),
        "activate must park a focus request when no live editor handle exists yet"
    );
    assert!(
        !ports.take_reveal(),
        "an already-open tab is not seeded from memory, so nothing should ask to be revealed"
    );
}

/// Raising a tab can park the page that held the keyboard, and the new one may have no text
/// to take it: `activate` says so for `SideFocusKeeper`. The window is short, so a focus lost
/// long after has nothing to do with it.
#[test]
fn activate_expects_the_keyboard_may_lose_its_home() {
    let vm = editors();
    push_tab(&vm, Side::Primary, 42);
    assert!(!vm.focus_loss_expected(std::time::Instant::now()));

    let vm2 = vm.clone();
    with_event_context(move |ctx| vm2.activate(42, "Scene", ctx));

    let now = std::time::Instant::now();
    assert!(vm.focus_loss_expected(now));
    assert!(!vm.focus_loss_expected(now + std::time::Duration::from_secs(60)));
}

/// `activate` must not duplicate a tab already open in the pane, the same
/// dedupe [`open_or_focus_dedupes_within_the_primary_pane`] proves for
/// `open_or_focus`, and the focus half must still run against that *existing*
/// tab, not only against a freshly opened one.
#[test]
fn activate_dedupes_an_already_open_tab_and_still_asks_for_focus() {
    let vm = editors();
    let id = push_tab(&vm, Side::Primary, 42);
    assert_eq!(vm.tabs(Side::Primary).len(), 1);
    let ports = vm
        .with_tab(Side::Primary, 42, |t| t.view_state_ports())
        .unwrap();

    let vm2 = vm.clone();
    with_event_context(move |ctx| vm2.activate(42, "Scene", ctx));

    assert_eq!(
        vm.tabs(Side::Primary).len(),
        1,
        "activate must raise the existing tab, not open a second one"
    );
    assert_eq!(vm.selected(Side::Primary).get(), Some(id));
    assert!(
        ports.take_focus(),
        "the focus half must ride along even on the dedupe path"
    );
}

/// The segment signal of the open tab for `item_id` in `side`, if any.
#[cfg(feature = "mocks")]
fn tab_segment(
    vm: &EditorsViewModel,
    side: Side,
    item_id: u64,
) -> Option<Signal<Option<teksilo::widgets::SegmentId>>> {
    let pane = vm.pane(side);
    (0..pane.tabs.len()).find_map(|i| {
        pane.tabs
            .with_item(i, |h| {
                h.payload
                    .downcast_ref::<ContentTab>()
                    .filter(|t| t.item_id() == item_id)
                    .map(|t| t.segment.clone())
            })
            .flatten()
    })
}

/// Editing one item's scalar (a word-count goal, a rename) fires `BinderItem::Updated`
/// → `items_updated` → `retype`. `retype` must rebuild **only the updated item's own
/// tab, and only if that item's type actually changed** — never a tab merely because
/// some *other* open tab has a different type. This regressions the "set a Book's goal
/// and the Pace segment jumps back to Book" bug: with a differently-typed tab (a Scene)
/// also open, the goal edit rebuilt the Book's tab (fresh `ContentTab`, segment → 0).
#[cfg(feature = "mocks")]
#[test]
fn updating_an_item_does_not_rebuild_a_differently_typed_open_tab() {
    let vm = editors();
    vm.open_or_focus(101, "Book One"); // Folder/Book (mock fixture)
    vm.open_or_focus(103, "Scene at dawn"); // Item/Scene — a *different* type
    // Put the Book tab on the Pace segment — addressed by id, so this stays correct
    // however many segments precede it.
    let pace = Some(crate::tabs::shared::segments::segment_id(
        crate::tabs::shared::segments::SEG_PACE,
    ));
    tab_segment(&vm, Side::Primary, 101)
        .expect("book tab open")
        .set(pace);
    // Editing the Book's word-count goal fires `BinderItem::Updated` for the Book.
    vm.items_updated(&[101]);
    // The Book's tab must be the SAME one (its type did not change), so its segment
    // must still be Pace — not reset to 0 by a spurious rebuild.
    assert_eq!(
        tab_segment(&vm, Side::Primary, 101).map(|s| s.get()),
        Some(pace),
        "editing the Book's goal rebuilt its tab (segment reset) because another \
             differently-typed tab was open"
    );
}

#[test]
fn set_split_toggles_visibility_and_focus() {
    let vm = editors();
    assert!(!vm.split_active().get());
    vm.set_split(true);
    assert!(vm.split_active().get());
    assert!(vm.splitter().is_pane_visible(1));
    // Collapsing with a side tab open closes it and hides the pane.
    push_tab(&vm, Side::Secondary, 7);
    assert_eq!(vm.tabs(Side::Secondary).len(), 1);
    vm.set_split(false);
    assert!(!vm.split_active().get());
    assert!(!vm.splitter().is_pane_visible(1));
    assert_eq!(vm.tabs(Side::Secondary).len(), 0);
}

#[test]
fn set_focused_switches_active_item_between_panes() {
    let vm = editors();
    vm.set_split(true);
    let p = push_tab(&vm, Side::Primary, 42);
    vm.pane(Side::Primary).selected.set(Some(p));
    let s = push_tab(&vm, Side::Secondary, 7);
    vm.pane(Side::Secondary).selected.set(Some(s));

    // Focusing a pane (e.g. clicking into its editor) makes its selected item
    // the active "inspected" item — the split-view Inspector focus fix. In the
    // app, `focus_within` on each pane drives `set_focused`.
    vm.set_focused(Side::Primary);
    assert_eq!(vm.active_item().get(), Some(42));
    vm.set_focused(Side::Secondary);
    assert_eq!(vm.active_item().get(), Some(7));
    vm.set_focused(Side::Primary);
    assert_eq!(vm.active_item().get(), Some(42));
}

/// Trashing a row puts it away, and the tab has to go with it. The app used
/// to leave the tab open and merely turn it read-only behind a banner, which
/// left the writer looking at a document they had just deleted.
#[test]
fn trashing_an_item_closes_every_tab_showing_it() {
    let vm = editors();
    vm.set_split(true);
    push_tab(&vm, Side::Primary, 42);
    push_tab(&vm, Side::Secondary, 42);
    // A tab for something else, to prove this is aimed and not a sweep.
    push_tab(&vm, Side::Primary, 43);

    vm.close_trashed_tabs(42);

    assert!(
        vm.find_open(Side::Primary, 42).is_none(),
        "the trashed row is still open in the primary pane",
    );
    assert!(
        vm.find_open(Side::Secondary, 42).is_none(),
        "both panes have to let go, not just the focused one",
    );
    assert!(
        vm.find_open(Side::Primary, 43).is_some(),
        "trashing one row must not close its neighbour's tab",
    );
}

/// An item with no tab open is the ordinary case — trashing from the binder
/// without having opened it — and must not disturb anything.
#[test]
fn trashing_something_that_was_never_open_changes_nothing() {
    let vm = editors();
    push_tab(&vm, Side::Primary, 7);
    vm.close_trashed_tabs(99);
    assert_eq!(vm.tabs(Side::Primary).len(), 1);
}

#[test]
fn closing_last_side_tab_auto_collapses() {
    let vm = editors();
    vm.set_split(true);
    let id = push_tab(&vm, Side::Secondary, 9);
    vm.close_in(Side::Secondary, id);
    assert_eq!(vm.tabs(Side::Secondary).len(), 0);
    assert!(
        !vm.split_active().get(),
        "emptying the side pane collapses the split"
    );
}

#[test]
fn transfer_out_of_last_side_tab_collapses_the_split() {
    let vm = editors();
    vm.set_split(true);
    let id = push_tab(&vm, Side::Secondary, 3);
    // Simulate the framework's on_transfer_out (the tab dragged to the other
    // pane): it must empty the side pane AND collapse the split, like a close.
    vm.transfer_out(Side::Secondary, id);
    assert_eq!(vm.tabs(Side::Secondary).len(), 0);
    assert!(
        !vm.split_active().get(),
        "dragging out the last side tab collapses the split"
    );
}

#[test]
fn receive_tab_dedupes_against_the_target_pane() {
    let vm = editors();
    // The same item is open in both panes (two tabs, one item).
    push_tab(&vm, Side::Primary, 5);
    let existing = push_tab(&vm, Side::Secondary, 5);
    // Migrating the primary's tab into the side pane (which already has it)
    // must not create a duplicate; it focuses the existing side tab.
    let migrating = TabHandle::dynamic(
        TabId::fresh(),
        "editor",
        TabInfo::new().closable(true),
        tabs::tab_for(
            &vm.app_ctx,
            5,
            &BinderItemRole::Item,
            &BinderItemSubRole::Scene,
            &[],
            vm.column_width.clone(),
            vm.show_synopsis.clone(),
            vm.typography.clone(),
            vm.view_memory.clone(),
            &vm.ids,
        ),
    );
    vm.receive_tab(Side::Secondary, migrating);
    assert_eq!(
        vm.tabs(Side::Secondary).len(),
        1,
        "no duplicate in the side pane"
    );
    assert_eq!(vm.selected(Side::Secondary).get(), Some(existing));
}

#[test]
fn snapshot_helpers_report_order_selection_and_focus() {
    let vm = editors();
    // Primary: three tabs in order; select the middle one.
    let a = push_tab(&vm, Side::Primary, 10);
    let _b = push_tab(&vm, Side::Primary, 20);
    let _c = push_tab(&vm, Side::Primary, 30);
    vm.pane(Side::Primary).selected.set(Some(a));
    assert_eq!(
        vm.tab_item_ids(Side::Primary),
        vec![10, 20, 30],
        "tab order"
    );
    assert_eq!(
        vm.selected_item(Side::Primary),
        Some(10),
        "selected tab's item"
    );

    // Secondary pane + focus tracking.
    vm.set_split(true);
    let s = push_tab(&vm, Side::Secondary, 99);
    vm.pane(Side::Secondary).selected.set(Some(s));
    assert_eq!(vm.tab_item_ids(Side::Secondary), vec![99]);
    assert_eq!(vm.selected_item(Side::Secondary), Some(99));

    vm.set_focused(Side::Secondary);
    assert_eq!(vm.focused_side(), Side::Secondary);
    vm.set_focused(Side::Primary);
    assert_eq!(vm.focused_side(), Side::Primary);
}

#[test]
fn select_item_reselects_the_tab_for_an_item() {
    // The restore step: after re-opening a pane's tabs, re-mark the one that was
    // selected — by item id, since the `TabId`s are freshly minted on restore.
    let vm = editors();
    let first = push_tab(&vm, Side::Primary, 10);
    let _second = push_tab(&vm, Side::Primary, 20);
    // Currently the first is selected; ask to select item 20's tab.
    vm.pane(Side::Primary).selected.set(Some(first));
    vm.select_item(Side::Primary, 20);
    assert_eq!(vm.selected_item(Side::Primary), Some(20));
    // An item with no open tab is a no-op (selection unchanged).
    vm.select_item(Side::Primary, 12345);
    assert_eq!(vm.selected_item(Side::Primary), Some(20));
}

/// A Scene tab has no segmented bar at all, nothing ever writes its
/// `segment_shown` sink, so `segment_of` must answer the empty string, not
/// `None`. `None` means "no tab open here"; reporting it for an open tab of a
/// segment-less type would be indistinguishable from the item never having been
/// opened, and the workspace capture would have no way to tell "nothing to
/// remember" from "not open".
#[test]
fn segment_of_is_the_empty_string_for_a_tab_with_no_segmented_bar() {
    let vm = editors();
    push_tab(&vm, Side::Primary, 5);
    assert_eq!(vm.segment_of(5), Some(String::new()));
    // And the ordinary "never opened" case still answers `None`.
    assert_eq!(vm.segment_of(999), None);
}

/// [`EditorsViewModel::seed_segment`] is the workspace-restore door for a
/// **not-yet-built** tab: it must land on the very `ContentTab` the pane just
/// took ownership of, so `RememberSegment::wrap` can consume it the one time
/// that tab's segmented bar actually builds.
#[test]
fn seed_segment_on_a_not_yet_built_tab_is_picked_up_by_the_tab() {
    let vm = editors();
    push_tab(&vm, Side::Primary, 5);
    vm.seed_segment(Side::Primary, 5, "pace");
    let seeded = vm
        .with_tab(Side::Primary, 5, |t| t.take_segment_seed())
        .expect("the tab is open");
    assert_eq!(seeded.as_deref(), Some("pace"));
    // A one-shot: the seed is gone once taken, just as `RememberSegment` leaves it.
    let taken_again = vm
        .with_tab(Side::Primary, 5, |t| t.take_segment_seed())
        .expect("the tab is still open");
    assert_eq!(taken_again, None);
}

/// **Split panes keep independent positions.** The same item open in both
/// panes is two `ContentTab`s (two carets on what may even be two different
/// documents), so writing a position into one must never leak into the
/// other's, and [`EditorsViewModel::view_state_of`] must keep preferring
/// whichever side is *focused*, not simply the first side it happens to scan.
/// This is the behaviour `seed_from_memory`/`remember_position` build on; a
/// regression here would silently cross the writer's two carets.
#[test]
fn split_panes_keep_independent_positions_and_view_state_of_prefers_the_focused_side() {
    let vm = editors();
    vm.set_split(true);
    push_tab(&vm, Side::Primary, 5);
    push_tab(&vm, Side::Secondary, 5);

    vm.with_tab(Side::Primary, 5, |t| {
        t.apply_view_state(crate::shared::ViewState {
            caret: 10,
            scroll: 1.0,
        })
    });
    vm.with_tab(Side::Secondary, 5, |t| {
        t.apply_view_state(crate::shared::ViewState {
            caret: 20,
            scroll: 2.0,
        })
    });

    vm.set_focused(Side::Primary);
    assert_eq!(
        vm.view_state_of(5),
        Some(crate::shared::ViewState {
            caret: 10,
            scroll: 1.0
        }),
        "the focused pane's own position must win"
    );

    vm.set_focused(Side::Secondary);
    assert_eq!(
        vm.view_state_of(5),
        Some(crate::shared::ViewState {
            caret: 20,
            scroll: 2.0
        }),
        "switching focus must read the OTHER pane's independent position, not a \
             position the first write clobbered"
    );

    // Neither write disturbed the other pane's own value, checked directly,
    // not only through the "focused wins" lens above.
    assert_eq!(
        vm.with_tab(Side::Primary, 5, |t| t.capture_view_state()),
        Some(crate::shared::ViewState {
            caret: 10,
            scroll: 1.0
        })
    );
    assert_eq!(
        vm.with_tab(Side::Secondary, 5, |t| t.capture_view_state()),
        Some(crate::shared::ViewState {
            caret: 20,
            scroll: 2.0
        })
    );
}

#[test]
fn close_all_empties_both_panes_and_resets_split() {
    let vm = editors();
    push_tab(&vm, Side::Primary, 1);
    vm.set_split(true);
    push_tab(&vm, Side::Secondary, 2);
    vm.close_all();
    assert_eq!(vm.tabs(Side::Primary).len(), 0);
    assert_eq!(vm.tabs(Side::Secondary).len(), 0);
    assert!(!vm.split_active().get());
    assert_eq!(vm.active_item().get(), None);
}

// ── Shared save state (the multi-window fix) ────────────────────────────

/// Single-window behaviour is unchanged: a clean editor reports `!is_unsaved`,
/// and `mark_clean` settles it after edits land.
#[test]
fn mark_clean_settles_the_dirty_flag() {
    let app_ctx = Rc::new(AppContext::new());
    let save_state = SaveStateViewModel::new(app_ctx.clone(), AppIds::new());
    let vm = editors_with(app_ctx, save_state.clone());

    assert!(!vm.is_unsaved(), "a freshly built editor starts clean");
    save_state.bump_dirty();
    assert!(vm.is_unsaved());
    vm.mark_clean();
    assert!(!vm.is_unsaved());
    assert_eq!(vm.saved_seq().get(), save_state.dirty_seq().get());
}

/// **Regression test for the actual multi-window bug.** Two
/// `EditorsViewModel`s — one per window — built over the *same*
/// `SaveStateViewModel` must agree on dirty/clean: whichever window's
/// `ProjectLifecycleViewModel` happens to call `mark_clean` (on load/new/close)
/// settles it for *every* window, not just its own.
///
/// Before this fix, each `EditorsViewModel` minted its own `saved_seq`/queue
/// from a `dirty_seq: Signal<u64>` that only happened to be shared: calling
/// `window_a.mark_clean()` would leave `window_b`'s own `saved_seq` stuck at
/// its old value, so `window_b.is_unsaved()` stayed `true` forever — a
/// permanent spurious "unsaved" for every window but the one that last
/// settled it.
#[test]
fn two_editors_view_models_sharing_one_save_state_agree_on_dirty_and_clean() {
    let app_ctx = Rc::new(AppContext::new());
    let save_state = SaveStateViewModel::new(app_ctx.clone(), AppIds::new());
    let window_a = editors_with(app_ctx.clone(), save_state.clone());
    let window_b = editors_with(app_ctx, save_state.clone());

    save_state.bump_dirty();
    assert!(window_a.is_unsaved());
    assert!(
        window_b.is_unsaved(),
        "both windows see the same dirty flag"
    );

    // Window A's lifecycle settles it (e.g. its `ProjectLifecycleViewModel`
    // ran `on_load`/`on_new`/`on_close`) — window B must see the same answer,
    // not a stale "unsaved" from a `saved_seq` nobody ever advanced for it.
    window_a.mark_clean();
    assert!(!window_a.is_unsaved());
    assert!(
        !window_b.is_unsaved(),
        "mark_clean is Work-scoped, not a per-window flag"
    );
    assert_eq!(window_a.saved_seq().get(), window_b.saved_seq().get());
}

/// **The production wiring of the extension seam's focus view, exercised.**
///
/// `ActiveContext::for_window` exists so `App::build` cannot choose which
/// signals to bridge; this proves the choice it makes is the live one, against
/// a real `EditorsViewModel`.
///
/// Without it the only coverage was `ActiveContext::new` over signals a test
/// made up — which passes just as happily if the call site hands over a fresh
/// `Signal::new(None)`, leaving every dock's focus tracking stuck on its
/// initial value with nothing to see.
#[test]
fn for_window_bridges_the_seam_to_this_windows_editors() {
    use crate::active_context::ActivePane;
    use crate::binder::OutlineViewModel;

    let vm = editors();
    let outline = OutlineViewModel::new_default(vm.app_ctx.clone(), vm.ids.clone());
    let cx = crate::active_context::ActiveContext::for_window(&vm, &outline);

    assert_eq!(cx.active_pane().get(), ActivePane::Primary);
    assert_eq!(cx.active_item().get(), None);

    // Drive the real view-model, not a stand-in.
    vm.set_focused(Side::Secondary);
    assert_eq!(
        cx.active_pane().get(),
        ActivePane::Secondary,
        "the seam context is not bridged to this window's editors"
    );

    vm.set_focused(Side::Primary);
    assert_eq!(cx.active_pane().get(), ActivePane::Primary);
}

// ── The tab-strip context menu's verbs ──────────────────────────────────────
//
// Top level, not inside `mod captions` / `mod item_memory` (which are
// `#[cfg(not(feature = "mocks"))]`) nor `mod tab_segment` (which is the
// opposite): every test below has to run in BOTH halves, because the bug each
// one guards is in plain tab bookkeeping that neither feature set changes.

/// "Close others" spares exactly two things: the tab that was right-clicked, and
/// every pinned tab. The pinned half is the whole point of a pin — a writer pins
/// a reference note precisely so a bulk close cannot take it.
#[test]
fn close_others_leaves_the_clicked_tab_and_every_pinned_one() {
    let vm = editors();
    for id in [1, 2, 3, 4] {
        seed_doc(&vm, id);
    }
    let a = push_tab(&vm, Side::Primary, 1);
    let b = push_tab(&vm, Side::Primary, 2);
    let _c = push_tab(&vm, Side::Primary, 3);
    let _d = push_tab(&vm, Side::Primary, 4);
    vm.pin(Side::Primary, b);

    vm.close_others_in(Side::Primary, a);

    let left = vm.tab_item_ids(Side::Primary);
    assert!(left.contains(&1), "the right-clicked tab was closed");
    assert!(
        left.contains(&2),
        "a pinned tab was closed by 'Close others'"
    );
    assert_eq!(left.len(), 2, "unpinned others survived: {left:?}");
}

/// "Close all" is per pane and spares pins.
///
/// The regression this guards is reaching for `close_all()`, which empties
/// **both** panes and calls `docs.clear()` **without flushing** — dropping a
/// sibling window's live documents along with any keystroke not yet written back.
#[test]
fn close_all_in_a_pane_spares_the_pinned_tabs_and_never_touches_the_other_pane() {
    let vm = editors();
    for id in [1, 2, 3] {
        seed_doc(&vm, id);
    }
    let a = push_tab(&vm, Side::Primary, 1);
    let _b = push_tab(&vm, Side::Primary, 2);
    vm.set_split(true);
    let _c = push_tab(&vm, Side::Secondary, 3);
    vm.pin(Side::Primary, a);

    vm.close_all_in(Side::Primary);

    assert_eq!(
        vm.tab_item_ids(Side::Primary),
        vec![1],
        "'Close all' did not spare the pinned tab"
    );
    assert_eq!(
        vm.tab_item_ids(Side::Secondary),
        vec![3],
        "'Close all' in one pane reached into the other"
    );
}

/// Closing the side pane's last unpinned tab collapses the split — but only when
/// nothing survives. A pinned side tab keeps the pane alive.
#[test]
fn close_all_in_the_side_pane_collapses_the_split_only_when_nothing_survives() {
    let vm = editors();
    seed_doc(&vm, 1);
    seed_doc(&vm, 2);
    vm.set_split(true);
    let pinned = push_tab(&vm, Side::Secondary, 1);
    let _other = push_tab(&vm, Side::Secondary, 2);
    vm.pin(Side::Secondary, pinned);

    vm.close_all_in(Side::Secondary);
    assert!(
        vm.split_active().get(),
        "a surviving pinned side tab must keep the split open"
    );

    vm.unpin(Side::Secondary, pinned);
    vm.close_all_in(Side::Secondary);
    assert!(
        !vm.split_active().get(),
        "an emptied side pane must collapse the split"
    );
}

/// A bulk close writes the pane's selection **once**.
///
/// Not a micro-optimisation: every `selected.set` synchronously re-fires `App`'s
/// per-pane effect, which runs `flush_all` over the whole store. An
/// N-iteration `close_in` loop over a twelve-tab pane is eleven full-store
/// flushes, and an emptying side pane would trip `set_split(false)` — hence
/// `drain_pane` — part-way through the very list being walked.
#[test]
fn closing_many_tabs_fires_one_selection_change() {
    use std::cell::Cell;

    let vm = editors();
    for id in [1, 2, 3, 4] {
        seed_doc(&vm, id);
    }
    let keep = push_tab(&vm, Side::Primary, 1);
    for id in [2, 3, 4] {
        push_tab(&vm, Side::Primary, id);
    }
    vm.select_item(Side::Primary, 4);

    let fires = Rc::new(Cell::new(0usize));
    let counter = fires.clone();
    let _sub = vm
        .selected(Side::Primary)
        .observe(move |_| counter.set(counter.get() + 1));

    vm.close_others_in(Side::Primary, keep);

    assert_eq!(
        fires.get(),
        1,
        "a bulk close must move the selection once, not once per closed tab"
    );
    assert_eq!(vm.selected_item(Side::Primary), Some(1));
}

/// The survivors keep their `TabId`s, so the `TabWidget`'s per-id pane
/// memoization keeps every surviving editor mounted — caret, scroll and all —
/// across the single `replace_all` a bulk close performs.
#[test]
fn a_bulk_close_keeps_every_survivors_tab_id() {
    let vm = editors();
    for id in [1, 2, 3] {
        seed_doc(&vm, id);
    }
    let keep = push_tab(&vm, Side::Primary, 1);
    let pinned = push_tab(&vm, Side::Primary, 2);
    let _doomed = push_tab(&vm, Side::Primary, 3);
    vm.pin(Side::Primary, pinned);

    vm.close_others_in(Side::Primary, keep);

    let ids: Vec<TabId> = (0..vm.pane(Side::Primary).tabs.len())
        .filter_map(|i| vm.pane(Side::Primary).tabs.with_item(i, |h| h.id))
        .collect();
    assert!(ids.contains(&keep) && ids.contains(&pinned), "{ids:?}");
}

/// Pinning moves the tab to the head of its pane and takes its close button away.
///
/// `closable` is read back through `TabInfo`'s `Debug` output because its fields
/// are `pub(crate)` to teksilo — that is the only route from this crate.
#[test]
fn pinning_moves_a_tab_to_the_head_of_its_pane_and_takes_its_close_button_away() {
    let vm = editors();
    seed_doc(&vm, 1);
    seed_doc(&vm, 2);
    let _first = push_tab(&vm, Side::Primary, 1);
    let second = push_tab(&vm, Side::Primary, 2);

    vm.pin(Side::Primary, second);

    assert_eq!(
        vm.tab_item_ids(Side::Primary),
        vec![2, 1],
        "a pinned tab must sort to the head of its pane"
    );
    assert_eq!(vm.pinned_item_ids(Side::Primary), vec![2]);
    assert!(vm.is_pinned(Side::Primary, second));
    assert!(
        tab_info_debug(&vm, Side::Primary, second).contains("closable: false"),
        "a pinned tab must lose its close button, its middle-click close and its Delete key"
    );

    vm.unpin(Side::Primary, second);
    assert!(
        tab_info_debug(&vm, Side::Primary, second).contains("closable: true"),
        "unpinning must give the cross back"
    );
}

/// `TabInfo`'s `Debug` line for one tab — it prints `closable`, `pinned` and
/// `has_context_menu`, which is the only way this crate can observe any of them.
fn tab_info_debug(vm: &EditorsViewModel, side: Side, tab_id: TabId) -> String {
    let pane = vm.pane(side);
    (0..pane.tabs.len())
        .find_map(|i| {
            pane.tabs
                .with_item(i, |h| (h.id == tab_id).then(|| format!("{:?}", h.info)))
                .flatten()
        })
        .unwrap_or_default()
}

/// Unpinning parks the tab immediately after whatever pinned tabs remain — not
/// at index 0, and not at the end.
#[test]
fn unpinning_parks_a_tab_just_after_the_remaining_pinned_block() {
    let vm = editors();
    for id in [1, 2, 3, 4] {
        seed_doc(&vm, id);
    }
    let a = push_tab(&vm, Side::Primary, 1);
    let b = push_tab(&vm, Side::Primary, 2);
    let c = push_tab(&vm, Side::Primary, 3);
    let _d = push_tab(&vm, Side::Primary, 4);
    vm.pin(Side::Primary, a);
    vm.pin(Side::Primary, b);
    vm.pin(Side::Primary, c);
    assert_eq!(vm.tab_item_ids(Side::Primary), vec![1, 2, 3, 4]);

    vm.unpin(Side::Primary, b);

    assert_eq!(
        vm.tab_item_ids(Side::Primary),
        vec![1, 3, 2, 4],
        "an unpinned tab must land just past the remaining pinned run"
    );
}

/// A second pin lands behind the first rather than displacing it.
#[test]
fn a_second_pin_lands_behind_the_first_and_does_not_shuffle_it() {
    let vm = editors();
    for id in [1, 2, 3] {
        seed_doc(&vm, id);
    }
    let _a = push_tab(&vm, Side::Primary, 1);
    let b = push_tab(&vm, Side::Primary, 2);
    let c = push_tab(&vm, Side::Primary, 3);

    vm.pin(Side::Primary, c);
    vm.pin(Side::Primary, b);

    assert_eq!(vm.pinned_item_ids(Side::Primary), vec![3, 2]);
    assert_eq!(vm.tab_item_ids(Side::Primary), vec![3, 2, 1]);
}

/// A drag may not carry a pinned tab out of the pinned run, nor an unpinned one
/// into it — the invariant that keeps model order equal to visual order, which
/// the workspace capture and teksilo's arrow-key tab navigation both read.
#[test]
fn a_drag_cannot_cross_the_pinned_boundary_in_either_direction() {
    let vm = editors();
    for id in [1, 2, 3] {
        seed_doc(&vm, id);
    }
    let a = push_tab(&vm, Side::Primary, 1);
    let _b = push_tab(&vm, Side::Primary, 2);
    let c = push_tab(&vm, Side::Primary, 3);
    vm.pin(Side::Primary, a);
    assert_eq!(vm.tab_item_ids(Side::Primary), vec![1, 2, 3]);

    // Drag the pinned tab to the far end: clamped to the end of the pinned run.
    vm.reorder_in(Side::Primary, a, 2);
    assert_eq!(
        vm.tab_item_ids(Side::Primary),
        vec![1, 2, 3],
        "a pinned tab escaped the pinned run"
    );

    // Drag an unpinned tab to the front: clamped to just past the run.
    vm.reorder_in(Side::Primary, c, 0);
    assert_eq!(
        vm.tab_item_ids(Side::Primary),
        vec![1, 3, 2],
        "an unpinned tab was let into the pinned run"
    );
}

/// Installing `on_reorder` replaces teksilo's default `model.move_item`, so an
/// ordinary reorder has to keep working — the silent failure a clamp-only
/// handler would ship.
#[test]
fn an_ordinary_reorder_still_moves_the_tab() {
    let vm = editors();
    for id in [1, 2, 3] {
        seed_doc(&vm, id);
    }
    let a = push_tab(&vm, Side::Primary, 1);
    let _b = push_tab(&vm, Side::Primary, 2);
    let _c = push_tab(&vm, Side::Primary, 3);

    vm.reorder_in(Side::Primary, a, 2);

    assert_eq!(vm.tab_item_ids(Side::Primary), vec![2, 3, 1]);
}

/// A cross-pane move must not touch the document's refcount: the handle it moves
/// already holds the one reference. Calling `docs.open` anywhere in the move
/// would leak a reference nothing gives back, keeping the document resident —
/// and its edits unflushed — for the rest of the session.
#[test]
fn moving_a_tab_across_panes_leaks_no_document_reference() {
    let vm = editors();
    seed_doc(&vm, 1);
    let tab = push_tab(&vm, Side::Primary, 1);

    vm.move_tab_to(Side::Primary, Side::Secondary, tab);
    assert_eq!(vm.tab_item_ids(Side::Primary), Vec::<u64>::new());
    assert_eq!(vm.tab_item_ids(Side::Secondary), vec![1]);

    let moved = vm.tab_item_ids(Side::Secondary);
    assert_eq!(moved, vec![1]);
    let side_tab = vm.selected(Side::Secondary).get().expect("a selected tab");
    vm.close_in(Side::Secondary, side_tab);

    assert!(
        vm.docs.peek(1).is_none(),
        "the document is still resident after its only tab closed — a reference leaked"
    );
}

/// Moving into the side pane reveals the split first. `receive_tab` does not do
/// this, so a tab moved into a hidden pane would simply vanish from view.
#[test]
fn moving_a_tab_to_the_side_reveals_the_split() {
    let vm = editors();
    seed_doc(&vm, 1);
    let tab = push_tab(&vm, Side::Primary, 1);
    assert!(!vm.split_active().get());

    vm.move_tab_to(Side::Primary, Side::Secondary, tab);

    assert!(
        vm.split_active().get(),
        "the moved tab landed in a hidden pane"
    );
}

/// Moving the side pane's last tab back to the main pane collapses the split.
#[test]
fn moving_the_last_side_tab_back_to_the_main_pane_collapses_the_split() {
    let vm = editors();
    seed_doc(&vm, 1);
    vm.set_split(true);
    let tab = push_tab(&vm, Side::Secondary, 1);

    vm.move_tab_to(Side::Secondary, Side::Primary, tab);

    assert_eq!(vm.tab_item_ids(Side::Primary), vec![1]);
    assert!(!vm.split_active().get());
}

/// A pin rides along with its tab across a pane move — and, because the carry
/// lives in `receive_tab`/`transfer_out`, a *dragged* tab behaves identically.
#[test]
fn a_pinned_tab_stays_pinned_when_it_moves_to_the_other_pane() {
    let vm = editors();
    seed_doc(&vm, 1);
    seed_doc(&vm, 2);
    let _other = push_tab(&vm, Side::Primary, 2);
    let tab = push_tab(&vm, Side::Primary, 1);
    vm.pin(Side::Primary, tab);

    vm.move_tab_to(Side::Primary, Side::Secondary, tab);

    assert_eq!(vm.pinned_item_ids(Side::Secondary), vec![1]);
    assert_eq!(
        vm.pinned_item_ids(Side::Primary),
        Vec::<u64>::new(),
        "the source pane kept a stale pin entry"
    );
    assert!(
        tab_info_debug(&vm, Side::Secondary, tab).contains("closable: false"),
        "the moved tab lost its pinned presentation"
    );
}

/// When the target pane already shows the item, `receive_tab` dedups — and the
/// surviving tab's own pin state is its own business, not the arrival's.
#[test]
fn a_pinned_tab_that_dedups_into_an_existing_one_leaves_that_tabs_pin_alone() {
    let vm = editors();
    seed_doc(&vm, 1);
    vm.set_split(true);
    let existing = push_tab(&vm, Side::Secondary, 1);
    let moving = push_tab(&vm, Side::Primary, 1);
    vm.pin(Side::Primary, moving);

    vm.move_tab_to(Side::Primary, Side::Secondary, moving);

    assert_eq!(vm.tab_item_ids(Side::Secondary), vec![1]);
    assert_eq!(
        vm.pinned_item_ids(Side::Secondary),
        Vec::<u64>::new(),
        "the arrival overwrote the surviving tab's pin state"
    );
    assert_eq!(vm.selected(Side::Secondary).get(), Some(existing));
    assert_eq!(vm.tab_item_ids(Side::Primary), Vec::<u64>::new());
}

/// `side_of` follows a tab across a move.
///
/// The direct guard on the sharpest trap in this feature: the menu factory is
/// baked into the `TabHandle`, and `receive_tab` pushes that very handle into
/// the other pane — so a `Side` captured when the tab was built would make
/// "Close others" empty the pane the tab came from.
#[test]
fn side_of_follows_a_tab_across_a_move() {
    let vm = editors();
    seed_doc(&vm, 1);
    let tab = push_tab(&vm, Side::Primary, 1);
    assert_eq!(vm.side_of(tab), Some(Side::Primary));

    vm.move_tab_to(Side::Primary, Side::Secondary, tab);

    assert_eq!(
        vm.side_of(tab),
        Some(Side::Secondary),
        "the menu would still act on the pane the tab left"
    );
}

/// `pinned_item_ids` reads the tab model, never the membership set — so an entry
/// for an item that is not open here is inert and can never reach the workspace
/// capture.
#[test]
fn pinned_item_ids_reads_tab_order_not_the_membership_set() {
    let vm = editors();
    seed_doc(&vm, 1);
    let tab = push_tab(&vm, Side::Primary, 1);
    vm.pin(Side::Primary, tab);
    // An id that was never open in this pane at all.
    vm.pane(Side::Primary).pinned.borrow_mut().insert(999);

    assert_eq!(
        vm.pinned_item_ids(Side::Primary),
        vec![1],
        "a stale membership entry reached the capture"
    );
}

/// `seed_pinned` is the workspace restore's door: it ignores ids that are not
/// open, and it re-establishes the pinned prefix in one pass.
#[test]
fn seed_pinned_ignores_items_that_are_not_open_and_sorts_the_rest_to_the_front() {
    let vm = editors();
    for id in [1, 2, 3] {
        seed_doc(&vm, id);
    }
    push_tab(&vm, Side::Primary, 1);
    push_tab(&vm, Side::Primary, 2);
    push_tab(&vm, Side::Primary, 3);

    vm.seed_pinned(Side::Primary, &[3, 404]);

    assert_eq!(vm.pinned_item_ids(Side::Primary), vec![3]);
    assert_eq!(vm.tab_item_ids(Side::Primary), vec![3, 1, 2]);
}

/// **A restored pin looks pinned.** Membership alone is not the pin: a tab
/// reopened by the workspace restore was built as an ordinary one, and
/// `enforce_pin_order` only moves handles. Before `seed_pinned` repainted them, a
/// remembered pin came back with its close cross, its middle-click close and its
/// Delete key — while the menu and both bulk closes still spared it — so one
/// click on a cross that should not have been there destroyed the pin for good.
#[test]
fn a_restored_pin_loses_its_close_button_like_a_freshly_pinned_one() {
    let vm = editors();
    for id in [1, 2, 3] {
        seed_doc(&vm, id);
    }
    push_tab(&vm, Side::Primary, 1);
    push_tab(&vm, Side::Primary, 2);
    let three = push_tab(&vm, Side::Primary, 3);

    vm.seed_pinned(Side::Primary, &[3]);

    assert!(vm.is_pinned(Side::Primary, three));
    assert!(
        tab_info_debug(&vm, Side::Primary, three).contains("closable: false"),
        "a restored pin kept its close button, so the strip and the menu disagree"
    );
}

/// A restore seeds several pins at once, and they must come back in the order
/// they were captured in — the reason `seed_pinned` repaints with `redraw_pin`
/// (which does not move) and settles the order once, rather than calling
/// `repin_tab` per id (which moves each to a boundary computed from the whole
/// set, swapping them).
#[test]
fn restoring_several_pins_keeps_their_captured_order() {
    let vm = editors();
    for id in [1, 2, 3, 4] {
        seed_doc(&vm, id);
    }
    for id in [1, 2, 3, 4] {
        push_tab(&vm, Side::Primary, id);
    }

    vm.seed_pinned(Side::Primary, &[1, 3]);

    assert_eq!(vm.pinned_item_ids(Side::Primary), vec![1, 3]);
    assert_eq!(vm.tab_item_ids(Side::Primary), vec![1, 3, 2, 4]);
}

/// **Unpinning is the exact inverse of pinning.** `TabInfo` offers no way to
/// clear a tooltip, so an unpin that patched a clone of the pinned info carried
/// "Pinned — …" onto a tab that now has a cross and is closable by every route.
/// Rebuilding the whole info through `tab_info` is what makes the two symmetric.
///
/// Needs a live store: with no manuscript behind it `redraw_pin` cannot re-derive
/// a caption to rebuild with and falls back to patching, which is precisely the
/// path that cannot clear a tooltip. So this does not run under `--features
/// mocks`, and the fallback deliberately sets no tooltip at all rather than one
/// it could never remove.
#[cfg(not(feature = "mocks"))]
#[test]
fn unpinning_clears_the_pinned_tooltip() {
    use crate::editors::test_support::{seed_item, seed_work};

    let vm = editors();
    let binder = seed_work(&vm);
    let a = seed_item(&vm, binder, "The Storm", BinderItemSubRole::Scene);
    let b = seed_item(&vm, binder, "The Calm", BinderItemSubRole::Scene);
    vm.open_in(Side::Primary, a, "The Storm");
    vm.open_in(Side::Primary, b, "The Calm");
    let tab = vm
        .tab_id_of_item(Side::Primary, b)
        .expect("the second tab is open");

    vm.pin(Side::Primary, tab);
    let pinned = tab_info_debug(&vm, Side::Primary, tab);
    assert!(
        pinned.contains("tooltip: Some"),
        "a pinned tab must say on hover why it has no cross: {pinned}"
    );
    assert!(pinned.contains("closable: false"), "{pinned}");

    vm.unpin(Side::Primary, tab);

    let unpinned = tab_info_debug(&vm, Side::Primary, tab);
    assert!(
        unpinned.contains("tooltip: None"),
        "an unpinned tab still claims to be pinned on hover: {unpinned}"
    );
    assert!(unpinned.contains("closable: true"), "{unpinned}");
}

/// Repainting a pin keeps the tab's caption — the rebuild goes through the same
/// `caption_of` the tab was opened with, so a chapter does not lose its name (or
/// gain a second copy of its generated number) on the way in and out of a pin.
#[cfg(not(feature = "mocks"))]
#[test]
fn pinning_and_unpinning_leave_the_caption_alone() {
    use crate::editors::test_support::{seed_item, seed_work};

    let vm = editors();
    let binder = seed_work(&vm);
    let id = seed_item(&vm, binder, "The Storm", BinderItemSubRole::Scene);
    vm.open_in(Side::Primary, id, "The Storm");
    let tab = vm.tab_id_of_item(Side::Primary, id).expect("open");

    vm.pin(Side::Primary, tab);
    assert!(tab_info_debug(&vm, Side::Primary, tab).contains("The Storm"));
    vm.unpin(Side::Primary, tab);
    assert!(tab_info_debug(&vm, Side::Primary, tab).contains("The Storm"));
}

/// **A moved tab takes the focus with it.** `transfer_out` rewrites the *source*
/// pane's selection, which synchronously re-fires the per-pane focus effect — so
/// without re-asserting afterwards the writer ended up looking at the moved
/// document while the binder's open-item marker, Format and the Go menu all still
/// answered about the pane it had left.
#[test]
fn moving_a_tab_leaves_the_focus_on_the_destination_pane() {
    let vm = editors();
    seed_doc(&vm, 1);
    seed_doc(&vm, 2);
    let _stay = push_tab(&vm, Side::Primary, 1);
    let moving = push_tab(&vm, Side::Primary, 2);
    vm.select_item(Side::Primary, 2);

    vm.move_tab_to(Side::Primary, Side::Secondary, moving);

    assert_eq!(vm.focused_side(), Side::Secondary);
    assert_eq!(vm.selected_item(Side::Secondary), Some(2));
    assert_eq!(
        vm.active_item().get(),
        Some(2),
        "the moved document is on screen but nothing considers it active"
    );
}

/// Moving the *last* tab out of a pane still focuses the destination, and does
/// not leave the focused side pointing at a pane with nothing in it.
#[test]
fn moving_the_only_tab_out_of_a_pane_focuses_the_destination() {
    let vm = editors();
    seed_doc(&vm, 1);
    let only = push_tab(&vm, Side::Primary, 1);

    vm.move_tab_to(Side::Primary, Side::Secondary, only);

    assert_eq!(vm.focused_side(), Side::Secondary);
    assert_eq!(vm.tab_item_ids(Side::Primary), Vec::<u64>::new());
    assert_eq!(vm.selected_item(Side::Secondary), Some(1));
}

/// The workspace restore's exact shape: real items, opened with `open_in` (not
/// the bare fixture push), then pinned by uid through `seed_pinned`. The
/// fixture-only version of this test cannot see a `tab_info` regression, because
/// with no manuscript behind it `redraw_pin` takes its fallback branch instead.
#[cfg(not(feature = "mocks"))]
#[test]
fn seed_pinned_repaints_a_tab_that_was_opened_the_way_a_restore_opens_it() {
    use crate::editors::test_support::{seed_item, seed_work};

    let vm = editors();
    let binder = seed_work(&vm);
    let a = seed_item(&vm, binder, "The Storm", BinderItemSubRole::Scene);
    let b = seed_item(&vm, binder, "The Calm", BinderItemSubRole::Scene);
    vm.open_in(Side::Primary, a, "The Storm");
    vm.open_in(Side::Primary, b, "The Calm");

    vm.seed_pinned(Side::Primary, &[b]);

    let tab = vm.tab_id_of_item(Side::Primary, b).expect("still open");
    assert!(vm.is_pinned(Side::Primary, tab));
    assert_eq!(vm.tab_item_ids(Side::Primary), vec![b, a]);
    let info = tab_info_debug(&vm, Side::Primary, tab);
    assert!(
        info.contains("closable: false"),
        "a restored pin kept every close affordance it should have lost: {info}"
    );
}

/// **Go puts the caret where it went.** Alt+Down in a scene opens the next one, and
/// the writer's next key must land in that scene's text. It used to open the tab
/// through `open_or_focus` alone: the new page showed, and focus stayed on the tab
/// it replaced, so a screen reader announced the window and nothing else.
#[cfg(not(feature = "mocks"))]
#[test]
fn go_next_opens_the_next_scene_and_asks_for_the_caret_in_it() {
    use skribisto_model::{GoDirection, GoKind};

    let project = crate::test_support::RealProject::empty_novel();
    let (first, _) = project.scenes()[0];
    let (second, _) = project.add_scene_after(first, "Second");
    let save_state =
        crate::save::SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
    let vm = editors_with(project.app_ctx.clone(), save_state);
    vm.ids.seed(&project.app_ctx, project.work_id);
    vm.open_or_focus(first, "First");
    assert_eq!(
        vm.active_item().get(),
        Some(first),
        "the first scene is in front"
    );

    let vm2 = vm.clone();
    with_event_context(move |ctx| vm2.go(GoKind::Scene, GoDirection::Next, ctx));

    assert_eq!(
        vm.active_item().get(),
        Some(second),
        "Go ▸ Next scene brings the second scene forward"
    );
    let ports = vm
        .with_tab(Side::Primary, second, |t| t.view_state_ports())
        .expect("the second scene has a tab");
    assert!(
        ports.take_focus(),
        "Go must ask for the caret in the scene it opened, not leave it on the tab it left"
    );
}

// ── The tab limit (Settings ▸ Appearance & Behavior ▸ Tabs & views) ─────────────

/// Push a Scene tab and bring it forward, as an open or a click on the strip does:
/// the per-pane selection effect in `focus_sync` ends in `set_focused`, which is where
/// the use order is written.
fn open_and_use(vm: &EditorsViewModel, side: Side, item_id: u64) -> TabId {
    seed_doc(vm, item_id);
    let tab = push_tab(vm, side, item_id);
    use_tab(vm, side, tab);
    tab
}

/// Bring an already open tab forward.
fn use_tab(vm: &EditorsViewModel, side: Side, tab: TabId) {
    vm.pane(side).selected.set(Some(tab));
    vm.set_focused(side);
}

/// The default changes nothing: every tab stays, however many there are.
#[test]
fn the_default_tab_limit_closes_nothing() {
    let vm = editors();
    assert_eq!(vm.tab_limit.get(), crate::shared::TabLimit::All);
    for id in 1..=8 {
        open_and_use(&vm, Side::Primary, id);
    }
    vm.enforce_tab_limit(Side::Primary, 8);
    assert_eq!(vm.tab_item_ids(Side::Primary), (1..=8).collect::<Vec<_>>());
}

/// One: the item just opened is the only unpinned tab left, and it is the one in front.
#[test]
fn a_limit_of_one_leaves_only_the_tab_just_opened() {
    let vm = editors();
    vm.tab_limit.set(crate::shared::TabLimit::One);
    open_and_use(&vm, Side::Primary, 1);
    open_and_use(&vm, Side::Primary, 2);
    let newest = open_and_use(&vm, Side::Primary, 3);

    vm.enforce_tab_limit(Side::Primary, 3);

    assert_eq!(vm.tab_item_ids(Side::Primary), vec![3]);
    assert_eq!(vm.selected(Side::Primary).get(), Some(newest));
    assert!(
        vm.docs.peek(1).is_none() && vm.docs.peek(2).is_none(),
        "a closed tab must give its document back"
    );
}

/// Five keeps the five most recently **used**, not the five most recently opened: a
/// tab the writer went back to outlives one opened after it and left alone.
#[test]
fn a_limit_of_five_closes_the_least_recently_used_tab() {
    let vm = editors();
    vm.tab_limit.set(crate::shared::TabLimit::Five);
    let first = open_and_use(&vm, Side::Primary, 1);
    for id in 2..=5 {
        open_and_use(&vm, Side::Primary, id);
    }
    use_tab(&vm, Side::Primary, first); // back to the first one
    open_and_use(&vm, Side::Primary, 6);

    vm.enforce_tab_limit(Side::Primary, 6);

    assert_eq!(
        vm.tab_item_ids(Side::Primary),
        vec![1, 3, 4, 5, 6],
        "item 2 was the one gone longest without a look"
    );
}

/// Pinned tabs neither count toward the limit nor close for it.
#[test]
fn pinned_tabs_neither_count_nor_close() {
    let vm = editors();
    vm.tab_limit.set(crate::shared::TabLimit::One);
    let a = open_and_use(&vm, Side::Primary, 1);
    let b = open_and_use(&vm, Side::Primary, 2);
    vm.pin(Side::Primary, a);
    vm.pin(Side::Primary, b);
    open_and_use(&vm, Side::Primary, 3);
    open_and_use(&vm, Side::Primary, 4);

    vm.enforce_tab_limit(Side::Primary, 4);

    assert_eq!(vm.tab_item_ids(Side::Primary), vec![1, 2, 4]);
}

/// The limit is per pane: opening in the main pane never closes a tab in the side one.
#[test]
fn the_tab_limit_is_per_pane() {
    let vm = editors();
    vm.tab_limit.set(crate::shared::TabLimit::One);
    vm.set_split(true);
    open_and_use(&vm, Side::Secondary, 10);
    open_and_use(&vm, Side::Primary, 1);
    open_and_use(&vm, Side::Primary, 2);

    vm.enforce_tab_limit(Side::Primary, 2);

    assert_eq!(vm.tab_item_ids(Side::Primary), vec![2]);
    assert_eq!(vm.tab_item_ids(Side::Secondary), vec![10]);
}

/// A tab with no recorded use counts as older than every tab with one, and such tabs
/// close in strip order among themselves. Every open path records a use today, so this
/// is the fallback; it must still never close the tab the writer is using.
#[test]
fn tabs_with_no_recorded_use_close_first_in_strip_order() {
    let vm = editors();
    vm.tab_limit.set(crate::shared::TabLimit::Five);
    for id in 1..=4 {
        seed_doc(&vm, id);
        push_tab(&vm, Side::Primary, id); // pushed, never brought forward
    }
    open_and_use(&vm, Side::Primary, 5);
    open_and_use(&vm, Side::Primary, 6);

    vm.enforce_tab_limit(Side::Primary, 6);

    assert_eq!(vm.tab_item_ids(Side::Primary), vec![2, 3, 4, 5, 6]);
}

/// A tab moved in from the other pane is a tab opened here, as far as the limit goes.
#[test]
fn moving_a_tab_into_a_pane_applies_its_limit() {
    let vm = editors();
    vm.tab_limit.set(crate::shared::TabLimit::One);
    vm.set_split(true);
    open_and_use(&vm, Side::Secondary, 10);
    let moving = open_and_use(&vm, Side::Primary, 1);

    vm.move_tab_to(Side::Primary, Side::Secondary, moving);

    assert_eq!(vm.tab_item_ids(Side::Secondary), vec![1]);
    assert!(
        vm.docs.peek(10).is_none(),
        "the tab the move pushed out must give its document back"
    );
}

/// The open paths apply the limit; a restored desk does not, since its pins land only
/// after every tab is open and a smaller limit should close nothing until the next open.
#[cfg(not(feature = "mocks"))]
#[test]
fn open_in_applies_the_tab_limit_and_restore_tab_does_not() {
    use crate::editors::test_support::{seed_item, seed_work};

    let vm = editors();
    vm.tab_limit.set(crate::shared::TabLimit::One);
    let binder = seed_work(&vm);
    let a = seed_item(&vm, binder, "The Storm", BinderItemSubRole::Scene);
    let b = seed_item(&vm, binder, "The Calm", BinderItemSubRole::Scene);
    let c = seed_item(&vm, binder, "The Harbour", BinderItemSubRole::Scene);

    vm.restore_tab(Side::Primary, a, "The Storm");
    vm.restore_tab(Side::Primary, b, "The Calm");
    assert_eq!(vm.tab_item_ids(Side::Primary), vec![a, b]);

    vm.open_in(Side::Primary, c, "The Harbour");
    assert_eq!(vm.tab_item_ids(Side::Primary), vec![c]);

    // Bringing an open tab forward through `open_in` changes nothing more.
    vm.open_in(Side::Primary, c, "The Harbour");
    assert_eq!(vm.tab_item_ids(Side::Primary), vec![c]);
}

/// A tab whose text cannot be saved is never closed for the limit: closing it would
/// release the document, and a release whose flush fails loses the text for good.
#[cfg(not(feature = "mocks"))]
#[test]
fn a_tab_whose_text_cannot_be_saved_is_never_closed_for_the_limit() {
    let vm = editors();
    vm.tab_limit.set(crate::shared::TabLimit::One);
    // A tab over a `Content` row that was never created, the same deterministic
    // stand-in `open_docs`' own flush test uses: its save goes to `update_content` on
    // a missing id, which the store refuses. In the app, that is a row trashed and
    // purged while its tab was open.
    let stale_row = frontend::direct_access::ContentDto {
        id: 999_999,
        role: frontend::common::entities::ContentRole::SceneText,
        ..Default::default()
    };
    let tab = tabs::tab_for(
        &vm.app_ctx,
        999,
        &BinderItemRole::Item,
        &BinderItemSubRole::Scene,
        &[stale_row],
        vm.column_width.clone(),
        vm.show_synopsis.clone(),
        vm.typography.clone(),
        vm.view_memory.clone(),
        &vm.ids,
    );
    let doomed = TabId::fresh();
    vm.pane(Side::Primary).tabs.push(TabHandle::dynamic(
        doomed,
        "editor",
        TabInfo::new().closable(true),
        tab,
    ));
    use_tab(&vm, Side::Primary, doomed);
    let staged = vm
        .with_tab_id(Side::Primary, doomed, |t| {
            t.open_doc
                .main
                .as_ref()
                .expect("a Scene owns a main text")
                .doc
                .cursor_at(0)
                .insert_text("words with nowhere to go")
                .is_ok()
        })
        .expect("the tab is open");
    assert!(staged, "staging the edit itself must succeed");
    let stack = vm.ids.stack_id.get();
    assert_eq!(
        vm.with_tab_id(Side::Primary, doomed, |t| t.flush(stack).is_err()),
        Some(true),
        "precondition: this tab's text cannot reach the store"
    );

    open_and_use(&vm, Side::Primary, 2);
    vm.enforce_tab_limit(Side::Primary, 2);

    assert_eq!(
        vm.tab_item_ids(Side::Primary),
        vec![999, 2],
        "the pane may go over its limit, but unsaved text stays open"
    );
}

#[cfg(feature = "mocks")]
#[test]
fn global_search_opens_hidden_fields_in_the_active_pane_only() {
    use crate::search::editor_result::EditorHit;
    use frontend::common::entities::MatchField;
    use teksilo::core::{NoopWindowOps, widget_tree::WidgetTree};

    let editors = editors();
    editors.show_synopsis().set(false);
    editors.set_split(true);
    editors.set_focused(Side::Secondary);
    let mut tree = WidgetTree::new();
    let open = |tree: &mut WidgetTree, field, word: &str| {
        tree.run_with_event_context(&mut NoopWindowOps, |ctx| {
            editors.open_search_result(
                105,
                "Chapter",
                Some(EditorHit {
                    field,
                    start: 2,
                    matched: word.into(),
                }),
                ctx,
            );
        });
    };
    open(&mut tree, MatchField::Synopsis, "summary");
    let pane = editors
        .with_tab(Side::Secondary, 105, |tab| {
            assert!(tab.visible_synopsis.get());
            tab.synopsis()
                .unwrap()
                .doc
                .set_plain_text("A summary")
                .unwrap();
            tab.epigraph()
                .unwrap()
                .doc
                .set_plain_text("A quotation")
                .unwrap();
            tab.epigraph_expanded.set(false);
            tabs::tab_pane(tab)
        })
        .unwrap();
    tree.add_boxed(pane);
    let selected = |tree: &mut WidgetTree| {
        for _ in 0..4 {
            tree.layout(SizeProposal::exact(900.0, 500.0));
            tree.render();
            tree.run_mount_actions(&mut NoopWindowOps);
        }
        let handle = editors.format.handle_for_commands().expect("focused field");
        assert!(handle.focused_signal().get());
        handle.selected_text()
    };
    assert_eq!(selected(&mut tree), "summary");
    open(&mut tree, MatchField::Epigraph, "quotation");
    assert_eq!(selected(&mut tree), "quotation");
    assert!(editors.tabs(Side::Primary).is_empty());
    assert_eq!(editors.tabs(Side::Secondary).len(), 1);
    assert!(!editors.show_synopsis().get());
}

/// A hit in a scratchpad opens its item on the item's own page, so the Scratchpad panel
/// follows the item rather than a row of its stream, and parks nothing in the tab: no
/// editor of the tab holds the scratchpad, and the panel selects the hit itself.
#[cfg(feature = "mocks")]
#[test]
fn a_scratchpad_hit_opens_the_items_own_page_and_parks_nothing_in_the_tab() {
    use crate::search::editor_result::EditorHit;
    use crate::tabs::shared::segments;
    use frontend::common::entities::MatchField;
    use teksilo::core::{NoopWindowOps, widget_tree::WidgetTree};

    let editors = editors();
    let mut tree = WidgetTree::new();
    tree.run_with_event_context(&mut NoopWindowOps, |ctx| {
        // The mock binder's chapter folder.
        editors.open_search_result(
            104,
            "Chapter Two",
            Some(EditorHit {
                field: MatchField::Scratchpad,
                start: 7,
                matched: "keeper".into(),
            }),
            ctx,
        );
    });
    let (segment, parked) = editors
        .with_tab(editors.focused_side(), 104, |tab| {
            (tab.segment.get(), tab.pending_search_hit.get())
        })
        .expect("the item's tab is open");
    assert_eq!(segment, Some(segments::segment_id(segments::SEG_OWN)));
    assert_eq!(parked, None, "the tab's editors do not hold the scratchpad");
}
