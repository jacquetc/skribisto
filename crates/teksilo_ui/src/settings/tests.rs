// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

use std::collections::{HashMap, HashSet};

use teksilo::data::{KeyedSelectionModel, NodeId, SelectionMode, TreeModel, TreeSlice};

use super::nav::{GroupKind, Root, all_panes, ancestors_of, children_of};
use super::*;
use skribisto_model::counting::CountingMethodSetting;

// NOTE: `build()` reads `ctx.settings()`, which a bare `WidgetTree` cannot
// provide — but `test_support::tree_with_settings` can, by registering a real
// `SettingsStore` over a throwaway file as `app_state`. So the panel IS built
// headlessly here (see `the_panel_builds_and_lays_out_with_no_project_open`).
// The pages behind the app-level singletons the real process registers
// (`DictionariesViewModel`, `ExportStylesViewModel`, …) render their empty
// placeholder in a tree that lacks them; the search guard at the end of this
// file registers them all (`AppLevel`), and `scripts/automation_settings.py`
// checks those pages live.

/// Every pane's id is unique.
///
/// Replaces `pane_discriminants_are_a_gap_free_range`, which pinned a property that no
/// longer exists: the `Switcher` slot is now looked up in the pane list rather than
/// being `pane as usize`, so declaration order carries no meaning and there is no gap
/// to leave. What *does* still have to hold is that two pages cannot share an
/// identity — a duplicate would make the tree select one and the panel show the other.
///
/// Parents are pages too, and their ids are the ones most at risk: Backup & Sync and
/// the page inside it are both "backup" in English, which is why one carries a
/// `section-` prefix.
#[test]
fn every_pane_id_is_unique() {
    let all = every_built_in_pane();
    let mut seen = std::collections::HashSet::new();
    for pane in &all {
        assert!(
            seen.insert(pane.id()),
            "two settings pages share the id '{}' — the tree would select one and the \
                 panel show the other",
            pane.id()
        );
    }
    assert_eq!(seen.len(), all.len());
}

/// Every built-in page — leaves and parents — shared by the tests below.
///
/// Order is irrelevant: every test over it is about the set, so a page inserted
/// anywhere is fine as long as it is here. What it must be is *complete*, which
/// `the_tree_places_every_built_in_page_exactly_once` is what proves.
fn every_built_in_pane() -> Vec<Pane> {
    vec![
        Pane::Section(Sec::AppearanceBehaviour),
        Pane::Section(Sec::Editor),
        Pane::Section(Sec::Spelling),
        Pane::Section(Sec::BackupSync),
        Pane::Section(Sec::CompileExport),
        Pane::Section(Sec::Work),
        Pane::Section(Sec::Extensions),
        Pane::Group(GroupKind::Typography),
        Pane::User,
        Pane::Appearance,
        Pane::Notifications,
        Pane::SceneTypography,
        Pane::SynopsisTypography,
        Pane::NotesTypography,
        Pane::ScratchpadTypography,
        Pane::PageLayout,
        Pane::Focus,
        Pane::ImagesFiles,
        Pane::TabsViews,
        Pane::Goals,
        Pane::Games,
        Pane::MarginLane,
        Pane::Corkboard,
        Pane::Dictionaries,
        Pane::Autosave,
        Pane::Sync,
        Pane::ExportFormats,
        Pane::Paratext,
        Pane::Keymap,
        Pane::WorkStructure,
        Pane::WorkPunctuation,
        Pane::Punctuation,
        Pane::Backup,
        Pane::WorkBackup,
        Pane::WorkLanguage,
        Pane::WorkDictionary,
        Pane::Spellcheck,
        Pane::WorkTags,
        Pane::WorkStatuses,
        Pane::WorkAuthor,
        Pane::WorkTextReplacements,
        Pane::DistractionFree,
        Pane::Themes,
        Pane::WorkTemplates,
        Pane::WorkResources,
    ]
}

/// The tree spec with everything switched on: a project open, one extension page.
fn full_spec() -> Vec<Root> {
    tree_spec(true, &["t.extension.page"])
}

/// **The tree places every page, and places it once.**
///
/// A `Pane` variant that never reaches [`tree_spec`] is a page with a body in the
/// `Switcher` and no row to select it — invisible, and only reachable by search if
/// somebody remembered to index it. One placed twice gives two rows fighting over
/// one highlight. Both used to be possible: the tree was a run of `insert_child`
/// calls with nothing checking them against the enum.
///
/// `Pane::Games` is why this test exists in this shape — it was the one page the
/// old hand-kept `every_built_in_pane` list had drifted away from.
#[test]
fn the_tree_places_every_built_in_page_exactly_once() {
    let placed = all_panes(&full_spec());

    let mut seen = HashSet::new();
    for pane in &placed {
        assert!(
            seen.insert(*pane),
            "'{}' appears twice in the settings tree",
            pane.id()
        );
    }

    let mut expected: HashSet<Pane> = every_built_in_pane().into_iter().collect();
    expected.insert(Pane::Extension("t.extension.page"));

    let missing: Vec<&str> = expected.difference(&seen).map(|p| p.id()).collect();
    assert!(
        missing.is_empty(),
        "pages with no row in the tree: {missing:?}"
    );
    let unexpected: Vec<&str> = seen.difference(&expected).map(|p| p.id()).collect();
    assert!(
        unexpected.is_empty(),
        "the tree places pages the shared list has never heard of: {unexpected:?}"
    );
}

/// **Every page is listed by exactly one parent, and every parent lists something.**
///
/// This is the property the parent pages exist for: a page that no parent links to
/// can only be found by expanding the tree and reading, which is the state the
/// window was in before. A parent with an empty list would render a title, a lead
/// line and nothing at all.
#[test]
fn every_page_is_linked_from_exactly_one_parent() {
    let spec = full_spec();
    // User and Keymap are roots of their own — deliberately, each is one page
    // and needs no section — so they are the pages with no parent to list them.
    let roots: HashSet<Pane> = [Pane::User, Pane::Keymap].into_iter().collect();

    let mut listed_by: HashMap<Pane, Vec<Pane>> = HashMap::new();
    let mut parents = 0;
    for parent in all_panes(&spec) {
        let children = children_of(&spec, parent);
        if matches!(parent, Pane::Section(_) | Pane::Group(_)) {
            parents += 1;
            assert!(
                !children.is_empty(),
                "'{}' is a parent with nothing under it",
                parent.id()
            );
        } else {
            assert!(
                children.is_empty(),
                "'{}' is a leaf and must have no children",
                parent.id()
            );
        }
        for child in children {
            listed_by.entry(child).or_default().push(parent);
        }
    }
    assert_eq!(parents, 8, "seven sections plus the Typography group");

    for pane in all_panes(&spec) {
        if roots.contains(&pane) || matches!(pane, Pane::Section(_)) {
            continue;
        }
        let parents = listed_by.get(&pane).map(Vec::as_slice).unwrap_or_default();
        assert_eq!(
            parents.len(),
            1,
            "'{}' is listed by {} parents, not one",
            pane.id(),
            parents.len()
        );
    }
}

/// A nested group is **one** entry on its section's page, not six.
///
/// Flattening it would undo the reason the group exists (six typography pages
/// crowd the Editor list), and would leave the group's own page linked from
/// nowhere.
#[test]
fn a_section_lists_a_nested_group_as_one_entry() {
    let spec = full_spec();
    let editor = children_of(&spec, Pane::Section(Sec::Editor));
    assert_eq!(
        editor.first().copied(),
        Some(Pane::Group(GroupKind::Typography)),
        "Typography leads the Editor section"
    );
    assert!(
        !editor.contains(&Pane::SceneTypography),
        "the group's pages must not also be listed by its section"
    );
    assert_eq!(
        children_of(&spec, Pane::Group(GroupKind::Typography)).len(),
        6
    );
}

/// Opening straight at a page reveals it: every deep-link open
/// (`open_to_dictionaries`, `open_to_games`, `open_to_backup`) sits under a
/// parent that starts collapsed, and Scene sits two levels down.
#[test]
fn a_pages_ancestors_are_every_row_that_must_be_expanded_to_see_it() {
    let spec = full_spec();
    assert_eq!(
        ancestors_of(&spec, Pane::SceneTypography),
        vec![
            Pane::Section(Sec::Editor),
            Pane::Group(GroupKind::Typography)
        ],
        "Scene is two levels down — which is exactly why it is no longer the \
         landing page (see `the_landing_pane_has_no_collapsed_ancestor`)"
    );
    assert_eq!(
        ancestors_of(&spec, Pane::Dictionaries),
        vec![Pane::Section(Sec::Spelling)]
    );
    assert_eq!(
        ancestors_of(&spec, Pane::Group(GroupKind::Typography)),
        vec![Pane::Section(Sec::Editor)],
        "a group is revealed by its section"
    );
    assert!(
        ancestors_of(&spec, Pane::Keymap).is_empty(),
        "a root needs nothing expanded"
    );
    assert!(
        ancestors_of(&spec, Pane::User).is_empty(),
        "the unsigned-comments toast deep-links straight here, so it must be \
             reachable with nothing expanded"
    );
    assert!(
        ancestors_of(&spec, Pane::Section(Sec::Editor)).is_empty(),
        "a section is a root"
    );

    // Every ancestor must itself be an expandable row, or the reveal loop in
    // `build_tree` would look up a node that cannot be expanded.
    for pane in all_panes(&spec) {
        for ancestor in ancestors_of(&spec, pane) {
            assert!(
                matches!(ancestor, Pane::Section(_) | Pane::Group(_)),
                "'{}' is not a row that expands",
                ancestor.id()
            );
        }
    }
}

/// **The page the window opens at must have no collapsed ancestor.**
///
/// This is the guard on defect #04, and it is the only thing that catches it:
/// `build_tree` reveals whatever pane the panel opened at, so a deep landing
/// page silently *undoes* the collapse in [`tree::DEFAULT_COLLAPSED`]. That is
/// not a visual nicety. The rail viewport is ~519 px — about 18 rows — and the
/// fully expanded tree is 33; with Editor and its Typography group re-expanded
/// the `Work: <title>` section is pushed below the fold on **every single
/// open**, and the Work pages (the tag palette, the status ladder, the template
/// library) have no other door in the whole app.
///
/// So the rule is a subset check rather than a spot assertion on one variant:
/// whichever page [`DEFAULT_PANE`] names, every row that has to be open for it
/// to be visible must already be open by design.
#[test]
fn the_landing_pane_has_no_collapsed_ancestor() {
    let spec = full_spec();
    let expanded: HashSet<Pane> = tree::DEFAULT_EXPANDED.iter().copied().collect();
    let collapsed: HashSet<Pane> = tree::DEFAULT_COLLAPSED.iter().copied().collect();

    // The two halves cannot overlap, or "starts open" is decided by whichever
    // loop in `build_tree` runs second.
    for pane in &expanded {
        assert!(
            !collapsed.contains(pane),
            "'{}' is in both DEFAULT_EXPANDED and DEFAULT_COLLAPSED",
            pane.id()
        );
    }

    for ancestor in ancestors_of(&spec, DEFAULT_PANE) {
        assert!(
            expanded.contains(&ancestor),
            "the Settings window opens at '{}', whose ancestor '{}' is not a row \
             that starts expanded. `build_tree` reveals the landing page, so \
             opening here re-expands '{}' on every single open — which is what \
             pushed the `Work: <title>` section below the fold of the ~519px \
             rail and made the tag palette, the status ladder and the template \
             library unreachable without scrolling. Either land on a page whose \
             ancestors are all in `tree::DEFAULT_EXPANDED`, or move '{}' into \
             that list and re-measure the rail.",
            DEFAULT_PANE.id(),
            ancestor.id(),
            ancestor.id(),
            ancestor.id(),
        );
    }

    // And the constructors really use it — the constant would otherwise be a
    // comment that compiles. `without_project` is the one buildable with no
    // `WorkSession`; `SettingsPanel::new` shares the same literal.
    assert_eq!(
        SettingsPanel::without_project().selected_pane.get(),
        DEFAULT_PANE,
        "the Launcher's Settings window does not open at DEFAULT_PANE"
    );
}

/// With no project open there is no Work section — so neither its page nor any of
/// its pages' links can be reached, rather than offering a link to a placeholder.
#[test]
fn the_work_section_is_absent_until_a_project_is_open() {
    let closed = tree_spec(false, &[]);
    assert!(!all_panes(&closed).contains(&Pane::Section(Sec::Work)));
    assert!(!all_panes(&closed).contains(&Pane::WorkTags));
    assert!(children_of(&closed, Pane::Section(Sec::Work)).is_empty());
    assert!(
        !all_panes(&closed).contains(&Pane::Section(Sec::Extensions)),
        "and no Extensions section when nothing is registered"
    );

    let open = tree_spec(true, &[]);
    assert!(all_panes(&open).contains(&Pane::Section(Sec::Work)));
    assert_eq!(
        children_of(&open, Pane::Section(Sec::Work)).len(),
        11,
        "author, structure, language, backup, dictionary, tags, statuses, templates, \
         resources, text replacements, punctuation"
    );
    let work = children_of(&open, Pane::Section(Sec::Work));
    let templates = work.iter().position(|p| *p == Pane::WorkTemplates);
    assert_eq!(
        work.iter().position(|p| *p == Pane::WorkResources),
        templates.map(|t| t + 1),
        "Resources comes right after Templates"
    );
}

/// With no project open the tree loses the Work section and **keeps every other
/// one** — the state the Launcher opens this window in, and the state the app
/// starts in on Linux and Windows.
///
/// The complement of the test above, and the half that matters for the Launcher:
/// the Work section going is expected, an app-level section going with it would
/// mean the writer still could not reach the theme, the dictionaries or the
/// keybindings before opening a project, which is the whole reason the window is
/// offered there.
#[test]
fn every_app_level_section_survives_with_no_project_open() {
    let panes = all_panes(&tree_spec(false, &[]));
    for sec in [
        Sec::AppearanceBehaviour,
        Sec::Editor,
        Sec::Spelling,
        Sec::BackupSync,
        Sec::CompileExport,
    ] {
        assert!(
            panes.contains(&Pane::Section(sec)),
            "the '{}' section vanished with the project",
            Pane::Section(sec).id()
        );
    }
    // One leaf from each, plus the two roots that are pages in their own right —
    // a section can survive as an empty row, which would be no better.
    for pane in [
        Pane::User,
        Pane::Keymap,
        Pane::Appearance,
        Pane::SceneTypography,
        Pane::Games,
        Pane::Dictionaries,
        Pane::Backup,
        Pane::ExportFormats,
    ] {
        assert!(
            panes.contains(&pane),
            "'{}' is unreachable until a project is open",
            pane.id()
        );
    }
    assert!(!panes.contains(&Pane::Section(Sec::Work)));
}

/// **The old Editor Behavior page is four pages, each where it belongs, and every
/// setting it held is still found by name.**
///
/// The page had grown to sixteen controls under five headings, three of them about
/// something other than the writing surface. Its controls went to Page layout,
/// Focus and Images & files under Editor, and to Tabs & views under Appearance &
/// Behavior. A page landing in the wrong section, or a search row still pointing at
/// a page that no longer holds the field, would each send the writer to the wrong
/// place without any other test noticing.
#[test]
fn the_editor_behavior_split_puts_each_page_and_field_where_it_belongs() {
    let spec = tree_spec(false, &[]);

    let editor = children_of(&spec, Pane::Section(Sec::Editor));
    for pane in [Pane::PageLayout, Pane::Focus, Pane::ImagesFiles] {
        assert!(
            editor.contains(&pane),
            "'{}' is not under Editor: {editor:?}",
            pane.id()
        );
    }
    assert!(
        !editor.contains(&Pane::TabsViews),
        "Tabs & views is about the window, not the writing surface"
    );
    // The theme library sits beside the page that picks among its themes.
    assert_eq!(
        children_of(&spec, Pane::Section(Sec::AppearanceBehaviour)),
        vec![
            Pane::Appearance,
            Pane::Themes,
            Pane::Notifications,
            Pane::TabsViews
        ],
    );

    let index = built_index();
    for (field, pane) in [
        (tr!(settings_text_width()), Pane::PageLayout),
        (tr!(settings_preview_width()), Pane::PageLayout),
        (tr!(settings_stream_indent()), Pane::PageLayout),
        (tr!(settings_synopsis_placement()), Pane::PageLayout),
        (tr!(settings_synopsis_folded()), Pane::PageLayout),
        (tr!(settings_show_epigraphs()), Pane::PageLayout),
        (tr!(settings_typewriter()), Pane::Focus),
        (tr!(settings_typewriter_position()), Pane::Focus),
        (tr!(settings_highlight_scope()), Pane::Focus),
        (tr!(settings_dim_text()), Pane::Focus),
        (tr!(settings_dim_scope()), Pane::Focus),
        (tr!(settings_dim_strength()), Pane::Focus),
        (tr!(settings_suggest_names()), Pane::Punctuation),
        (tr!(settings_field_image_size_policy()), Pane::ImagesFiles),
        (tr!(settings_resources_large_file()), Pane::ImagesFiles),
        (tr!(settings_tab_limit()), Pane::TabsViews),
    ] {
        let field = field.resolve_now();
        assert!(
            finds(&index, &field, pane, &field),
            "searching for '{field}' must land on '{}'",
            pane.id()
        );
    }
    // A value a setting offers is found too, under the setting that offers it.
    let value = tr!(settings_default_view_last()).resolve_now();
    assert!(
        index
            .search(&value)
            .iter()
            .any(|hit| hit.pane == Pane::TabsViews
                && hit
                    .snippet
                    .as_deref()
                    .is_some_and(|said| said.contains(&value))),
        "searching for '{value}' must land on Tabs & views"
    );
    // A field that repeats under a heading is told apart by typing the heading too.
    let heading = tr!(settings_group_container_views()).resolve_now();
    let field = tr!(create_chapter()).resolve_now();
    assert!(
        finds(
            &index,
            &format!("{heading} {field}"),
            Pane::TabsViews,
            &field
        ),
        "'{field}' under '{heading}' must land on Tabs & views"
    );
}

/// What the settings window can find once every page is built, with no project open.
/// The pages record their own texts as they are built, so the window has to be built
/// for the index to hold more than the page names.
fn built_index() -> super::search::SearchIndex {
    let store = crate::test_support::temp_settings_store();
    let panel = SettingsPanel::without_project();
    let found = panel.found.clone();
    let (_, _tree) = open_settings(&store, panel);
    let index = found.borrow().clone();
    index.expect("the panel was built, so it has an index")
}

/// Whether `query` brings up the row named `title` that leads to `pane`.
fn finds(index: &super::search::SearchIndex, query: &str, pane: Pane, title: &str) -> bool {
    index
        .search(query)
        .iter()
        .any(|hit| hit.pane == pane && hit.title == title)
}

/// Every page the tree places is found again by its id, and a page this tree does
/// not place is not: the two halves of reopening Settings on the page shown last.
#[test]
fn a_page_is_found_again_by_its_id() {
    let spec = full_spec();
    for pane in all_panes(&spec) {
        assert_eq!(
            super::nav::pane_by_id(&spec, pane.id()),
            Some(pane),
            "'{}' does not come back from its own id",
            pane.id()
        );
    }
    let launcher = tree_spec(false, &[]);
    assert_eq!(
        super::nav::pane_by_id(&launcher, Pane::WorkTags.id()),
        None,
        "the Launcher has no Work section to land in"
    );
    assert_eq!(super::nav::pane_by_id(&launcher, "editor-behavior"), None);
    // The theme library's page under its old address, as a setting written
    // before it moved still names it.
    assert_eq!(
        super::nav::pane_by_id(&launcher, "distraction-free-themes"),
        Some(Pane::Themes)
    );
    assert_eq!(super::nav::pane_by_id(&launcher, ""), None);
}

/// Builds `panel` over `store`, lays it out, and hands back its live selection
/// with the tree that owns the panel's observers (dropping it would unregister
/// them and leave the assertions passing against nothing).
fn open_settings(
    store: &teksilo::settings::SettingsStore,
    panel: SettingsPanel,
) -> (Signal<Pane>, teksilo::core::widget_tree::WidgetTree) {
    let app_ctx = std::rc::Rc::new(frontend::AppContext::new());
    let selected = panel.selected_pane.clone();
    let mut tree = crate::test_support::tree_with_settings_store(&app_ctx, store);
    tree.add(panel);
    tree.layout(SizeProposal::exact(CARD_W, CARD_H));
    (selected, tree)
}

/// **Settings opens again on the page the writer went to last, after a restart
/// too.**
///
/// The first opening lands on the default and records nothing for it. Moving to a
/// page writes its id; the next opening (a new panel over the same store, as Ctrl+,
/// builds one each time) lands there, and so does one over a store opened afresh
/// from the same file, as the next run of the app opens it.
///
/// That last half is the one that failed in the running app: the panel asked
/// `SettingsStore::has`, which knows only the keys read in this run, so a store
/// that had just been opened said no and the page was forgotten at every restart.
#[test]
fn settings_reopens_on_the_page_last_gone_to() {
    let store = crate::test_support::temp_settings_store();

    let (selected, tree) = open_settings(&store, SettingsPanel::without_project());
    assert_eq!(selected.get(), DEFAULT_PANE);
    let last = store.signal(crate::SETTINGS_LAST_PAGE_KEY, String::new());
    assert_eq!(last.get(), "", "the page Settings opened on was recorded");

    selected.set(Pane::Focus);
    selected.set(Pane::Keymap);
    assert_eq!(last.get(), "keymap");
    drop(tree);

    let (selected, tree) = open_settings(&store, SettingsPanel::without_project());
    assert_eq!(selected.get(), Pane::Keymap);
    drop(tree);

    store.flush_now().expect("flush the store");
    let restarted =
        teksilo::settings::SettingsStore::open(store.path().to_path_buf()).expect("reopen");
    let (selected, _tree) = open_settings(&restarted, SettingsPanel::without_project());
    assert_eq!(
        selected.get(),
        Pane::Keymap,
        "the page did not survive a restart"
    );
}

/// A door that names its page opens there whatever was remembered, and does not
/// overwrite the memory just by opening: the writer did not choose that page.
#[test]
fn a_door_to_one_page_ignores_and_keeps_the_remembered_page() {
    let store = crate::test_support::temp_settings_store();
    let last = store.signal(crate::SETTINGS_LAST_PAGE_KEY, String::new());
    last.set(Pane::Keymap.id().to_string());

    let (selected, _tree) = open_settings(
        &store,
        SettingsPanel::without_project_at(Pane::Dictionaries),
    );
    assert_eq!(selected.get(), Pane::Dictionaries);
    assert_eq!(last.get(), "keymap", "the door's own page was recorded");
}

/// A remembered page this window does not place (a Work page, in the Launcher,
/// which has no Work section) opens the default, and is kept for when a project
/// is open again rather than replaced by the default.
#[test]
fn a_remembered_page_the_window_lacks_opens_the_default_and_is_kept() {
    let store = crate::test_support::temp_settings_store();
    let last = store.signal(crate::SETTINGS_LAST_PAGE_KEY, String::new());
    last.set(Pane::WorkTags.id().to_string());

    let (selected, _tree) = open_settings(&store, SettingsPanel::without_project());
    assert_eq!(selected.get(), DEFAULT_PANE);
    assert_eq!(last.get(), Pane::WorkTags.id());
}

/// The whole window builds and lays out with **no project open**.
///
/// `SettingsPanel::without_project` is what the Launcher opens, and every
/// Work-scoped pane behind it has to reach its placeholder rather than a
/// `WorkSession` that is not there. A panic anywhere in that ~30-page build is
/// the failure this guards, and it is one no test on `tree_spec` alone can see:
/// the Work pages are still constructed and still mounted in the `Switcher`,
/// they are merely unreachable from the rail.
#[test]
fn the_panel_builds_and_lays_out_with_no_project_open() {
    let app_ctx = std::rc::Rc::new(frontend::AppContext::new());
    let mut tree = crate::test_support::tree_with_settings(&app_ctx);
    let root = tree.add(SettingsPanel::without_project());
    tree.layout(SizeProposal::exact(CARD_W, CARD_H));

    let card = tree.bounds(root);
    assert!(
        card.width >= MIN_CARD_W && card.height >= MIN_CARD_H,
        "the card collapsed: {}x{}",
        card.width,
        card.height
    );

    // Both halves of the two-pane window are really mounted. A build that bailed
    // early would still lay a `Panel` out at the full card size.
    let names = type_names(&tree, root);
    for needle in ["TreeView", "Switcher", "SearchField"] {
        assert!(
            names.iter().any(|n| n.contains(needle)),
            "no {needle} under the card with no project open"
        );
    }
}

/// Every widget type name at or under `root`, DFS pre-order.
fn type_names(tree: &teksilo::core::widget_tree::WidgetTree, root: WidgetId) -> Vec<&'static str> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if let Some(name) = tree.widget_type_name(id) {
            out.push(name);
        }
        stack.extend(tree.children(id));
    }
    out
}

/// Every built-in page says what it is for; only an extension's may not.
///
/// The gloss under a link is the whole reason a parent's page beats reading the
/// tree, so a page arriving without one is a page whose entry says nothing the
/// row above it didn't. An extension's is `None` by design — `SettingsPage`
/// carries no description for the app to show.
#[test]
fn every_built_in_page_says_what_it_is_for() {
    for pane in every_built_in_pane() {
        assert!(
            pane.description().is_some(),
            "'{}' has no description to put under its link",
            pane.id()
        );
    }
    assert!(Pane::Extension("t.extension.page").description().is_none());
}

/// A link on a parent's page **reveals** the target's row, moves the tree's
/// highlight onto it *and* switches the pane.
///
/// Doing only the last is the failure mode worth a test: the right-hand pane
/// would change while the tree went on highlighting the parent, which is the exact
/// disagreement between window and navigation that these pages were added to fix.
///
/// The reveal is the same failure one layer down, and it shipped: Editor and its
/// Typography group start collapsed (`tree::DEFAULT_COLLAPSED`), so selecting a
/// node inside them highlighted a row that is not rendered at all. It was masked
/// while the window opened at Editor ▸ Typography ▸ Scene, because landing there
/// expanded both rows as a side effect.
#[test]
fn following_a_link_reveals_the_row_and_moves_the_highlight_and_the_pane() {
    let spec = Rc::new(full_spec());
    let selection = KeyedSelectionModel::<NodeId>::new(SelectionMode::Single);
    let model: TreeModel<Pane> = TreeModel::new();
    // The real nesting, because `go` reads the trail off `spec`: Scene is a leaf
    // of the Typography group inside the Editor section.
    let editor = model.insert_root(0, Pane::Section(Sec::Editor));
    let typography = model.insert_child(editor, 0, Pane::Group(GroupKind::Typography));
    let scene = model.insert_child(typography, 0, Pane::SceneTypography);
    // The slice is what the `TreeView` owns in the real window, and it has to
    // outlive every handle taken off it — hence the binding rather than a
    // temporary.
    let slice = TreeSlice::new(model.clone());
    let nav = Navigator {
        rail: None,
        nodes: Rc::new(HashMap::from([
            (Pane::Section(Sec::Editor), editor),
            (Pane::Group(GroupKind::Typography), typography),
            (Pane::SceneTypography, scene),
        ])),
        selection: selection.clone(),
        selected_pane: Signal::new(Pane::Section(Sec::Editor)),
        reveal: Some(slice.handle()),
        spec: spec.clone(),
        focus: super::nav::PageFocus::default(),
    };
    assert!(
        !slice.is_expanded(editor) && !slice.is_expanded(typography),
        "the fixture must start folded, or the reveal below proves nothing"
    );

    nav.go(Pane::SceneTypography);
    assert!(
        slice.is_expanded(editor) && slice.is_expanded(typography),
        "the jump left the Scene row folded inside a collapsed branch — the pane \
         switched to a page whose highlighted row is not on screen"
    );
    assert_eq!(nav.selected_pane.get(), Pane::SceneTypography);
    assert_eq!(selection.selected_keys(), vec![scene]);

    // A per-project page resolves to no node when nothing is open. The pane still
    // switches — to that page's "no project" placeholder — rather than the click
    // doing nothing at all, and the missing node must not make the reveal panic.
    nav.go(Pane::WorkTags);
    assert_eq!(nav.selected_pane.get(), Pane::WorkTags);
    assert_eq!(
        selection.selected_keys(),
        vec![scene],
        "an unreachable page must not clear the highlight"
    );
}

/// A parent's page builds and lays out — title, lead line and one entry per child.
///
/// Headless, unlike the panel around it: `overview_pane` reads no settings store,
/// so it is one of the few settings surfaces a bare `WidgetTree` can host.
#[test]
fn a_parents_page_builds_and_lays_out() {
    use teksilo::core::widget_tree::WidgetTree;

    let spec = std::rc::Rc::new(full_spec());
    let nav = Navigator {
        rail: None,
        nodes: Rc::new(HashMap::new()),
        selection: KeyedSelectionModel::<NodeId>::new(SelectionMode::Single),
        selected_pane: Signal::new(Pane::Section(Sec::Editor)),
        reveal: None,
        spec: spec.clone(),
        focus: super::nav::PageFocus::default(),
    };
    let crumbs = Crumbs::new(spec.clone(), "", Some(nav.clone()));
    for parent in all_panes(&spec)
        .into_iter()
        .filter(|p| matches!(p, Pane::Section(_) | Pane::Group(_)))
    {
        let mut tree = WidgetTree::new();
        let built = tree.add_boxed(Box::new(crate::tabs::Boxed::new(Box::new(
            panes::overview::overview_pane(
                parent,
                parent.label(),
                &crumbs,
                children_of(&spec, parent),
                nav.clone(),
            ),
        ))));
        tree.layout(SizeProposal::exact(640.0, 520.0));
        let bounds = tree.bounds(built);
        assert!(
            bounds.width > 0.0 && bounds.height > 0.0,
            "'{}' laid out to nothing",
            parent.id()
        );
    }
}

/// The Goals pane bridges `CountingMethodSetting` to the `RadioGroup`'s `usize`
/// selection; the two conversions must round-trip and cover every variant, or a
/// stored method would render as the wrong (or default) radio.
#[test]
fn counting_method_index_bridge_round_trips_every_variant() {
    for m in [
        CountingMethodSetting::Auto,
        CountingMethodSetting::Whitespace,
        CountingMethodSetting::UnicodeWords,
        CountingMethodSetting::CjkHybrid,
    ] {
        assert_eq!(index_to_method(method_to_index(m)), m);
    }
    // The four radios map to 0..=3; anything else falls back to Auto (never panics).
    assert_eq!(method_to_index(CountingMethodSetting::Auto), 0);
    assert_eq!(method_to_index(CountingMethodSetting::CjkHybrid), 3);
    assert_eq!(index_to_method(99), CountingMethodSetting::Auto);
}

/// **What makes an extension page unable to collide with a built-in.**
///
/// `settings_ext::register_page` refuses an id with no dot in it, and every
/// built-in id here is a bare kebab-case word. That is the whole guarantee —
/// so if a built-in ever takes a dotted id, an extension could shadow it and
/// the tree would select one page while the panel showed another. This is the
/// test that would say so.
#[test]
fn no_built_in_page_id_is_namespaced() {
    for pane in every_built_in_pane() {
        assert!(
            !pane.id().contains('.'),
            "built-in page '{}' took a dotted id — an extension page can now shadow it",
            pane.id()
        );
    }
}

/// A contributed page keeps its registered label, and falls back to its id
/// rather than an empty row if the extension is gone.
#[test]
fn an_extension_page_labels_itself_and_degrades_visibly() {
    let pane = Pane::Extension("t.settings.page");
    assert_eq!(pane.id(), "t.settings.page");
    assert_eq!(
        pane.label().resolve_now(),
        "t.settings.page",
        "an unregistered page must still render something identifiable"
    );

    let _h = crate::settings_ext::register_page(
        "test.settings.label",
        crate::settings_ext::SettingsPage {
            id: "t.settings.page",
            label: Rc::new(|| lit!("Structure".to_string())),
            build: Rc::new(|_| Box::new(teksilo::widgets::Spacer::new())),
        },
    )
    .expect("register");
    assert_eq!(pane.label().resolve_now(), "Structure");
}

/// **A contributed page gets the window's own frame**, mounted in the window's
/// own geometry.
///
/// ## The bug this exists for
///
/// A registered page used to be pushed into the content `Switcher` **raw** — no
/// breadcrumb, no rule, and, the part that showed, no `ScrollArea` and no
/// insets. A page longer than the card was cut off at the bottom with nothing on
/// screen to say there was more, and a page with a paragraph in it ran off the
/// right-hand edge of the window.
///
/// The width half is the one worth spelling out, because it is invisible by
/// inspection. Wrap-mode text measured with no width offered lays out **on one
/// line**, however long the sentence, and `VStack` reports `max(offered, natural)`
/// on its cross axis so that over-constraint stays visible rather than being
/// swallowed. So one over-wide child inflates the whole page. `pane_frame`'s
/// `ScrollArea` is what re-proposes the real viewport width when the page is
/// *placed*, and a page without one keeps the width it was measured at.
///
/// Every built-in page survived only because its content is naturally narrow —
/// `FormLayout` rows, short labels, 300 px controls — which is exactly why
/// nothing here caught it. So the body below is deliberately the shape that
/// breaks: long wrap-mode paragraphs, and enough of them to overflow the card.
///
/// ## What the harness pins now
///
/// `SettingsPanel::build` used to wrap the pane in `Expand::horizontal { FixedSize
/// { height } }` — a **height-only** `FixedSize`, which forwards `width: None`, so
/// `ScrollArea` took its `natural_content_width` branch and measured the entire page
/// subtree unbounded (a user-shaped pane measured 1472 px, a paratext-shaped one
/// 1808 px) on every pass. Those pages still *placed* at 657 only because `Expand`
/// reports a zero flex basis when its parent leaves width open: one
/// `.respect_intrinsic()`, or one refactor dropping the `Expand`, and the card would
/// have blown open. The arrangement below is the fixed one — the pane's width is
/// **bound**, and each column claims its height from the card rather than from a
/// constant — and it is what this test reproduces.
#[test]
fn a_contributed_page_is_framed_like_a_built_in_one() {
    use teksilo::core::widget_tree::WidgetTree;
    use teksilo::widgets::{Divider, FixedSize, HStack, Spacer, Switcher, TextWidget};

    // `SettingsPanel`'s own constants. Private to that file, and repeated rather
    // than exported: what this test needs is the arrangement, and a shared
    // constant would not stop the arrangement itself from changing.
    const CARD_W: f32 = 920.0;
    const TREE_W: f32 = 262.0;
    /// The body's height for a full-size card — a *harness* number now, not the
    /// window's: the real body claims whatever the header leaves via
    /// `Expand::vertical`, so it follows a card that had to shrink.
    const BODY_H: f32 = 620.0 - 44.0 - 1.0;
    const PANE_W: f32 = CARD_W - TREE_W - super::RULE_W;
    const EPS: f32 = 0.5;

    let paragraph = "A contributed page may carry prose, and prose is the one thing this \
                     window measured with no width offered, so it laid out on a single line \
                     and ran off the right-hand edge of the card without anything reporting a \
                     problem at all.";
    let mut body = VStack::new().spacing(12.0);
    for _ in 0..12 {
        body = body.child(TextWidget::new(lit!(paragraph.to_string())));
    }

    let crumbs = Crumbs::new(std::rc::Rc::new(full_spec()), "", None);
    let page = super::content::extension_pane(
        &crumbs,
        "t.extension.page",
        lit!("A contributed page".to_string()),
        Box::new(body),
    );

    // ⚠ **A real text backend, or this asserts nothing.** With none,
    // `TextWidget` falls back to a single-line 8 px-per-character measure in
    // *every* mode: wrap text never wraps, every paragraph reports one 16 px
    // line, and a page that overflows in both directions measures as if it
    // fitted.
    let mut tree = WidgetTree::new().with_text_backend(std::rc::Rc::new(std::cell::RefCell::new(
        teksilo::canvas::MockTextBackend::new(),
    )));
    let root = tree.add(
        FixedSize::new().width(CARD_W).height(BODY_H).child(
            HStack::new()
                .spacing(0.0)
                // Each column claims the row's bound height and sits at its own
                // bound width — `Expand::vertical` inside an `HStack` reports no
                // horizontal flex, so the three widths are rigid and sum to the
                // card exactly.
                .child(
                    Expand::vertical().child(FixedSize::new().width(TREE_W).child(Spacer::new())),
                )
                .child(Expand::vertical().child(Divider::vertical()))
                .child(
                    Expand::vertical().child(
                        // **Width-bound**, not height-bound: this is what makes
                        // `ScrollArea` take its bounded branch instead of measuring
                        // the whole page subtree with no width offered at all.
                        FixedSize::new()
                            .width(PANE_W)
                            // The same `Switcher` the window switches with: it
                            // measures its child at the incoming proposal and
                            // places it at the bounds, and those are two
                            // different sizes here.
                            .child(Switcher::new(Signal::new(0usize)).child(page)),
                    ),
                ),
        ),
    );
    tree.layout(SizeProposal::exact(CARD_W, BODY_H));

    let hstack = tree.children(root)[0];
    let pane = tree.bounds(tree.children(hstack)[2]);
    assert!(
        (pane.width - PANE_W).abs() < EPS,
        "the reproduction is wrong: the pane came out {} wide, not {PANE_W}",
        pane.width
    );

    // The frame: breadcrumb row · rule · scrolling body.
    let framed = tree.children(tree.children(hstack)[2]);
    // FixedSize → Switcher → the frame's traversal scope → its three bands.
    let page_root = descend(&tree, framed[0], &[0, 0, 0]);
    let parts = tree.children(page_root);
    assert_eq!(
        parts.len(),
        3,
        "a contributed page is not sitting in `pane_frame` — it should be a breadcrumb row, \
         a rule and a scrolling body"
    );
    assert!(
        (tree.bounds(parts[0]).height - 34.0).abs() < EPS,
        "no breadcrumb header above a contributed page"
    );

    // Nothing crosses the pane's edge.
    let mut ids = Vec::new();
    subtree(&tree, page_root, &mut ids);
    let (left, right) = (pane.x, pane.x + pane.width);
    for id in &ids {
        let b = tree.bounds(*id);
        if b.width <= 0.0 {
            continue;
        }
        assert!(
            b.x >= left - EPS && b.x + b.width <= right + EPS,
            "a widget spans {:.1}..{:.1}, outside the pane's {left:.1}..{right:.1}",
            b.x,
            b.x + b.width
        );
    }

    // …and the page fills its slot exactly, with content taller than it. Both
    // halves: a page with no scroll area also "fills the slot", and a page whose
    // content fits also "does not overflow it".
    let root_bounds = tree.bounds(page_root);
    assert!(
        (root_bounds.height - pane.height).abs() < EPS,
        "the page is {:.1} tall in a {:.1} slot",
        root_bounds.height,
        pane.height
    );
    assert!(
        ids.iter().any(|id| tree.bounds(*id).height > pane.height),
        "nothing in the page is taller than the slot, so this asserts nothing about scrolling"
    );
}

/// Walk one child index at a time, panicking with the depth reached rather than
/// asserting about the wrong widget.
fn descend(
    tree: &teksilo::core::widget_tree::WidgetTree,
    from: WidgetId,
    path: &[usize],
) -> WidgetId {
    let mut id = from;
    for (depth, &i) in path.iter().enumerate() {
        let children = tree.children(id);
        id = *children
            .get(i)
            .unwrap_or_else(|| panic!("no child {i} at depth {depth} of {path:?}"));
    }
    id
}

/// Every widget in a subtree, root included.
fn subtree(tree: &teksilo::core::widget_tree::WidgetTree, id: WidgetId, out: &mut Vec<WidgetId>) {
    out.push(id);
    for child in tree.children(id) {
        subtree(tree, child, out);
    }
}

/// **A contributed page is findable by name.**
///
/// It was the one page in the window the search could not reach, and it is the
/// page that most needs to be reachable that way: the Extensions section is
/// last, the tree mounts a window of rows rather than all of them, and on a
/// fresh install its rows are below that window. Searching is how a writer gets
/// to a page they cannot see.
#[test]
fn a_contributed_page_is_searchable() {
    let _h = crate::settings_ext::register_page(
        "test.settings.search",
        crate::settings_ext::SettingsPage {
            id: "t.search.page",
            label: Rc::new(|| lit!("Record & check-in".to_string())),
            build: Rc::new(|_| Box::new(teksilo::widgets::Spacer::new())),
        },
    )
    .expect("register");

    let spec = tree_spec(true, &["t.search.page"]);
    let index = super::search::SearchIndex::new(&spec, "Starforgers");

    assert!(
        finds(
            &index,
            "Record & check-in",
            Pane::Extension("t.search.page"),
            "Record & check-in"
        ),
        "a contributed page is not found by its registered label, so the only way to it is \
         finding its row in a tree that does not scroll to it"
    );

    // The section above it is findable too: a writer who types the section name
    // lands on its overview page, which links to every page under it.
    let section = Pane::Section(Sec::Extensions);
    let name = section.label().resolve_now();
    assert!(
        finds(&index, &name, section, &name),
        "the Extensions section itself is not searchable either"
    );
}

/// **The card fits the app's own minimum window.**
///
/// Project windows declare `.min_size(800, 600)` (`shell/windows.rs`), and the
/// card asked for a hard 920×620. `OverlayPlacement::Centered` clamps an overlay's
/// *bounds* to the viewport, so the card was never unclosable — but the body was
/// laid out against a `BODY_H` constant derived from `CARD_H`, so it stayed 575 px
/// tall however short the window was: header 44 + rule 1 + 575 = 620 into a
/// 600-tall box, losing the bottom 20 px of the 56 px footer band and cutting
/// *Done* in half. The same clip landed at 1366×768 @125 % (1092×614) and
/// 1920×1080 @175 % (1097×617), which is to say on two very ordinary desktops.
///
/// [`SettingsPanel::card_size`] is the answer, and its contract is worth pinning
/// rather than eyeballing: never larger than the slot, the preferred size when the
/// slot can hold it, and a [`VIEWPORT_MARGIN`] gutter given back the moment it
/// cannot.
#[test]
fn the_card_shrinks_into_the_window_it_was_given() {
    // A roomy desktop: the preferred card, no gutter taken.
    assert_eq!(
        SettingsPanel::card_size(1600.0, 1000.0, 1.0),
        (CARD_W, CARD_H)
    );

    // The app's own minimum window. The overlay hands us `min(preferred,
    // viewport)`, so the slot *is* the window on both axes here.
    assert_eq!(
        SettingsPanel::card_size(800.0, 600.0, 1.0),
        (800.0 - VIEWPORT_MARGIN, 600.0 - VIEWPORT_MARGIN)
    );

    // The two scaled-desktop cases from the finding: wide enough, one row short.
    assert_eq!(
        SettingsPanel::card_size(920.0, 614.0, 1.0),
        (CARD_W, 614.0 - VIEWPORT_MARGIN)
    );
    assert_eq!(
        SettingsPanel::card_size(920.0, 617.0, 1.0),
        (CARD_W, 617.0 - VIEWPORT_MARGIN)
    );

    // Never larger than the slot — including a slot below the floor, where
    // clipping is the only remaining answer and the floor must not win.
    for (w, h) in [
        (300.0f32, 200.0f32),
        (560.0, 360.0),
        (640.0, 480.0),
        (800.0, 600.0),
        (920.0, 620.0),
        (2560.0, 1440.0),
    ] {
        let (cw, ch) = SettingsPanel::card_size(w, h, 1.0);
        assert!(
            cw <= w + 0.001 && ch <= h + 0.001,
            "a {w}x{h} slot produced a {cw}x{ch} card"
        );
        assert!(
            cw <= CARD_W && ch <= CARD_H,
            "the card grew past its preferred size"
        );
    }

    // Stable: `layout_response` reports the *preferred* size on every pass, so the
    // slot the overlay hands back is `min(preferred, viewport)` every time — never
    // last frame's already-shrunken answer, which would shrink by another gutter
    // each frame until it hit the floor.
    let slot = (CARD_W.min(800.0), CARD_H.min(600.0));
    assert_eq!(
        SettingsPanel::card_size(slot.0, slot.1, 1.0),
        SettingsPanel::card_size(CARD_W.min(800.0), CARD_H.min(600.0), 1.0)
    );
}

/// **The footer band survives an 800×600 window, whole.**
///
/// The arrangement half of the finding above: `card_size` can return 568 all it
/// likes, but if the body still claims a constant 575 the footer is still clipped.
/// So this lays out the card's actual shape — header · rule · body, with the
/// footer at the bottom of the body's trailing column — inside the card size an
/// 800×600 window yields, and asserts the footer band is entirely inside it.
///
/// A replica of the shape rather than the panel itself, like
/// [`a_contributed_page_is_framed_like_a_built_in_one`] above: `SettingsPanel::build`
/// reads `ctx.settings()` / `ctx.theme_signal()`, which a bare `WidgetTree` cannot
/// provide.
#[test]
fn the_footer_band_is_whole_in_the_apps_minimum_window() {
    use teksilo::core::widget_tree::WidgetTree;
    use teksilo::widgets::{Divider, FixedSize, HStack, Spacer};

    const EPS: f32 = 0.5;
    let (card_w, card_h) = SettingsPanel::card_size(800.0, 600.0, 1.0);
    let pane_w = pane_width(card_w, rail_width(card_w, 1.0));

    // The trailing column: scrolling content · rule · footer, exactly as
    // `SettingsPanel::build` assembles `right`.
    let right = VStack::new()
        .spacing(0.0)
        .child(Expand::vertical().child(Spacer::new()))
        .child(Expand::horizontal().child(Divider::new()))
        .child(FixedSize::new().height(FOOTER_H).child(Spacer::new()));

    // The `Panel` the real card wears is chrome, not arrangement, and its styled
    // body inserts a wrapper of its own — so the replica starts at the VStack.
    let card = VStack::new()
        .spacing(0.0)
        .child(Expand::horizontal().child(FixedSize::new().height(HEADER_H).child(Spacer::new())))
        .child(Expand::horizontal().child(Divider::new()))
        .child(
            Expand::vertical().child(
                HStack::new()
                    .spacing(0.0)
                    .child(
                        Expand::vertical()
                            .child(FixedSize::new().width(TREE_W).child(Spacer::new())),
                    )
                    .child(Expand::vertical().child(Divider::vertical()))
                    .child(Expand::vertical().child(FixedSize::new().width(pane_w).child(right))),
            ),
        );

    let mut tree = WidgetTree::new();
    let root = tree.add(FixedSize::new().width(card_w).height(card_h).child(card));
    tree.layout(SizeProposal::exact(card_w, card_h));

    // card > VStack > [header, rule, body] ; body > HStack > [rail, rule, pane] ;
    // pane > FixedSize > right VStack > [content, rule, footer].
    let footer = descend(&tree, root, &[0, 2, 0, 2, 0, 0, 2]);
    let fb = tree.bounds(footer);
    assert!(
        (fb.height - FOOTER_H).abs() < EPS,
        "the footer band is {:.1} tall, not {FOOTER_H}",
        fb.height
    );
    assert!(
        fb.y + fb.height <= card_h + EPS,
        "the footer runs to {:.1} in a {card_h:.1}-tall card — Done is clipped",
        fb.y + fb.height
    );
    assert!(
        (fb.y + fb.height - card_h).abs() < EPS,
        "the footer is not sitting on the card's bottom edge ({:.1} vs {card_h:.1})",
        fb.y + fb.height
    );

    // …and the rail and pane still tile the card's width exactly, with the pane
    // bound rather than left to an `Expand` that forwards `width: None`.
    let body = descend(&tree, root, &[0, 2, 0]);
    let columns = tree.children(body);
    assert_eq!(columns.len(), 3, "rail · rule · pane");
    let total: f32 = columns.iter().map(|c| tree.bounds(*c).width).sum();
    assert!(
        (total - card_w).abs() < EPS,
        "the three columns come to {total:.1} in a {card_w:.1}-wide card"
    );
    assert!(
        (tree.bounds(columns[2]).width - pane_w).abs() < EPS,
        "the pane column is {:.1} wide, not the bound {pane_w:.1}",
        tree.bounds(columns[2]).width
    );
}

/// **The card fits the Launcher's window — the one the writer cannot resize.**
///
/// Settings is now reachable from the Launcher, which makes that window a
/// Settings host, and it is unlike every other one: `launcher_window_config`
/// declares `min == max`, so 820×590 is not a *minimum* the writer can grow out
/// of — it is the only size that window will ever have. If the largest surface
/// in the app does not fit there, there is no gesture that makes it fit, and the
/// footer's *Done* is clipped for as long as the Launcher is on screen.
///
/// The existing [`the_card_shrinks_into_the_window_it_was_given`] pins the
/// project window's 800×600 floor, which the writer *can* grow; nothing pinned
/// this one. 590 is also the shortest viewport the card is offered anywhere in
/// the app, so it is the case where [`MIN_CARD_H`] would bite first.
#[test]
fn the_card_fits_the_launchers_fixed_window() {
    use crate::shell::launcher_window::{LAUNCHER_H, LAUNCHER_W};

    let (slot_w, slot_h) = (LAUNCHER_W as f32, LAUNCHER_H as f32);
    let (card_w, card_h) = SettingsPanel::card_size(slot_w, slot_h, 1.0);

    // Inside the window, gutter and all — the card shrank rather than clipped.
    assert!(
        card_w <= slot_w && card_h <= slot_h,
        "a {card_w}x{card_h} card in the Launcher's {slot_w}x{slot_h} window"
    );
    assert_eq!(
        (card_w, card_h),
        (slot_w - VIEWPORT_MARGIN, slot_h - VIEWPORT_MARGIN),
        "the Launcher is smaller than the preferred card on both axes, so the \
         gutter is given back on both"
    );

    // …and it did not have to fall through to the floor to do it. Were the
    // Launcher ever shortened past `MIN_CARD_H + VIEWPORT_MARGIN`, the card
    // would stop shrinking and start clipping instead — silently, and in the
    // one window with no way out of it.
    assert!(
        card_w > MIN_CARD_W && card_h > MIN_CARD_H,
        "the card is at its floor ({card_w}x{card_h}) in the Launcher, so any \
         further shrink of that window clips it with no way to resize"
    );

    // The two-pane split still has a real pane column left at that width — at
    // 100 % the rail keeps its `TREE_W` floor, so this is what actually gets
    // squeezed.
    assert!(
        pane_width(card_w, rail_width(card_w, 1.0)) > TREE_W,
        "the pane column ({}) is narrower than the rail beside it",
        pane_width(card_w, rail_width(card_w, 1.0))
    );

    // The chrome the card owes at that height leaves the pages real room, so
    // the footer band is whole rather than eating the content column.
    assert!(
        card_h - HEADER_H - FOOTER_H > MIN_CARD_H / 2.0,
        "only {:.1} px left for the pages after header + footer",
        card_h - HEADER_H - FOOTER_H
    );
}

/// **The card grows with the interface text, and the window still bounds it.**
///
/// At 200 % the card used to stay 920×620 while everything in it doubled: the
/// rail cut "Appearance & Behavior", "Backup & Sync" and the project's name
/// short, the search field its own hint, and the Keymap page its command names
/// (a user on GNOME reported it, with no way to enlarge the window it sits in).
/// The preferred size now follows the effective scale, and `fit` shrinks it
/// into the slot exactly as before.
#[test]
fn the_card_grows_with_the_interface_text() {
    // Room for everything: the card is the preferred size times the scale.
    assert_eq!(
        SettingsPanel::card_size(4000.0, 3000.0, 2.0),
        (2.0 * CARD_W, 2.0 * CARD_H)
    );
    assert_eq!(
        SettingsPanel::card_size(4000.0, 3000.0, 1.5),
        (1.5 * CARD_W, 1.5 * CARD_H)
    );
    // The GNOME case: the system's "Large text" (1.25) times 200 % here.
    assert_eq!(
        SettingsPanel::card_size(4000.0, 3000.0, 2.5),
        (2.5 * CARD_W, 2.5 * CARD_H)
    );

    // A window smaller than the grown card: the same gutter as at 100 %.
    assert_eq!(
        SettingsPanel::card_size(1200.0, 800.0, 2.0),
        (1200.0 - VIEWPORT_MARGIN, 800.0 - VIEWPORT_MARGIN)
    );
    // One axis fits, the other does not.
    assert_eq!(
        SettingsPanel::card_size(1400.0, 900.0, 1.5),
        (1380.0, 900.0 - VIEWPORT_MARGIN)
    );

    // Below 100 % only the text shrinks, so the card does not: a card shrunk
    // with it would squeeze the icons and controls, which keep their size.
    assert_eq!(
        SettingsPanel::card_size(1600.0, 1000.0, 0.8),
        (CARD_W, CARD_H)
    );
    // A scale that is not a number is 100 %, never a card of NaN size.
    for odd in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0] {
        assert_eq!(
            SettingsPanel::card_size(1600.0, 1000.0, odd),
            (CARD_W, CARD_H),
            "a text scale of {odd}"
        );
    }

    // At every scale: never larger than the slot, never below the floor while
    // the slot can hold the floor, and the preferred size whenever it fits.
    for scale in [1.0f32, 1.25, 1.5, 2.0, 2.5, 3.0] {
        let (pw, ph) = SettingsPanel::preferred_size(scale);
        for (w, h) in [
            (300.0f32, 200.0f32),
            (800.0, 600.0),
            (820.0, 590.0),
            (1200.0, 800.0),
            (1920.0, 1080.0),
            (3840.0, 2160.0),
        ] {
            let (cw, ch) = SettingsPanel::card_size(w, h, scale);
            assert!(
                cw <= w + 0.001 && ch <= h + 0.001,
                "{scale}: a {w}x{h} slot produced a {cw}x{ch} card"
            );
            assert!(
                cw <= pw && ch <= ph,
                "{scale}: grew past its preferred size"
            );
            if w >= MIN_CARD_W + VIEWPORT_MARGIN && h >= MIN_CARD_H + VIEWPORT_MARGIN {
                assert!(
                    cw >= MIN_CARD_W && ch >= MIN_CARD_H,
                    "{scale}: a {w}x{h} slot shrank the card to {cw}x{ch}, past its floor"
                );
            }
            if w >= pw && h >= ph {
                assert_eq!((cw, ch), (pw, ph), "{scale}: a {w}x{h} slot holds the card");
            }
        }
    }
}

/// **The rail grows with its page names, but never at the page's expense.**
#[test]
fn the_rail_grows_with_the_text_within_a_third_of_the_card() {
    // 100 %: the rail is what it always was, whatever the window.
    for card_w in [200.0f32, MIN_CARD_W, 788.0, CARD_W, 2000.0] {
        assert_eq!(rail_width(card_w, 1.0), TREE_W, "a {card_w}-wide card");
        // …and below 100 % too: the rail does not shrink with the text.
        assert_eq!(
            rail_width(card_w, 0.8),
            TREE_W,
            "a {card_w}-wide card at 80 %"
        );
    }

    // A card with room for it: the rail grows in proportion.
    assert_eq!(rail_width(2.0 * CARD_W, 2.0), 2.0 * TREE_W);
    assert_eq!(rail_width(1.5 * CARD_W, 1.5), 1.5 * TREE_W);

    // A card the window held back: the rail stops at a third of it.
    let card_w = 1200.0 - VIEWPORT_MARGIN;
    let rail = rail_width(card_w, 2.0);
    assert!(
        (rail - card_w / 3.0).abs() < 0.001,
        "a {rail} rail in a {card_w} card"
    );
    assert!(
        pane_width(card_w, rail) >= 2.0 * rail - RULE_W - 0.001,
        "the page ({}) is narrower than twice the rail ({rail})",
        pane_width(card_w, rail)
    );

    // Rail, rule and page always tile the card.
    for scale in [1.0f32, 1.5, 2.0, 2.5] {
        for card_w in [MIN_CARD_W, 788.0, CARD_W, 1168.0, 1840.0, 2300.0] {
            let rail = rail_width(card_w, scale);
            assert!(
                (rail + RULE_W + pane_width(card_w, rail) - card_w).abs() < 0.001,
                "{scale}: rail {rail} + rule + page do not make a {card_w} card"
            );
            assert!(rail >= TREE_W, "{scale}: the rail fell below its floor");
        }
    }
}

/// Every widget at or under `root` whose type name contains `name` (a generic
/// widget's name carries its parameters, so it does not *end* with it).
fn widgets_named(
    tree: &teksilo::core::widget_tree::WidgetTree,
    root: WidgetId,
    name: &str,
) -> Vec<WidgetId> {
    let mut all = Vec::new();
    subtree(tree, root, &mut all);
    all.into_iter()
        .filter(|id| tree.widget_type_name(*id).is_some_and(|n| n.contains(name)))
        .collect()
}

/// **The real card, laid out at 100 %, 200 % and 250 % text.**
///
/// The arithmetic above is only half of it: the header and footer bands were
/// fixed heights, and a band of fixed height cuts off the title and *Done* once
/// their text outgrows it, whatever size the card is. This builds the real
/// panel, sets the interface text scale on its tree, and checks what a writer
/// would see: the card at its grown size, the rail and page at their computed
/// widths, and every widget of both bands inside its band and inside the card.
#[test]
fn the_real_card_follows_the_interface_text_scale() {
    const EPS: f32 = 0.5;
    // Large enough to hold the card grown to 250 %.
    const SLOT_W: f32 = 2400.0;
    const SLOT_H: f32 = 1600.0;

    // The header's and the footer's margins, measured at 100 % (the first
    // scale) and required at every other.
    let mut margins: [Option<f32>; 2] = [None, None];
    for scale in [1.0f32, 2.0, 2.5] {
        let app_ctx = std::rc::Rc::new(frontend::AppContext::new());
        // The real shaper, with the bundled Inter, or this asserts nothing about
        // the bands: with no backend `TextWidget` measures 8 px a character and
        // 16 px a line, and `MockTextBackend` does the same, at every font size,
        // so text that doubled would still fit a band that did not grow.
        let mut tree =
            crate::test_support::tree_with_settings(&app_ctx).with_text_backend(std::rc::Rc::new(
                std::cell::RefCell::new(teksilo::text::TypesetterBridge::new_with_default_font()),
            ));
        tree.set_user_text_scale(scale);
        let panel = SettingsPanel::without_project();
        let (rail_sig, pane_sig) = (panel.rail_w.clone(), panel.pane_w.clone());
        let root = tree.add(panel);
        tree.layout(SizeProposal::exact(SLOT_W, SLOT_H));

        assert!(
            (tree.effective_text_scale() - scale).abs() < 1e-6,
            "the test tree did not take the scale"
        );

        // The card: the panel's one child, placed by `place_children`.
        let card = descend(&tree, root, &[0]);
        let cb = tree.bounds(card);
        let (want_w, want_h) = SettingsPanel::preferred_size(scale);
        assert!(
            (cb.width - want_w).abs() < EPS && (cb.height - want_h).abs() < EPS,
            "{scale}: the card is {}x{}, not {want_w}x{want_h}",
            cb.width,
            cb.height
        );

        // The rail and page widths the card wrote, and the rail really is that
        // wide on screen.
        let rail = rail_width(want_w, scale);
        assert!(
            (rail_sig.get() - rail).abs() < EPS,
            "{scale}: rail {}",
            rail_sig.get()
        );
        assert!(
            (pane_sig.get() - pane_width(want_w, rail)).abs() < EPS,
            "{scale}: page {}",
            pane_sig.get()
        );
        let trees = widgets_named(&tree, card, "TreeView");
        assert!(!trees.is_empty(), "{scale}: no rail TreeView");
        for t in &trees {
            assert!(
                tree.bounds(*t).width <= rail + EPS,
                "{scale}: the rail's tree is {} wide in a {rail} rail",
                tree.bounds(*t).width
            );
        }

        // The two bands: the header spans the card at its top, the footer spans
        // the page column at its bottom.
        let bands = widgets_named(&tree, card, "MinSize");
        // A band is found by its edge and its floor, not its width: the shortest
        // widget of that kind on the card's top (or bottom) edge that is at
        // least the band's floor tall. Whatever else shares the edge (the page
        // column above the footer) is taller than the band.
        let shortest = |pick: &dyn Fn(Rect) -> bool| {
            bands
                .iter()
                .copied()
                .filter(|id| pick(tree.bounds(*id)))
                .min_by(|a, b| tree.bounds(*a).height.total_cmp(&tree.bounds(*b).height))
        };
        let header = shortest(&|b| (b.y - cb.y).abs() < EPS && b.height >= HEADER_H - EPS)
            .unwrap_or_else(|| panic!("{scale}: no header band at the card's top"));
        let footer = shortest(&|b| {
            (b.y + b.height - (cb.y + cb.height)).abs() < EPS && b.height >= FOOTER_H - EPS
        })
        .unwrap_or_else(|| panic!("{scale}: no footer band on the card's bottom edge"));
        let (hb, fb) = (tree.bounds(header), tree.bounds(footer));

        // The bar is "Reset to defaults · (spacer) · Done": Reset at its leading
        // end, Done at its trailing end, each the same distance from its edge.
        // A band of fixed height only (the old `FixedSize`) proposed no width,
        // so the spacer collapsed and Done sat against Reset.
        let mut buttons: Vec<Rect> = widgets_named(&tree, footer, "button::Button")
            .into_iter()
            .map(|id| tree.bounds(id))
            .collect();
        buttons.sort_by(|a, b| a.x.total_cmp(&b.x));
        let (Some(first), Some(last)) = (buttons.first(), buttons.last()) else {
            panic!("{scale}: no buttons in the footer");
        };
        assert_eq!(buttons.len(), 2, "{scale}: Reset to defaults and Done");
        assert!(
            (fb.width - pane_sig.get()).abs() < EPS,
            "{scale}: the footer bar is {:.1} wide under a {:.1} page: it does not span it",
            fb.width,
            pane_sig.get()
        );
        let lead = first.x - fb.x;
        let trail = fb.x + fb.width - (last.x + last.width);
        assert!(
            (lead - trail).abs() < EPS,
            "{scale}: Done ends {trail:.1} from the bar's end, Reset starts {lead:.1} from \
             its start"
        );

        if scale == 1.0 {
            // 100 % is unchanged: the bands are exactly what they were.
            assert!(
                (hb.height - HEADER_H).abs() < EPS,
                "the header is {} tall at 100 %, not {HEADER_H}",
                hb.height
            );
            assert!(
                (fb.height - FOOTER_H).abs() < EPS,
                "the footer is {} tall at 100 %, not {FOOTER_H}",
                fb.height
            );
        } else {
            assert!(
                hb.height >= HEADER_H - EPS,
                "{scale}: header below its floor"
            );
            assert!(
                fb.height >= FOOTER_H - EPS,
                "{scale}: footer below its floor"
            );
        }

        // Each band keeps the margin it has at 100 %, at every scale. Its first
        // child is the `Padding` around its row; the row's offset inside the
        // band at 100 % is that margin. A band of fixed height did not *cut*
        // the grown buttons and title: it squeezed them into that margin (at
        // 250 % the footer's 10 px fell to under 9), which is what this
        // catches. And the bands stay inside the card.
        for (i, (band, bb, what)) in [(header, hb, "header"), (footer, fb, "footer")]
            .into_iter()
            .enumerate()
        {
            assert!(
                bb.y >= cb.y - EPS && bb.y + bb.height <= cb.y + cb.height + EPS,
                "{scale}: the {what} band runs outside the card"
            );
            let padding = descend(&tree, band, &[0]);
            let row = descend(&tree, padding, &[0]);
            let measured = tree.bounds(row).y - bb.y;
            let margin = *margins[i].get_or_insert(measured);
            assert!(margin > 0.0, "the {what} has no margin at 100 %");
            let mut inside = Vec::new();
            subtree(&tree, row, &mut inside);
            for id in inside {
                let b = tree.bounds(id);
                if b.width <= 0.0 || b.height <= 0.0 {
                    continue;
                }
                assert!(
                    b.y >= bb.y + margin - EPS && b.y + b.height <= bb.y + bb.height - margin + EPS,
                    "{scale}: a {} in the {what} runs from {:.1} to {:.1}, into the \
                     band's {margin:.1} px margin ({:.1} to {:.1})",
                    tree.widget_type_name(id).unwrap_or("widget"),
                    b.y - bb.y,
                    b.y + b.height - bb.y,
                    margin,
                    bb.height - margin
                );
            }
        }
    }
}

/// A page with its own Ctrl+W, as the project window has (`work.close`).
#[derive(Debug)]
struct PageWithCloseWork {
    closes: Rc<std::cell::Cell<u32>>,
}

impl Widget for PageWithCloseWork {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        ctx.register_shortcut_global(
            Shortcut::new("work.close")
                .group(ShortcutGroup::Work)
                .primary(KeyStroke::ctrl(Key::W))
                .build(),
        );
        let closes = self.closes.clone();
        ctx.register_action_global(
            Action::new("work.close").on_invoke(move |_i, _c| closes.set(closes.get() + 1)),
        );
        Vec::new()
    }

    fn layout_response(&self, proposal: SizeProposal, _ctx: &LayoutContext) -> LayoutResponse {
        proposal.resolve(0.0, 0.0).into()
    }
}

/// Ctrl+W (⌘W) closes Settings, and once it is closed the chord is the page's
/// again.
///
/// Two halves, each of which has been wrong. The page's Ctrl+W cannot reach into
/// an in-window dialog, so before the panel had its own a Mac writer pressed ⌘W
/// in Settings and nothing happened. And a dismissed modal is parked, not
/// destroyed, so an ungated binding would outlive the dialog and take Ctrl+W
/// from Close Work for the rest of the session: `settings.close` sorts before
/// `work.close` in the same group.
#[test]
fn ctrl_w_closes_settings_and_then_belongs_to_the_page_again() {
    use teksilo::core::overlay::{DismissBehavior, OverlayPlacement, OverlayRequest};

    let app_ctx = std::rc::Rc::new(frontend::AppContext::new());
    let mut tree = crate::test_support::tree_with_settings(&app_ctx);
    let closes = Rc::new(std::cell::Cell::new(0));
    let page = tree.add(PageWithCloseWork {
        closes: closes.clone(),
    });
    tree.layout(SizeProposal::exact(1200.0, 800.0));
    let panel = tree.add(SettingsPanel::without_project());
    tree.show_overlay(OverlayRequest::new(
        panel,
        page,
        OverlayPlacement::Centered,
        DismissBehavior::Manual,
    ));
    tree.layout(SizeProposal::exact(1200.0, 800.0));
    assert!(tree.has_modal_overlay(), "the premise: Settings is up");

    tree.press_key(Key::W, Modifiers::COMMAND);
    assert!(!tree.has_modal_overlay(), "Ctrl+W left Settings open");
    assert_eq!(closes.get(), 0, "Ctrl+W in Settings closed the project");

    tree.layout(SizeProposal::exact(1200.0, 800.0));
    tree.press_key(Key::W, Modifiers::COMMAND);
    assert_eq!(
        closes.get(),
        1,
        "a closed Settings kept Ctrl+W from the project window"
    );
}

/// The type names of `id` and every ancestor above it, innermost first.
fn ancestor_type_names(
    tree: &teksilo::core::widget_tree::WidgetTree,
    id: WidgetId,
) -> Vec<&'static str> {
    let mut out = Vec::new();
    let mut cur = Some(id);
    while let Some(node) = cur {
        if let Some(name) = tree.widget_type_name(node) {
            out.push(name);
        }
        cur = tree.parent(node);
    }
    out
}

/// Enter on a row of the rail takes the reader into that row's page, onto its
/// first setting. Focus used to stay on the row, so a reader moving by keyboard
/// had no way to tell that the page beside the rail was the one to read.
///
/// A nested page, so its breadcrumb has a link in it: the first Tab stop of the
/// page must be a setting, not that link back up to the page's parent.
#[test]
fn enter_on_a_row_puts_the_reader_on_its_pages_first_setting() {
    let app_ctx = std::rc::Rc::new(frontend::AppContext::new());
    let mut tree = crate::test_support::tree_with_settings(&app_ctx);
    let panel = SettingsPanel::without_project();
    panel.selected_pane.set(Pane::SceneTypography);
    let root = tree.add(panel);
    let proposal = SizeProposal::exact(CARD_W, CARD_H);
    tree.layout(proposal);

    let mut all = Vec::new();
    subtree(&tree, root, &mut all);
    let search = all
        .iter()
        .copied()
        .find(|id| {
            tree.widget_type_name(*id)
                .is_some_and(|n| n.contains("SearchField"))
        })
        .expect("the rail has a search field");
    let field = *tree
        .tab_stops_within(search)
        .first()
        .expect("the search field is a Tab stop");
    tree.focus(field);
    // From the search field, Tab reaches the rail, on the row of the open page.
    tree.press_key(Key::Tab, Modifiers::NONE);
    let row = tree.focused().expect("Tab moved the focus");
    assert!(
        ancestor_type_names(&tree, row)
            .iter()
            .any(|n| n.contains("TreeView")),
        "precondition: Tab from the search field lands in the rail"
    );

    tree.press_key(Key::Enter, Modifiers::NONE);
    tree.layout(proposal);

    let landed = tree.focused().expect("Enter left the focus somewhere");
    let chain = ancestor_type_names(&tree, landed);
    assert!(
        chain.iter().any(|n| n.contains("Switcher")),
        "the reader must be in the page, not left on the row: {chain:?}"
    );
    assert!(
        !chain.iter().any(|n| n.contains("Breadcrumb")),
        "the page's first stop must be a setting, not the breadcrumb's link: {chain:?}"
    );
}

/// Opened *at* a page (Help ▸ Keyboard shortcuts), Settings puts the reader on that
/// page's first control once it is mounted; opened in general (Ctrl+,), it starts in
/// the rail's search field. The modal focuses the hint as it is, so naming the pages
/// there left the focus on their container, and Tab then skipped the page.
#[test]
fn a_window_opened_at_a_page_starts_in_it_and_a_general_one_in_the_search() {
    let app_ctx = std::rc::Rc::new(frontend::AppContext::new());
    let proposal = SizeProposal::exact(CARD_W, CARD_H);

    let mut tree = crate::test_support::tree_with_settings(&app_ctx);
    let root = tree.add(SettingsPanel::without_project_at(Pane::Keymap));
    let hint = tree
        .widget_initial_focus_hint(root)
        .and_then(|id| tree.widget_type_name(id))
        .unwrap_or("none");
    assert!(
        hint.contains("SearchField"),
        "the modal's own first focus stays a real control, not {hint}"
    );
    settle(&mut tree, proposal);
    focus_lands_in_the_page(&tree).unwrap();

    let mut tree = crate::test_support::tree_with_settings(&app_ctx);
    let root = tree.add(SettingsPanel::without_project());
    settle(&mut tree, proposal);
    let general = tree
        .widget_initial_focus_hint(root)
        .and_then(|id| tree.widget_type_name(id))
        .unwrap_or("none");
    assert!(
        general.contains("SearchField"),
        "Settings opened in general must start in the search field, not in {general}"
    );
    assert!(
        tree.focused().is_none_or(|f| !ancestor_type_names(&tree, f)
            .iter()
            .any(|n| n.contains("PageRoot"))),
        "and nothing moves it into a page"
    );
}

/// The page a jump lands on gets the focus, by whichever door the reader took. Mounted
/// pages are entered once the layout shows them; a page shown for the first time
/// enters itself as it is mounted. Focus used to stay on what was activated: on a
/// crumb or a link, a control of the page being put away, and it went with it.
fn focus_lands_in_the_page(tree: &teksilo::core::widget_tree::WidgetTree) -> Result<(), String> {
    let landed = tree.focused().ok_or("the focus is on nothing")?;
    let chain = ancestor_type_names(tree, landed);
    if !chain.iter().any(|n| n.contains("PageRoot")) {
        return Err(format!("not in a page: {chain:?}"));
    }
    if chain.iter().any(|n| n.contains("Breadcrumb")) {
        return Err(format!("on the breadcrumb, not a setting: {chain:?}"));
    }
    Ok(())
}

/// What the app loop does between two events: lay out, run what was queued for after
/// mounting, lay out again.
fn settle(tree: &mut teksilo::core::widget_tree::WidgetTree, proposal: SizeProposal) {
    tree.layout(proposal);
    tree.run_mount_actions(&mut teksilo::core::NoopWindowOps);
    tree.layout(proposal);
}

/// A tree row's `TreeItemWrapper` whose subtree carries `label`.
fn row_labelled(
    tree: &teksilo::core::widget_tree::WidgetTree,
    root: WidgetId,
    label: &str,
) -> WidgetId {
    let mut all = Vec::new();
    subtree(tree, root, &mut all);
    let named = tree.find_by_label(label);
    all.into_iter()
        .filter(|id| {
            tree.widget_type_name(*id)
                .is_some_and(|n| n.contains("TreeItemWrapper"))
        })
        .find(|id| {
            let mut sub = Vec::new();
            subtree(tree, *id, &mut sub);
            sub.into_iter().any(|w| Some(w) == named)
        })
        .unwrap_or_else(|| panic!("no row labelled {label:?}"))
}

/// An assistive technology's click on a row not selected yet selects and activates it
/// in one event, before the page is on screen. The reader lands in that page.
#[test]
fn a_click_on_a_row_not_yet_selected_lands_in_its_page() {
    let app_ctx = std::rc::Rc::new(frontend::AppContext::new());
    let mut tree = crate::test_support::tree_with_settings(&app_ctx);
    let panel = SettingsPanel::without_project();
    panel.selected_pane.set(Pane::SceneTypography);
    let root = tree.add(panel);
    let proposal = SizeProposal::exact(CARD_W, CARD_H);
    tree.layout(proposal);

    let target = row_labelled(&tree, root, &Pane::SynopsisTypography.label().resolve_now());
    tree.focus(target);
    tree.dispatch_event(teksilo::core::event::WidgetEvent::AccessAction {
        action: teksilo::core::accesskit::Action::Click,
        target: Some(target),
        target_node: teksilo::core::accessibility::widget_id_to_node_id(target),
        data: None,
    });
    settle(&mut tree, proposal);

    focus_lands_in_the_page(&tree).unwrap();
}

/// A crumb takes the reader into the page it names, both to a page already shown
/// once and to one never mounted before.
#[test]
fn a_crumb_lands_in_the_page_it_names() {
    let app_ctx = std::rc::Rc::new(frontend::AppContext::new());
    let mut tree = crate::test_support::tree_with_settings(&app_ctx);
    let panel = SettingsPanel::without_project();
    panel.selected_pane.set(Pane::SceneTypography);
    let root = tree.add(panel);
    let proposal = SizeProposal::exact(CARD_W, CARD_H);
    tree.layout(proposal);

    // Scene's crumbs read "Editor › Typography › Scene"; Typography's page has never
    // been shown in this window.
    let typography = Pane::Group(GroupKind::Typography).label().resolve_now();
    let mut all = Vec::new();
    subtree(&tree, root, &mut all);
    let crumb = all
        .into_iter()
        .find(|id| {
            tree.widget_type_name(*id)
                .is_some_and(|n| n.contains("BreadcrumbSegment"))
                && tree.find_by_label(&typography).is_some_and(|w| {
                    let mut sub = Vec::new();
                    subtree(&tree, *id, &mut sub);
                    sub.contains(&w)
                })
        })
        .expect("the Typography crumb above Scene");
    tree.focus(crumb);
    tree.press_key(Key::Enter, Modifiers::NONE);
    settle(&mut tree, proposal);

    focus_lands_in_the_page(&tree).unwrap();
}

/// The names a screen reader hears for the list rows of one Settings page, sorted.
#[cfg(feature = "mocks")]
fn row_names_on_page(
    app_ctx: &Rc<frontend::AppContext>,
    build: impl FnMut(&mut BuildContext) -> Box<dyn Widget> + 'static,
) -> Vec<String> {
    let mut tree = crate::test_support::tree_with_settings(app_ctx);
    tree.add_boxed(Box::new(crate::test_support::PaneHost::new(build)));
    // Tall enough for every fabricated row to be realised: a virtualised list emits
    // nodes only for the rows it has built.
    tree.layout(SizeProposal::exact(900.0, 4000.0));
    let mut names = crate::test_support::list_row_names(&mut tree);
    names.sort();
    names
}

/// **A list row says what it holds.** A screen reader moving down one of Settings'
/// editable lists hears each row's name, and a row is named after its first named
/// control unless it names itself. A tag read as its colour ("#C0392B"), a status rung as
/// its ordinal, and every dictionary word and every text replacement as its field's label,
/// the same word on every row.
#[cfg(feature = "mocks")]
#[test]
fn every_editable_list_row_is_named_after_what_it_holds() {
    use crate::app_ids::AppIds;
    use crate::models::{
        DictWordListModel, TextReplacementRuleListModel, WorkNoteTemplatesListModel,
    };
    use crate::note_templates::NoteTemplatesViewModel;
    use crate::singles::{SingleDictWord, SingleWork};
    use crate::spellcheck::UserDictionaryViewModel;
    use crate::statuses::StatusesViewModel;
    use crate::tags::TagsViewModel;

    fn sorted(mut names: Vec<String>) -> Vec<String> {
        names.sort();
        names
    }

    crate::test_support::with_real_messages(|| {
        let app_ctx = Rc::new(frontend::AppContext::new());
        let ids = AppIds::new();
        let templates = NoteTemplatesViewModel::new(
            WorkNoteTemplatesListModel::new(app_ctx.clone(), ids.clone()),
            ids.clone(),
        );

        let tags = TagsViewModel::detached(app_ctx.clone(), ids.clone());
        let expected = sorted(tags.rows().into_iter().map(|r| r.name).collect());
        assert!(!expected.is_empty(), "the mocks fabricate tags");
        let (vm, t) = (tags.clone(), templates.clone());
        assert_eq!(
            row_names_on_page(&app_ctx, move |ctx| Box::new(
                super::panes::work_tags::work_tags_pane(
                    ctx,
                    &super::search::PageIndex::detached(Pane::WorkTags),
                    &vm,
                    &t
                )
            )),
            expected,
            "Tags"
        );

        let statuses = StatusesViewModel::new(app_ctx.clone(), ids.clone());
        let expected = sorted(statuses.ladder().into_iter().map(|r| r.name).collect());
        assert!(!expected.is_empty(), "the mocks fabricate a ladder");
        assert_eq!(
            row_names_on_page(&app_ctx, move |ctx| Box::new(
                super::panes::work_statuses::work_statuses_pane(
                    ctx,
                    &super::search::PageIndex::detached(Pane::WorkStatuses),
                    &statuses
                )
            )),
            expected,
            "Statuses"
        );

        let expected = sorted(templates.rows().into_iter().map(|r| r.name).collect());
        assert!(!expected.is_empty(), "the mocks fabricate templates");
        assert_eq!(
            row_names_on_page(&app_ctx, move |ctx| Box::new(
                super::panes::work_templates::work_templates_pane(
                    ctx,
                    &super::search::PageIndex::detached(Pane::WorkTemplates),
                    &templates
                )
            )),
            expected,
            "Note templates"
        );

        let dictionary = UserDictionaryViewModel::new(
            DictWordListModel::new(app_ctx.clone(), ids.clone()),
            SingleDictWord::new(app_ctx.clone()),
            ids.clone(),
        );
        let expected = sorted(dictionary.words().into_iter().map(|r| r.word).collect());
        assert!(!expected.is_empty(), "the mocks fabricate words");
        assert_eq!(
            row_names_on_page(&app_ctx, move |ctx| Box::new(
                super::panes::user_dictionary::user_dictionary_pane(
                    ctx,
                    &dictionary,
                    &super::search::PageIndex::detached(Pane::WorkDictionary)
                )
            )),
            expected,
            "User dictionary"
        );

        let work = SingleWork::new(app_ctx.clone());
        work.set_custom_replacement_rules_enabled(true);
        let rules = TextReplacementRulesViewModel::new(
            TextReplacementRuleListModel::new(app_ctx.clone(), ids.clone()),
            work,
            ids,
        );
        let expected = sorted(
            rules
                .rows()
                .into_iter()
                .map(|r| format!("\"{}\" becomes \"{}\"", r.trigger, r.replacement))
                .collect(),
        );
        assert!(!expected.is_empty(), "the mocks fabricate rules");
        assert_eq!(
            row_names_on_page(&app_ctx, move |ctx| Box::new(
                super::panes::text_replacements::text_replacements_pane(
                    ctx,
                    &super::search::PageIndex::detached(Pane::WorkTextReplacements),
                    &rules
                )
            )),
            expected,
            "Text replacements"
        );
    });
}

/// The French name of a rule row carries both of its words: `tr!` checks a key's
/// arguments against `en-US` only, so a French message naming the wrong variable would
/// compile and read a placeholder instead of the writer's shorthand.
#[test]
fn a_rule_rows_name_carries_both_words_in_french() {
    crate::test_support::with_shipped_messages("fr-FR", || {
        let name = tr!(settings_text_repl_row_name(
            trigger = "stp".to_string(),
            replacement = "s’il te plaît".to_string()
        ))
        .resolve_now();
        assert!(
            name.contains("stp") && name.contains("s’il te plaît"),
            "{name}"
        );
    });
}

/// Builds one Settings page, as Settings builds it.
#[cfg(feature = "mocks")]
type PageBuild = Box<dyn FnMut(&mut BuildContext) -> Box<dyn Widget>>;

/// The five Settings pages whose lists hold small forms, each with its name.
#[cfg(feature = "mocks")]
fn editable_list_pages(app_ctx: &Rc<frontend::AppContext>) -> Vec<(&'static str, PageBuild)> {
    use crate::app_ids::AppIds;
    use crate::models::{
        DictWordListModel, TextReplacementRuleListModel, WorkNoteTemplatesListModel,
    };
    use crate::note_templates::NoteTemplatesViewModel;
    use crate::singles::{SingleDictWord, SingleWork};
    use crate::spellcheck::UserDictionaryViewModel;
    use crate::statuses::StatusesViewModel;
    use crate::tags::TagsViewModel;

    let ids = AppIds::new();
    let templates = NoteTemplatesViewModel::new(
        WorkNoteTemplatesListModel::new(app_ctx.clone(), ids.clone()),
        ids.clone(),
    );
    let tags = TagsViewModel::detached(app_ctx.clone(), ids.clone());
    let statuses = StatusesViewModel::new(app_ctx.clone(), ids.clone());
    let dictionary = UserDictionaryViewModel::new(
        DictWordListModel::new(app_ctx.clone(), ids.clone()),
        SingleDictWord::new(app_ctx.clone()),
        ids.clone(),
    );
    let work = SingleWork::new(app_ctx.clone());
    work.set_custom_replacement_rules_enabled(true);
    let rules = TextReplacementRulesViewModel::new(
        TextReplacementRuleListModel::new(app_ctx.clone(), ids.clone()),
        work,
        ids,
    );
    let t = templates.clone();
    vec![
        (
            "Tags",
            Box::new(move |ctx: &mut BuildContext| {
                Box::new(super::panes::work_tags::work_tags_pane(
                    ctx,
                    &super::search::PageIndex::detached(Pane::WorkTags),
                    &tags,
                    &t,
                )) as Box<dyn Widget>
            }),
        ),
        (
            "Statuses",
            Box::new(move |ctx: &mut BuildContext| {
                Box::new(super::panes::work_statuses::work_statuses_pane(
                    ctx,
                    &super::search::PageIndex::detached(Pane::WorkStatuses),
                    &statuses,
                )) as Box<dyn Widget>
            }),
        ),
        (
            "Note templates",
            Box::new(move |ctx: &mut BuildContext| {
                Box::new(super::panes::work_templates::work_templates_pane(
                    ctx,
                    &super::search::PageIndex::detached(Pane::WorkTemplates),
                    &templates,
                )) as Box<dyn Widget>
            }),
        ),
        (
            "User dictionary",
            Box::new(move |ctx: &mut BuildContext| {
                Box::new(super::panes::user_dictionary::user_dictionary_pane(
                    ctx,
                    &dictionary,
                    &super::search::PageIndex::detached(Pane::WorkDictionary),
                )) as Box<dyn Widget>
            }),
        ),
        (
            "Text replacements",
            Box::new(move |ctx: &mut BuildContext| {
                Box::new(super::panes::text_replacements::text_replacements_pane(
                    ctx,
                    &super::search::PageIndex::detached(Pane::WorkTextReplacements),
                    &rules,
                )) as Box<dyn Widget>
            }),
        ),
    ]
}

/// **F2 takes the keyboard into a list row's fields**, and Tab then stays among
/// them. Teksilo kept every row out of the Tab order, so a tag's name, a rung's
/// category or a rule's replacement could only be reached with the mouse.
#[cfg(feature = "mocks")]
#[test]
fn f2_takes_the_keyboard_into_a_list_rows_fields() {
    fn under_a_row(tree: &teksilo::core::widget_tree::WidgetTree, id: WidgetId) -> bool {
        ancestor_type_names(tree, id)
            .iter()
            .any(|n| n.contains("ListItemWrapper"))
    }
    fn first_list(tree: &teksilo::core::widget_tree::WidgetTree, id: WidgetId) -> Option<WidgetId> {
        if tree
            .widget_type_name(id)
            .is_some_and(|n| n.contains("list_view::ListView<"))
        {
            return Some(id);
        }
        tree.children(id)
            .into_iter()
            .find_map(|c| first_list(tree, c))
    }

    let app_ctx = Rc::new(frontend::AppContext::new());
    for (page, build) in editable_list_pages(&app_ctx) {
        let mut tree = crate::test_support::tree_with_settings(&app_ctx);
        let root = tree.add_boxed(Box::new(crate::test_support::PaneHost::new(build)));
        let proposal = SizeProposal::exact(900.0, 4000.0);
        tree.layout(proposal);
        let list = first_list(&tree, root).unwrap_or_else(|| panic!("{page}: no list"));
        tree.focus(list);
        settle(&mut tree, proposal);
        tree.press_key(Key::F2, Modifiers::NONE);
        settle(&mut tree, proposal);
        let inside = tree
            .focused()
            .unwrap_or_else(|| panic!("{page}: focus on nothing"));
        assert!(
            under_a_row(&tree, inside),
            "{page}: F2 left the focus outside the rows"
        );
        tree.press_key(Key::Tab, Modifiers::NONE);
        settle(&mut tree, proposal);
        let next = tree
            .focused()
            .unwrap_or_else(|| panic!("{page}: Tab lost the focus"));
        assert!(under_a_row(&tree, next), "{page}: Tab left the row");
    }
}

/// After "Add word", the keyboard is back in the add field, ready for the next word.
/// It was left on the button, which disables itself once the field is empty: a screen
/// reader said "unavailable", and Tab then jumped out of the page.
#[cfg(feature = "mocks")]
#[test]
fn after_adding_a_word_the_keyboard_is_back_in_the_field() {
    let app_ctx = Rc::new(frontend::AppContext::new());
    let (_, build) = editable_list_pages(&app_ctx)
        .into_iter()
        .find(|(page, _)| *page == "User dictionary")
        .expect("the dictionary page");
    crate::test_support::with_real_messages(|| {
        let mut tree = crate::test_support::tree_with_settings(&app_ctx);
        tree.add_boxed(Box::new(crate::test_support::PaneHost::new(build)));
        let proposal = SizeProposal::exact(900.0, 2000.0);
        tree.layout(proposal);
        let field = tree.find_by_label("Add a word").expect("the add field");
        tree.focus(field);
        let typing = tree.focused().expect("the field takes the focus");
        tree.type_text(typing, "Kerguelen");
        settle(&mut tree, proposal);
        let add = tree.find_by_label("Add word").expect("the add button");
        tree.focus(add);
        assert_eq!(tree.focused(), Some(add), "the button holds the keyboard");
        tree.press_key(Key::Enter, Modifiers::NONE);
        settle(&mut tree, proposal);
        let now = tree.focused().expect("focus on something");
        assert!(
            now == field || tree.is_descendant_of(now, field),
            "the keyboard is in the add field again"
        );
    });
}

/// Each list page fits a Settings window opened in a window about 1,000 px wide, whose
/// pages get about 640 px: the Templates page's toolbar made it wider, and the page
/// scrolled sideways, cutting off the start of its lines.
#[cfg(feature = "mocks")]
#[test]
fn every_list_page_fits_a_narrow_settings_window() {
    fn right_edge(tree: &teksilo::core::widget_tree::WidgetTree, id: WidgetId) -> f32 {
        let b = tree.bounds(id);
        tree.children(id)
            .into_iter()
            .map(|c| right_edge(tree, c))
            .fold(b.x + b.width, f32::max)
    }
    let app_ctx = Rc::new(frontend::AppContext::new());
    for (page, build) in editable_list_pages(&app_ctx) {
        crate::test_support::with_real_messages(|| {
            let mut tree = crate::test_support::tree_with_settings(&app_ctx);
            let root = tree.add_boxed(Box::new(crate::test_support::PaneHost::new(build)));
            let width = 640.0;
            tree.layout(SizeProposal::exact(width, 1500.0));
            let edge = right_edge(&tree, root);
            assert!(
                edge <= width + 0.5,
                "{page} is {edge:.0} px wide in {width} px"
            );
        });
    }
}

/// **The scratchpad has a typography page of its own, in the Typography group, found by
/// search and reopened on.**
///
/// Its page title, its description and the fields that repeat on every typography page
/// ("Scratchpad — Size") each have to lead to it, and its id is what "reopen Settings on
/// the page visited last" stores, so it must be stable and survive a restart.
#[test]
fn the_scratchpad_page_is_in_the_typography_group_searchable_and_reopened_on() {
    assert_eq!(Pane::ScratchpadTypography.id(), "scratchpad-typography");
    let spec = tree_spec(false, &[]);
    assert!(
        children_of(&spec, Pane::Group(GroupKind::Typography))
            .contains(&Pane::ScratchpadTypography),
        "the scratchpad page is not under Editor > Typography"
    );

    let index = built_index();
    let page = tr!(settings_page_scratchpad()).resolve_now();
    assert_eq!(page, "Scratchpad");
    assert!(
        finds(&index, &page, Pane::ScratchpadTypography, &page),
        "searching for the page's own name must land on it"
    );
    for field in [
        tr!(settings_field_size()).resolve_now(),
        tr!(settings_field_typeface()).resolve_now(),
        tr!(settings_justify_new_text()).resolve_now(),
    ] {
        assert!(
            finds(
                &index,
                &format!("{page} {field}"),
                Pane::ScratchpadTypography,
                &field
            ),
            "'{field}' on the scratchpad page is not searchable"
        );
    }

    let store = crate::test_support::temp_settings_store();
    let (selected, tree) = open_settings(&store, SettingsPanel::without_project());
    selected.set(Pane::ScratchpadTypography);
    let last = store.signal(crate::SETTINGS_LAST_PAGE_KEY, String::new());
    assert_eq!(last.get(), "scratchpad-typography");
    drop(tree);
    let (selected, _tree) = open_settings(&store, SettingsPanel::without_project());
    assert_eq!(selected.get(), Pane::ScratchpadTypography);
}

/// The radio button (a `SegmentedControl` cell) whose accessible label is `label`,
/// anywhere in `tree`.
fn radio_labelled(tree: &teksilo::core::widget_tree::WidgetTree, label: &str) -> Option<WidgetId> {
    let mut all = Vec::new();
    for root in tree.roots() {
        subtree(tree, root, &mut all);
    }
    all.into_iter().find(|id| {
        let node = tree.accessibility_node(*id);
        node.role() == teksilo::core::accesskit::Role::RadioButton && node.name() == Some(label)
    })
}

/// **The Synopsis page offers the synopsis's text color, and picking a segment sets
/// it.** The other typography pages have no such row: they dress texts that are never
/// dimmed.
#[test]
fn the_synopsis_page_sets_the_synopsis_text_color() {
    crate::test_support::with_real_messages(|| {
        let store = crate::test_support::temp_settings_store();
        let ink = store.signal(
            crate::SYNOPSIS_TEXT_COLOR_KEY,
            crate::shared::SynopsisInk::default(),
        );
        let panel = SettingsPanel::without_project();
        panel.selected_pane.set(Pane::SynopsisTypography);
        let (_, mut tree) = open_settings(&store, panel);
        settle(&mut tree, SizeProposal::exact(CARD_W, CARD_H));

        let normal = tr!(settings_synopsis_ink_normal()).resolve_now();
        let dimmed = tr!(settings_synopsis_ink_dimmed()).resolve_now();
        assert!(
            radio_labelled(&tree, &dimmed).is_some(),
            "the Synopsis page has no Dimmed segment"
        );
        let Some(target) = radio_labelled(&tree, &normal) else {
            panic!("the Synopsis page has no Normal segment");
        };
        crate::test_support::click(&mut tree, target);
        settle(&mut tree, SizeProposal::exact(CARD_W, CARD_H));
        assert_eq!(ink.get(), crate::shared::SynopsisInk::Normal);

        // Reset puts the segment back too: the control follows the stored value.
        SettingsViewModel::new(&store).reset_editor_defaults();
        settle(&mut tree, SizeProposal::exact(CARD_W, CARD_H));
        assert_eq!(ink.get(), crate::shared::SynopsisInk::Dimmed);
        let Some(dimmed_cell) = radio_labelled(&tree, &dimmed) else {
            panic!("the Dimmed segment went away");
        };
        assert!(
            tree.accessibility_node(dimmed_cell).is_toggled(),
            "after Reset the control still shows Normal"
        );

        for pane in [
            Pane::SceneTypography,
            Pane::NotesTypography,
            Pane::ScratchpadTypography,
        ] {
            let panel = SettingsPanel::without_project();
            panel.selected_pane.set(pane);
            let (_, mut tree) = open_settings(&store, panel);
            settle(&mut tree, SizeProposal::exact(CARD_W, CARD_H));
            assert!(
                radio_labelled(&tree, &dimmed).is_none(),
                "{pane:?} offers a text color it does not apply"
            );
        }
    });
}

/// "Synopsis text color" finds the field on the Synopsis page.
#[test]
fn the_synopsis_text_color_is_searchable() {
    let index = built_index();
    let page = tr!(settings_page_synopsis()).resolve_now();
    let field = tr!(settings_synopsis_ink()).resolve_now();
    assert!(
        finds(
            &index,
            &format!("{page} {field}"),
            Pane::SynopsisTypography,
            &field
        ),
        "'{field}' on the synopsis page is not searchable"
    );
}

// ── The search guard: every text a page shows is recorded, every hit lands ──────
//
// The settings search has no list of its own: each page records what it shows
// as it builds it (`search::PageIndex`). These tests mount the real window,
// show every page in turn, and read back what accessibility exposes, which is
// what a reader sees and what a screen reader says. A text shown and not
// recorded is a word the search field cannot find; a recorded text whose
// anchor is nowhere on its page is a hit that leads to the top of the page.

/// The app-level view-models the real process registers and a test tree does
/// not. Without them five pages are an empty placeholder and prove nothing.
struct AppLevel {
    dictionaries: crate::spellcheck::DictionariesViewModel,
    styles: crate::export::ExportStylesViewModel,
    paratext: crate::export::ParatextPresetsViewModel,
    themes: crate::themes::ThemesViewModel,
    backup: crate::backup::BackupSettingsViewModel,
    /// A theme of the writer's, by name: only such a theme opens the editor.
    theme_copy: String,
}

impl AppLevel {
    /// The libraries as a fresh install has them, plus one theme and one
    /// export style of the writer's: the shipped ones are read-only, and only
    /// the writer's own open the editors whose texts the guard must read.
    fn new() -> Self {
        let dictionary_settings = crate::models::DictionarySettingsService::in_memory_default();
        let themes = crate::themes::ThemesViewModel::detached();
        let theme_copy = themes
            .theme(crate::themes::builtins::DARK_ID)
            .and_then(|dark| themes.duplicate(&dark, "copy"))
            .expect("a copy of a shipped theme")
            .name;
        let styles = crate::export::ExportStylesViewModel::new(
            crate::models::ExportStylesService::in_memory_default(),
        );
        if styles.user_presets().is_empty() {
            let base = styles
                .builtin_presets()
                .into_iter()
                .next()
                .expect("a built-in style");
            styles
                .duplicate(&base, "copy")
                .expect("a copy of a built-in style");
        }
        Self {
            dictionaries: crate::spellcheck::DictionariesViewModel::new(
                dictionary_settings.clone(),
                crate::models::InstalledDictionariesModel::new(dictionary_settings),
            ),
            styles,
            paratext: crate::export::ParatextPresetsViewModel::new(
                crate::models::ParatextPresetsService::in_memory_default(),
            ),
            themes,
            backup: crate::backup::BackupSettingsViewModel::new(
                crate::models::BackupSettingsService::in_memory_default(),
            ),
            theme_copy,
        }
    }

    /// Open, on `pane`, the part shown only for a chosen item: the theme
    /// editor (a click on the writer's theme) and the export style editor (its
    /// Edit button). The other pages show everything they have at once.
    fn open_an_item(&self, tree: &mut teksilo::core::widget_tree::WidgetTree, pane: Pane) {
        match pane {
            Pane::Themes => click_row_named(tree, &self.theme_copy),
            Pane::ExportFormats => {
                if let Some(edit) = tree.find_by_label(&tr!(settings_styles_edit()).resolve_now()) {
                    crate::test_support::click(tree, edit);
                }
            }
            _ => {}
        }
    }

    /// A tree's app state holding all of them, the settings store and an empty
    /// notification archive (without which the Notifications page is a
    /// placeholder too).
    fn tree(
        &self,
        app_ctx: &Rc<frontend::AppContext>,
        store: &teksilo::settings::SettingsStore,
    ) -> teksilo::core::widget_tree::WidgetTree {
        use std::any::{Any, TypeId};
        fn put<T: 'static>(state: &mut HashMap<TypeId, Box<dyn Any>>, value: T) {
            state.insert(TypeId::of::<T>(), Box::new(value));
        }
        let mut state: HashMap<TypeId, Box<dyn Any>> = HashMap::new();
        put(&mut state, store.clone());
        put(&mut state, self.dictionaries.clone());
        put(&mut state, self.styles.clone());
        put(&mut state, self.paratext.clone());
        put(&mut state, self.themes.clone());
        put(&mut state, self.backup.clone());
        put(
            &mut state,
            Rc::new(teksilo::widgets::NotificationArchiveModel::in_memory()),
        );
        crate::test_support::tree_with_app_state(app_ctx, state)
    }

    /// What these libraries hold, by the names their pages show: the themes,
    /// the export styles and their typefaces, the paratext presets, the
    /// dictionaries found on this machine and their language codes.
    fn data(&self) -> Vec<String> {
        let mut data: Vec<String> = Vec::new();
        for theme in self.themes.all_themes() {
            data.push(theme.display_name().resolve_now());
        }
        for style in self.styles.all_presets() {
            data.push(style.name);
            data.push(style.font_family);
        }
        for row in self.paratext.rows() {
            data.extend(row.preset.map(|preset| preset.name));
        }
        let installed = self.dictionaries.installed_model().list_model();
        for i in 0..installed.len() {
            installed.with_item(i, |row| {
                data.push(row.display_name.clone());
                data.push(row.id.clone());
            });
        }
        data
    }
}

/// What a project holds, by the names its pages show: its tags and their
/// colours, its statuses, templates, words, text replacements and resources.
fn project_data(session: &crate::sessions::WorkSession) -> Vec<String> {
    let mut data: Vec<String> = Vec::new();
    for tag in session.tags.rows() {
        data.push(tag.name);
        data.push(tag.color);
    }
    data.extend(session.statuses.ladder().into_iter().map(|rung| rung.name));
    data.extend(session.note_templates.rows().into_iter().map(|t| t.name));
    data.extend(session.user_dictionary.words().into_iter().map(|w| w.word));
    for rule in session.text_replacements.rows() {
        data.push(rule.trigger);
        data.push(rule.replacement);
    }
    for resource in session.resources.model().all() {
        data.push(resource.title.clone());
        data.push(resource.display_name().to_string());
        data.push(resource.location.clone());
        if let Some(extension) = std::path::Path::new(&resource.file_name).extension() {
            data.push(extension.to_string_lossy().into_owned());
        }
    }
    data.retain(|d| !d.trim().is_empty());
    data
}

/// Click the list row named `name`, as a screen reader's click does.
fn click_row_named(tree: &mut teksilo::core::widget_tree::WidgetTree, name: &str) {
    use teksilo::core::accessibility::node_id_to_widget_id_maybe;
    use teksilo::core::accesskit::Role;
    let row = tree
        .sync_accessibility()
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::ListBoxOption && node.label() == Some(name))
        .and_then(|(id, _)| node_id_to_widget_id_maybe(*id));
    let Some(target) = row else {
        return;
    };
    tree.dispatch_event(teksilo::core::event::WidgetEvent::AccessAction {
        action: teksilo::core::accesskit::Action::Click,
        target: Some(target),
        target_node: teksilo::core::accessibility::widget_id_to_node_id(target),
        data: None,
    });
}

/// One text a page shows, and what shows it.
struct Shown {
    text: String,
    role: teksilo::core::accesskit::Role,
    /// The type names of the widget that exposes it and of every widget
    /// above it, innermost first. Empty for a node a widget emits for a part
    /// of itself.
    chain: Vec<&'static str>,
}

impl Shown {
    /// Whether a widget named `leaf` (its type name without path or generics)
    /// shows this text or holds what does.
    fn inside(&self, leaf: &str) -> bool {
        self.chain.iter().any(|name| type_leaf(name) == leaf)
    }
}

/// `teksilo_widgets::list::ListView<T>` → `ListView`.
fn type_leaf(name: &str) -> &str {
    let bare = name.split('<').next().unwrap_or(name);
    bare.rsplit("::").next().unwrap_or(bare)
}

/// Every text accessibility exposes in `tree`: each node's name, description,
/// placeholder and tooltip, and the value of the roles whose value is text the
/// page shows (a label, a heading, the item a combo box or a radio group shows).
///
/// The value of an editable field is left out: it is what the reader typed. A
/// `TextRun` is left out too: it repeats the label it is a run of.
///
/// The accessibility walk does not clip to a scroll area's viewport, so a page
/// taller than the window is read whole. What it cannot read is a row a
/// virtualised list has not built; [`unbuilt_rows`] makes sure there is none.
fn shown_texts(tree: &mut teksilo::core::widget_tree::WidgetTree) -> Vec<Shown> {
    use teksilo::core::accessibility::node_id_to_widget_id_maybe;
    use teksilo::core::accesskit::Role;
    let update = tree.sync_accessibility();
    let mut out = Vec::new();
    for (node_id, node) in &update.nodes {
        let value = matches!(
            node.role(),
            Role::Label | Role::Paragraph | Role::Heading | Role::ComboBox | Role::RadioGroup
        )
        .then(|| node.value())
        .flatten();
        let chain = node_id_to_widget_id_maybe(*node_id)
            .map(|id| ancestor_type_names(tree, id))
            .unwrap_or_default();
        for text in [
            node.label(),
            node.description(),
            node.placeholder(),
            node.tooltip(),
            value,
        ]
        .into_iter()
        .flatten()
        {
            let text = text.trim();
            if !text.is_empty() {
                out.push(Shown {
                    text: text.to_string(),
                    role: node.role(),
                    chain: chain.clone(),
                });
            }
        }
    }
    out
}

/// The lists in `tree` that have not built every row, as "built of total".
///
/// A `ListView` builds only the rows its viewport shows, and says how many it
/// holds on its own node (`size_of_set`). The settings window's pages scroll as
/// a whole, and a list on them is measured at its full height, so every row is
/// built even in a card the window's size: this is what proves it, page by
/// page, rather than a taller layout taken on trust.
fn unbuilt_rows(tree: &mut teksilo::core::widget_tree::WidgetTree) -> Vec<String> {
    use teksilo::core::accesskit::{NodeId, Role};
    let update = tree.sync_accessibility();
    let nodes: HashMap<NodeId, &teksilo::core::accesskit::Node> =
        update.nodes.iter().map(|(id, node)| (*id, node)).collect();
    let mut out = Vec::new();
    for node in nodes.values().filter(|n| n.role() == Role::ListBox) {
        let Some(total) = node.size_of_set() else {
            continue;
        };
        let mut built = 0;
        let mut stack: Vec<NodeId> = node.children().to_vec();
        while let Some(id) = stack.pop() {
            if let Some(child) = nodes.get(&id) {
                if child.role() == Role::ListBoxOption {
                    built += 1;
                } else {
                    stack.extend(child.children());
                }
            }
        }
        if built < total {
            out.push(format!(
                "{:?} built {built} of its {total} rows",
                node.label().unwrap_or_default()
            ));
        }
    }
    out
}

/// Why a text shown need not be recorded, said by what shows it.
fn shown_by_the_framework(shown: &Shown) -> Option<&'static str> {
    use teksilo::core::accesskit::Role;
    // Teksilo widgets that draw texts of their own, from teksilo's catalogue
    // or from the data they are handed: the Keymap page's shortcut table, the
    // notification archive, the language and font pickers, the text scale
    // control, the colour editor (whose button is named after the colour).
    // The page records the setting they serve, not what they draw.
    const DRAWS_ITS_OWN: &[&str] = &[
        "ShortcutSettings",
        "NotificationLog",
        "LanguageSwitcher",
        "FontPicker",
        "TextScaleControl",
        "ColorEdit",
    ];
    if let Some(widget) = DRAWS_ITS_OWN.iter().find(|w| shown.inside(w)) {
        return Some(widget);
    }
    // An icon button of teksilo's own (`IconButton::more()`, `::clear()`), named
    // from teksilo's catalogue ("More actions").
    if shown.role == Role::Button
        && shown
            .chain
            .first()
            .is_some_and(|n| type_leaf(n) == "IconButton")
        && teksilo_icon_button_names().contains(&shown.text)
    {
        return Some("IconButton preset");
    }
    // A segmented control too narrow for its segments folds the rest behind a
    // button of its own, named in teksilo's catalogue ("More options").
    if shown.role == Role::Button && shown.inside("SegmentedControl") {
        return Some("SegmentedControl overflow");
    }
    // A list row's own node: its name is copied up from its content, whose own
    // nodes are read too, and its description is the list's keyboard hint
    // ("Press Enter to edit the row"), from teksilo's catalogue.
    if shown.role == Role::ListBoxOption
        && shown
            .chain
            .first()
            .is_some_and(|n| type_leaf(n) == "ListItemWrapper")
    {
        return Some("list row");
    }
    None
}

/// The names teksilo gives the icon buttons it presets, read off a tree that
/// holds one of each.
fn teksilo_icon_button_names() -> Vec<String> {
    use teksilo::widgets::IconButton;
    let mut tree = teksilo::core::widget_tree::WidgetTree::new();
    [IconButton::more(), IconButton::clear()]
        .into_iter()
        .filter_map(|button| {
            let id = tree.add(button);
            tree.accessibility_node(id).name().map(str::to_string)
        })
        .collect()
}

/// Whether `token` is a number as a page prints one: "24", "3.7", "1,024".
fn is_number(token: &str) -> bool {
    token.chars().next().is_some_and(|c| c.is_ascii_digit())
        && token
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
}

/// Why a text shown need not be recorded, said by the text itself.
fn not_the_pages_own(text: &str, data: &[String]) -> Option<&'static str> {
    // The window's own chrome, around every page: its title, the ✕ and its
    // tooltip, the rail's search field and its results list, the footer's two
    // buttons. None of it is a setting of the page shown.
    let chrome = [
        tr!(settings_title()),
        tr!(settings_close()),
        tr!(settings_search()),
        tr!(settings_search_results_list()),
        tr!(settings_reset()),
        tr!(settings_done()),
    ];
    if chrome.iter().any(|c| c.resolve_now() == text) {
        return Some("the window's chrome");
    }
    // Nothing a word could find: a number, a percentage.
    if !text.chars().any(char::is_alphabetic) {
        return Some("no letter");
    }
    // The rest is rule 4 of the brief: what changes at run time is not the
    // application's own text.
    //
    // A measure or a count: "24 px", "3.7 MB", "10 themes", "0 words". A
    // number and one word, the word being the unit or the thing counted.
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if let [number, unit] = tokens.as_slice()
        && is_number(number)
        && unit.chars().all(char::is_alphabetic)
    {
        return Some("a measure or a count");
    }
    // A sentence carrying a file size or a date: "Files stored in this
    // project: 21.3 MB", "oldest 2026-08-30".
    let size = tokens
        .windows(2)
        .any(|pair| is_number(pair[0]) && ["B", "KB", "MB", "GB", "TB"].contains(&pair[1]));
    let date = tokens.iter().any(|token| {
        let parts: Vec<&str> = token.split('-').collect();
        parts.len() == 3
            && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
            && parts.first().is_some_and(|p| p.len() == 4)
    });
    if size || date {
        return Some("a size or a date");
    }
    // The one count that says zero in words, the Templates page's ("No
    // templates"): a count all the same.
    if text == tr!(settings_templates_count(n = 0)).resolve_now() {
        return Some("a measure or a count");
    }
    // Where something is on disk or on the web.
    if std::path::Path::new(text).is_absolute() || text.contains("://") {
        return Some("a path or a link");
    }
    // The reader's items and the machine's, by name, or a sentence naming one
    // ("Delete \"Draft\"", "Delete the rule for teh"). A name of fewer than
    // four letters is taken only as a whole word of the sentence, so that "en"
    // does not excuse every sentence holding the two letters.
    let words: Vec<&str> = tokens
        .iter()
        .map(|t| t.trim_matches(|c: char| matches!(c, '"' | '“' | '”' | '«' | '»' | ',' | ':')))
        .collect();
    //
    // A longer name is taken where a sentence puts a name: in quotation marks,
    // or at its end. Anywhere else it is a word of the sentence that happens to
    // be a name too: "Light theme" is a label of the Appearance page, not the
    // theme called "Light", and has to be recorded like any label.
    let closing = |c: char| matches!(c, '"' | '”' | '»' | '.' | '…' | ')' | ' ');
    let quoted = |d: &str| {
        [('"', '"'), ('“', '”'), ('«', '»')]
            .iter()
            .any(|(open, close)| text.contains(&format!("{open}{d}{close}")))
    };
    if data.iter().any(|d| {
        text == d
            || (d.chars().count() >= 4
                && (quoted(d) || text.trim_end_matches(closing).ends_with(d.as_str())))
            || (d.chars().count() < 4 && words.contains(&d.as_str()))
    }) {
        return Some("the reader's or the machine's data");
    }
    None
}

/// The texts shown on `pane` that are neither recorded for it nor exempt, as
/// lines that say what shows them.
///
/// A page's name counts wherever it is shown: the rail and the breadcrumbs show
/// the names of pages other than the one open, and each is recorded on its own.
/// A parent's page shows its children's descriptions under their links, which
/// are recorded on the children, where a hit on them leads.
///
/// A row's second line joins its parts with " · " ("Light · used as the light
/// theme"): such a text is covered when each part is.
fn unrecorded_on(
    pane: Pane,
    shown: &[Shown],
    recorded: &[(Pane, super::search::Kind, String)],
    spec: &[Root],
    data: &[String],
) -> Vec<String> {
    use super::search::Kind;
    let children = children_of(spec, pane);
    let is_recorded = |text: &str| {
        recorded.iter().any(|(p, kind, t)| {
            t.trim() == text
                && (*p == pane
                    || *kind == Kind::Page
                    || (children.contains(p)
                        && p.description().is_some_and(|d| d.resolve_now() == *t)))
        })
    };
    let covered = |text: &str| {
        let whole = |t: &str| is_recorded(t) || not_the_pages_own(t, data).is_some();
        whole(text) || (text.contains(" · ") && text.split(" · ").all(whole))
    };
    let mut out: Vec<String> = Vec::new();
    for shown in shown {
        if covered(&shown.text) || shown_by_the_framework(shown).is_some() {
            continue;
        }
        let chain: Vec<&str> = shown.chain.iter().map(|n| type_leaf(n)).take(6).collect();
        let line = format!(
            "{:?} ({:?} in {})",
            shown.text,
            shown.role,
            chain.join(" < ")
        );
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

/// Recorded texts that are rightly not on screen when their page is: the hit
/// still leads to the page, at its top. Each with its reason.
///
/// Empty: every anchor lands in one of the states `check_pages` reads. A text
/// added here must say why no state of its page shows it.
const NOT_ON_SCREEN: &[(Pane, &str, &str)] = &[];

/// What shows a part of a page that is not simply there.
type Shower = Rc<dyn Fn()>;

/// The recorded texts of `pane` whose anchor nothing on the shown page holds,
/// as (kind, text) lines, each with what shows its part of the page if it said.
fn unanchored_on(
    tree: &teksilo::core::widget_tree::WidgetTree,
    pane: Pane,
    index: &super::search::SearchIndex,
) -> Vec<(String, Option<Shower>)> {
    let alive = |id: Option<WidgetId>| id.is_some_and(|id| tree.widget_type_name(id).is_some());
    let mut out: Vec<(String, Option<Shower>)> = Vec::new();
    for (p, kind, text, anchor) in index.recorded_anchors() {
        let landed = anchor.is_mounted() && (alive(anchor.control_id()) || alive(anchor.mark_id()));
        let excused = NOT_ON_SCREEN.iter().any(|(q, t, _)| *q == p && *t == text);
        let line = format!("{kind:?} {text:?} leads nowhere on its page");
        if p == pane && !landed && !excused && !out.iter().any(|(l, _)| *l == line) {
            out.push((line, anchor.shower()));
        }
    }
    out
}

/// What is wrong with the page shown now: lists that did not build every
/// row, then texts shown and not recorded. Adds each line once to `problems`.
fn read_page(
    tree: &mut teksilo::core::widget_tree::WidgetTree,
    pane: Pane,
    index: &super::search::SearchIndex,
    spec: &[Root],
    data: &[String],
    problems: &mut Vec<String>,
) {
    let shown = shown_texts(tree);
    for line in unbuilt_rows(tree).into_iter().chain(unrecorded_on(
        pane,
        &shown,
        &index.recorded(),
        spec,
        data,
    )) {
        if !problems.contains(&line) {
            problems.push(line);
        }
    }
}

/// Mount `panel`, show each page of `spec` in turn, and say every text shown and
/// not recorded, every recorded text that leads nowhere, and every list that
/// did not build all its rows, as "page: what" lines.
///
/// A page is read as it opens, then once `open` has chosen an item on it (an
/// editor shown only for a chosen item), then once per part a recorded text
/// says it is shown by (`Group::shown_by`: the second tab of that editor),
/// each part shown the way a hit shows it. A text is checked in every state;
/// a recorded text leads somewhere if it does in any.
fn check_pages(
    tree: &mut teksilo::core::widget_tree::WidgetTree,
    panel: SettingsPanel,
    spec: &[Root],
    data: &[String],
    open: &dyn Fn(&mut teksilo::core::widget_tree::WidgetTree, Pane),
) -> Vec<String> {
    let selected = panel.selected_pane.clone();
    let found = panel.found.clone();
    tree.add(panel);
    let proposal = SizeProposal::exact(CARD_W, CARD_H);
    settle(tree, proposal);
    let Some(index) = found.borrow().clone() else {
        return vec!["the panel was not built".to_string()];
    };
    // Everything is recorded as the window is built. A text recorded later (in
    // a widget's `build`, an effect, a row) is not found until its page has
    // been shown, and is recorded again each time it is rebuilt.
    let at_first = index.recorded();
    let mut failures = Vec::new();
    for pane in all_panes(spec) {
        selected.set(pane);
        settle(tree, proposal);
        let mut problems = Vec::new();
        read_page(tree, pane, &index, spec, data, &mut problems);
        let mut pending = unanchored_on(tree, pane, &index);

        open(tree, pane);
        settle(tree, proposal);
        read_page(tree, pane, &index, spec, data, &mut problems);
        let now = unanchored_on(tree, pane, &index);
        pending.retain(|(line, _)| now.iter().any(|(l, _)| l == line));

        let mut showers: Vec<Shower> = Vec::new();
        for show in pending.iter().filter_map(|(_, show)| show.clone()) {
            if !showers.iter().any(|s| Rc::ptr_eq(s, &show)) {
                showers.push(show);
            }
        }
        for show in showers {
            show();
            settle(tree, proposal);
            read_page(tree, pane, &index, spec, data, &mut problems);
            let now = unanchored_on(tree, pane, &index);
            pending.retain(|(line, _)| now.iter().any(|(l, _)| l == line));
        }
        problems.extend(pending.into_iter().map(|(line, _)| line));
        failures.extend(
            problems
                .into_iter()
                .map(|line| format!("{}: {line}", pane.id())),
        );
    }
    failures.extend(
        index
            .recorded()
            .into_iter()
            .skip(at_first.len())
            .map(|(pane, kind, text)| {
                format!(
                    "{}: {kind:?} {text:?} was recorded after the window was built",
                    pane.id()
                )
            }),
    );
    failures
}

/// **Every text a page shows is recorded for the search, and every recorded
/// text leads to something on its page**, with no project open.
///
/// The window the Launcher opens, over every app-level page, with the
/// app-level libraries a running app registers.
#[test]
fn every_page_records_what_it_shows_with_no_project_open() {
    crate::test_support::with_real_messages(|| {
        let store = crate::test_support::temp_settings_store();
        let app_ctx = Rc::new(frontend::AppContext::new());
        let app = AppLevel::new();
        let mut tree = app.tree(&app_ctx, &store);
        let failures = check_pages(
            &mut tree,
            SettingsPanel::without_project(),
            &tree_spec(false, &[]),
            &app.data(),
            &|tree, pane| app.open_an_item(tree, pane),
        );
        assert!(
            failures.is_empty(),
            "{} problems on the pages of a window with no project open:\n{}",
            failures.len(),
            failures.join("\n")
        );
    });
}

/// A session over a project with something in each of its lists, as a project
/// window holds one, the backend it lives in, and whatever keeps that alive.
///
/// The mocks fabricate the project and its rows. Their Work does not use its
/// own text replacements, which leaves that page's list hidden; it is switched
/// on here.
#[cfg(feature = "mocks")]
fn project_session() -> (
    crate::sessions::WorkSession,
    Rc<frontend::AppContext>,
    Box<dyn std::any::Any>,
) {
    let session = crate::sessions::WorkSession::for_test();
    session
        .single_work
        .set_custom_replacement_rules_enabled(true);
    (session, Rc::new(frontend::AppContext::new()), Box::new(()))
}

/// A session over a project with something in each of its lists, as a project
/// window holds one, the backend it lives in, and whatever keeps that alive.
///
/// A real empty novel, opened as a window opens a project, with one tag, one
/// template, one word and one text replacement added so that each list shows a
/// row. Its resources stay empty: adding one needs a file and an event loop.
#[cfg(not(feature = "mocks"))]
fn project_session() -> (
    crate::sessions::WorkSession,
    Rc<frontend::AppContext>,
    Box<dyn std::any::Any>,
) {
    real_project_session(true)
}

/// A session over a real empty novel, opened as a window opens a project, its
/// lists `filled` with a row each or left as a new project has them.
#[cfg(not(feature = "mocks"))]
fn real_project_session(
    filled: bool,
) -> (
    crate::sessions::WorkSession,
    Rc<frontend::AppContext>,
    Box<dyn std::any::Any>,
) {
    let project = crate::test_support::RealProject::empty_novel();
    if filled {
        let writer = project.session();
        writer.tags.create(
            "Lighthouse",
            "#2980B9",
            "",
            crate::models::TagFlags::default(),
        );
        writer
            .note_templates
            .save_as_template("Character sheet", "Name:")
            .expect("the template is saved");
        writer.user_dictionary.add_word("Kerguelen");
        writer.text_replacements.create("lthse", "lighthouse", true);
    }
    // A session made afterwards reads its lists as they now are: they follow the
    // store through events a window's loop delivers, and there is none here.
    let session = project.session();
    // What opening a project does to a window's session
    // (`ProjectLifecycleViewModel::seed`): without it the Work section is not in
    // the tree and its pages are placeholders.
    session.single_work.set_id(session.ids.work_id.get());
    session
        .single_work_info
        .set_id(session.ids.work_info_id.get());
    session
        .single_work
        .set_custom_replacement_rules_enabled(true);
    assert!(
        !filled
            || !session.tags.rows().is_empty()
                && !session.note_templates.rows().is_empty()
                && !session.user_dictionary.words().is_empty()
                && !session.text_replacements.rows().is_empty(),
        "a list of the project is empty, and its rows would go unread"
    );
    (session, project.app_ctx.clone(), Box::new(project))
}

/// **Every text a page shows is recorded for the search, and every recorded
/// text leads to something on its page**, with a project open: the Work
/// section's pages, each list holding rows, and every app-level page again.
#[test]
fn every_page_records_what_it_shows_with_a_project_open() {
    crate::test_support::with_real_messages(|| {
        let store = crate::test_support::temp_settings_store();
        let (session, app_ctx, _project) = project_session();
        let app = AppLevel::new();
        let mut data = app.data();
        data.extend(project_data(&session));
        let mut tree = app.tree(&app_ctx, &store);
        let failures = check_pages(
            &mut tree,
            SettingsPanel::opening_at(DEFAULT_PANE, Some(session), None),
            &tree_spec(true, &[]),
            &data,
            &|tree, pane| app.open_an_item(tree, pane),
        );
        assert!(
            failures.is_empty(),
            "{} problems on the pages of a window with a project open:\n{}",
            failures.len(),
            failures.join("\n")
        );
    });
}

/// **What a project's pages say while their lists are empty is recorded too**:
/// the sentences that stand where the rows will be. Real backend only, since the
/// mocks' lists always hold rows.
#[cfg(not(feature = "mocks"))]
#[test]
fn every_page_records_what_it_shows_with_an_empty_project_open() {
    crate::test_support::with_real_messages(|| {
        let store = crate::test_support::temp_settings_store();
        let (session, app_ctx, _project) = real_project_session(false);
        let app = AppLevel::new();
        let mut data = app.data();
        data.extend(project_data(&session));
        let mut tree = app.tree(&app_ctx, &store);
        let failures = check_pages(
            &mut tree,
            SettingsPanel::opening_at(DEFAULT_PANE, Some(session), None),
            &tree_spec(true, &[]),
            &data,
            &|tree, pane| app.open_an_item(tree, pane),
        );
        assert!(
            failures.is_empty(),
            "{} problems on the pages of a window with an empty project open:\n{}",
            failures.len(),
            failures.join("\n")
        );
    });
}

/// **A search hit, taken, puts the reader in the setting it names**: Enter in
/// the search field goes to the best result through the window's own path
/// (`tree::go_to`, `Navigator::enter_at`), which switches the page, reveals its
/// row and puts the keyboard in the field, on a page never shown before.
#[test]
fn enter_in_the_search_field_puts_the_reader_in_the_setting_found() {
    crate::test_support::with_real_messages(|| {
        let store = crate::test_support::temp_settings_store();
        let panel = SettingsPanel::without_project();
        let selected = panel.selected_pane.clone();
        let query = panel.query.clone();
        let found = panel.found.clone();
        let (_, mut tree) = open_settings(&store, panel);
        let proposal = SizeProposal::exact(CARD_W, CARD_H);
        settle(&mut tree, proposal);
        assert_ne!(
            selected.get(),
            Pane::Focus,
            "the page must not be shown yet"
        );

        let field = tr!(settings_typewriter()).resolve_now();
        let index = found.borrow().clone().expect("the panel was built");
        let hit = index
            .search(&field)
            .into_iter()
            .next()
            .expect("the field is found by its name");
        assert_eq!(
            (hit.pane, hit.title.as_str()),
            (Pane::Focus, field.as_str())
        );
        let anchor = hit.anchor.expect("a field leads to itself");

        let search = tree
            .find_by_label(&tr!(settings_search()).resolve_now())
            .expect("the rail's search field");
        tree.focus(search);
        let typing = tree.focused().expect("the search field takes the keyboard");
        query.set(field.clone());
        settle(&mut tree, proposal);
        tree.focus(typing);
        tree.press_key(Key::Enter, Modifiers::NONE);
        settle(&mut tree, proposal);

        assert_eq!(
            selected.get(),
            Pane::Focus,
            "the hit did not switch the page"
        );
        let control = anchor.control_id().expect("the field was built on arrival");
        let focused = tree.focused().expect("the keyboard is somewhere");
        assert!(
            focused == control || tree.is_descendant_of(focused, control),
            "the keyboard is not in the field found: {:?}",
            ancestor_type_names(&tree, focused)
        );
    });
}

/// Type `text` in the rail's search field and press Enter there.
fn search_and_enter(
    tree: &mut teksilo::core::widget_tree::WidgetTree,
    query: &Signal<String>,
    text: &str,
    proposal: SizeProposal,
) {
    let search = tree
        .find_by_label(&tr!(settings_search()).resolve_now())
        .expect("the rail's search field");
    tree.focus(search);
    let typing = tree.focused().expect("the search field takes the keyboard");
    query.set(text.to_string());
    settle(tree, proposal);
    tree.focus(typing);
    tree.press_key(Key::Enter, Modifiers::NONE);
    // The page is switched to, then the part of it, then the field is built
    // and takes the keyboard as it is mounted.
    settle(tree, proposal);
    settle(tree, proposal);
}

/// The one result named `title` on `pane` for the query `title`.
fn hit_named(index: &super::search::SearchIndex, pane: Pane, title: &str) -> super::search::Hit {
    index
        .search(title)
        .into_iter()
        .find(|hit| hit.pane == pane && hit.title == title)
        .unwrap_or_else(|| panic!("'{title}' is not found on '{}'", pane.id()))
}

/// **A hit on a field of a part that is not showing shows the part, and puts
/// the keyboard in the field.** The export style editor shows one of three
/// parts and builds the others when they are first shown: "Cover" is in the
/// third. The arrival runs what shows the part, waits for the field to be
/// built, and lands in it.
#[test]
fn a_hit_in_a_part_not_shown_shows_the_part_first() {
    crate::test_support::with_real_messages(|| {
        let store = crate::test_support::temp_settings_store();
        let app_ctx = Rc::new(frontend::AppContext::new());
        let app = AppLevel::new();
        let mut tree = app.tree(&app_ctx, &store);
        let panel = SettingsPanel::without_project();
        let (selected, query, found) = (
            panel.selected_pane.clone(),
            panel.query.clone(),
            panel.found.clone(),
        );
        tree.add(panel);
        let proposal = SizeProposal::exact(CARD_W, CARD_H);
        settle(&mut tree, proposal);
        selected.set(Pane::ExportFormats);
        settle(&mut tree, proposal);
        app.open_an_item(&mut tree, Pane::ExportFormats);
        settle(&mut tree, proposal);

        let index = found.borrow().clone().expect("the panel was built");
        let cover = tr!(settings_styles_field_cover()).resolve_now();
        let anchor = hit_named(&index, Pane::ExportFormats, &cover)
            .anchor
            .expect("a field leads to itself");
        assert!(
            !anchor.is_mounted(),
            "the third part must not be built yet, or this proves nothing"
        );

        search_and_enter(&mut tree, &query, &cover, proposal);

        let control = anchor
            .control_id()
            .expect("the arrival showed the part, so the field was built");
        let focused = tree.focused().expect("the keyboard is somewhere");
        assert!(
            focused == control || tree.is_descendant_of(focused, control),
            "the keyboard is not in the field found: {:?}",
            ancestor_type_names(&tree, focused)
        );
    });
}

/// **A hit on a field of an editor that edits nothing arrives at the sentence
/// shown in the editor's place.** With no style chosen the editor is one line,
/// "Select a custom style to edit it…": the field is found all the same, and
/// the reader is taken to that line, in the right page, with the keyboard in
/// the page.
#[test]
fn a_hit_in_an_editor_that_edits_nothing_arrives_at_the_sentence_in_its_stead() {
    crate::test_support::with_real_messages(|| {
        let store = crate::test_support::temp_settings_store();
        let app_ctx = Rc::new(frontend::AppContext::new());
        let app = AppLevel::new();
        let mut tree = app.tree(&app_ctx, &store);
        let panel = SettingsPanel::without_project();
        let (selected, query, found) = (
            panel.selected_pane.clone(),
            panel.query.clone(),
            panel.found.clone(),
        );
        tree.add(panel);
        let proposal = SizeProposal::exact(CARD_W, CARD_H);
        settle(&mut tree, proposal);

        let index = found.borrow().clone().expect("the panel was built");
        for (pane, field) in [
            (Pane::ExportFormats, tr!(settings_styles_field_cover())),
            (Pane::Themes, tr!(settings_themes_field_name())),
        ] {
            let field = field.resolve_now();
            let anchor = hit_named(&index, pane, &field)
                .anchor
                .expect("a field leads to itself");
            search_and_enter(&mut tree, &query, &field, proposal);

            assert_eq!(selected.get(), pane, "the hit did not switch the page");
            assert!(!anchor.is_mounted(), "nothing is being edited on {pane:?}");
            let instead = anchor
                .instead()
                .unwrap_or_else(|| panic!("'{field}' names no sentence to arrive at"));
            let sentence = instead
                .mark_id()
                .unwrap_or_else(|| panic!("the sentence is not on {pane:?}"));
            assert!(tree.widget_type_name(sentence).is_some());
            assert!(
                tree.focused().is_some(),
                "the keyboard was left nowhere on {pane:?}"
            );
            query.set(String::new());
            settle(&mut tree, proposal);
        }
    });
}

/// **A field that is taken down is no longer a place to arrive at.** An editor
/// rebuilt for another item builds new fields; an anchor that kept the old
/// one's id would send the keyboard to a widget that is gone, and would not
/// wait for the new one.
#[test]
fn a_field_taken_down_is_no_longer_a_place() {
    let store = crate::test_support::temp_settings_store();
    let app_ctx = Rc::new(frontend::AppContext::new());
    let mut tree = crate::test_support::tree_with_settings_store(&app_ctx, &store);
    let page = super::search::PageIndex::detached(Pane::Autosave);
    let setting = page.setting(lit!("Quill".to_string()));
    let anchor = setting.anchor().clone();
    let label = tree.add(setting.label());
    let field = tree.add(setting.control(TextWidget::new(lit!("ink".to_string()))));
    let proposal = SizeProposal::exact(CARD_W, CARD_H);
    tree.layout(proposal);
    assert!(anchor.control_id().is_some() && anchor.mark_id().is_some());

    tree.destroy_subtree_for_testing(field);
    assert!(
        anchor.control_id().is_none(),
        "the field's place outlived it"
    );
    assert!(anchor.is_mounted(), "the label is still there");
    tree.destroy_subtree_for_testing(label);
    assert!(!anchor.is_mounted(), "the label's place outlived it");
}

/// **Every word list written for the search is searched.** Each
/// `settings-also-*` message is recorded by the page or the field it speaks
/// of. One that nothing records is found by nobody, and nothing shows it, so
/// the guard on what the pages show cannot see it missing either.
#[test]
fn every_alias_word_list_is_recorded() {
    crate::test_support::with_real_messages(|| {
        let recorded: Vec<String> = built_index()
            .recorded()
            .into_iter()
            .filter(|(_, kind, _)| *kind == super::search::Kind::Alias)
            .map(|(_, _, text)| text)
            .collect();
        // The pages of an open project are not in this window: their words are
        // taken from the pages themselves.
        let here = all_panes(&tree_spec(false, &[]));
        let elsewhere: Vec<String> = all_panes(&full_spec())
            .into_iter()
            .filter(|pane| !here.contains(pane))
            .filter_map(|pane| pane.search_words())
            .map(|words| words.resolve_now())
            .collect();

        let source = crate::startup::app_locales()
            .iter()
            .find(|(locale, _)| *locale == "en-US")
            .map(|(_, sources)| sources.concat())
            .expect("the app ships English");
        let mut seen = 0;
        for line in source.lines() {
            let Some((key, value)) = line.split_once(" = ") else {
                continue;
            };
            if !key.starts_with("settings-also-") {
                continue;
            }
            seen += 1;
            let value = value.trim().to_string();
            assert!(
                recorded.contains(&value) || elsewhere.contains(&value),
                "`{key}` is recorded by no page and no field"
            );
        }
        assert!(
            seen >= 39,
            "only {seen} word lists were read: the file moved?"
        );
    });
}

/// **Every command of the Keymap page is found by its name.** The page's list
/// is drawn by the framework, which the guard on what the pages show does not
/// read: the names are recorded from the window's shortcut registry instead,
/// and this is what says they are.
#[test]
fn the_keymap_commands_are_found_by_name() {
    crate::test_support::with_real_messages(|| {
        let store = crate::test_support::temp_settings_store();
        let panel = SettingsPanel::without_project();
        let found = panel.found.clone();
        let (_, tree) = open_settings(&store, panel);
        let index = found.borrow().clone().expect("the panel was built");

        let mut names: Vec<String> = Vec::new();
        for command in tree.shortcut_registry().iter_effective() {
            let name = command.shortcut.name.get();
            if !name.trim().is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
        assert!(
            !names.is_empty(),
            "the window registers no shortcut, so this proves nothing"
        );
        for name in names {
            let hit = hit_named(&index, Pane::Keymap, &name);
            assert!(hit.bring.is_some(), "'{name}' brings nothing up");
        }
    });
}

/// **A hit on what the second tab of the Dictionaries page holds opens that
/// tab.** Both tabs are built, and only one is shown: without the tab being
/// chosen, the keyboard would be sent into a field nobody can see.
#[test]
fn a_hit_in_the_other_tab_of_dictionaries_opens_it() {
    crate::test_support::with_real_messages(|| {
        let store = crate::test_support::temp_settings_store();
        let app_ctx = Rc::new(frontend::AppContext::new());
        let app = AppLevel::new();
        let mut tree = app.tree(&app_ctx, &store);
        let panel = SettingsPanel::without_project();
        let (selected, query, found) = (
            panel.selected_pane.clone(),
            panel.query.clone(),
            panel.found.clone(),
        );
        tree.add(panel);
        let proposal = SizeProposal::exact(CARD_W, CARD_H);
        settle(&mut tree, proposal);

        let index = found.borrow().clone().expect("the panel was built");
        let field = tr!(dict_get_more_search()).resolve_now();
        let anchor = hit_named(&index, Pane::Dictionaries, &field)
            .anchor
            .expect("a field leads to itself");
        search_and_enter(&mut tree, &query, &field, proposal);

        assert_eq!(selected.get(), Pane::Dictionaries);
        let control = anchor.control_id().expect("the field is built");
        assert!(
            tree.is_active(control),
            "the tab that holds the field is not the one shown"
        );
        let focused = tree.focused().expect("the keyboard is somewhere");
        assert!(
            focused == control || tree.is_descendant_of(focused, control),
            "the keyboard is not in the field found: {:?}",
            ancestor_type_names(&tree, focused)
        );
    });
}
