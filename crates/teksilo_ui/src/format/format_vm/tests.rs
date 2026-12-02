// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

use super::*;
use crate::margin_lane::{LaneAnchor, LaneScope};
use teksilo::text_document::TextDocument;
use teksilo::widgets::rich_text::RichTextEditor;

/// A view-model over one live editor, plus the editor itself so the test can
/// assert against the document directly. No `WidgetTree` — the whole point
/// of keeping the resolver injectable.
fn vm_over(text: &str) -> (FormatViewModel, RichTextEditor) {
    let (vm, editor, _doc) = vm_over_doc(text);
    (vm, editor)
}

/// The document as well, for the assertions about a paragraph other than the
/// caret's, which have to be read off the block itself.
fn vm_over_doc(text: &str) -> (FormatViewModel, RichTextEditor, TextDocument) {
    let doc = TextDocument::new();
    doc.set_markdown(text)
        .and_then(crate::test_support::finish)
        .expect("import");
    let editor = RichTextEditor::editor(doc.clone());
    let handle = editor.handle();
    // Scene rather than None so the target reads as real prose; the tests
    // that care about grouping drive `set_surface` themselves.
    let vm = FormatViewModel::new(Rc::new(move || {
        (Some(handle.clone()), FormatSurface::Scene)
    }));
    (vm, editor, doc)
}

/// A view-model with nothing focused.
fn vm_detached() -> FormatViewModel {
    FormatViewModel::new(Rc::new(|| (None, FormatSurface::None)))
}

/// A live editor over `text`, laid out at `width`, and its handle.
///
/// The tree comes back with it because it has to stay alive: dropping it would tear
/// the editor down, and `content_height()` — which is what "has this been laid out"
/// means here — would go back to `None`.
fn laid_out_at(text: &str, width: f32) -> (EditorHandle, teksilo::core::widget_tree::WidgetTree) {
    use teksilo::canvas::SizeProposal;
    let doc = TextDocument::new();
    doc.set_plain_text(text).expect("plain text");
    let editor = RichTextEditor::editor(doc);
    let handle = editor.handle();
    let mut tree = teksilo::core::widget_tree::WidgetTree::new();
    let _ = tree.add(editor);
    // Twice: the engine lays out in `paint`, so the first render is what gives the
    // second pass a real `content_height` to report.
    for _ in 0..2 {
        tree.layout(SizeProposal::exact(width, 600.0));
        let _ = tree.render();
    }
    (handle, tree)
}

/// **A lane must reach the editor on its own surface, not whichever registered
/// first.**
///
/// The scenario is ordinary, not exotic: `prose` builds its manuscript page twice —
/// once per synopsis layout — so one Scene tab mounts two prose editors for its own
/// item, each with a lane of its own; `Switcher` starts on Top and paints it before
/// it can flip to Side, so Top's geometry is frozen at that first frame and both
/// answer `content_height()` for the rest of the tab's life. A scene open in a tab
/// *and* as a row of the Full Chapter beside it is a second such pair, and the
/// search preview band a third.
///
/// The old tie-break — first registration with geometry — then handed the Side
/// page's lane the Top arm's column, which is laid out at a different width and so
/// wraps differently: every mark and every texture bar on the strip was converted
/// against text that was not on screen, and the gap above the first paragraph moved
/// with a column nobody was looking at.
#[test]
fn a_lane_reaches_the_editor_on_its_own_surface_not_whichever_registered_first() {
    const PROSE: &str = "First paragraph here, long enough to wrap several times on a \
narrow column so that the wrapped height genuinely depends on the width it was laid \
out at.\n\nSecond paragraph, also long enough to wrap.";

    // The Top arm, laid out wide, then the Side arm, narrowed by the synopsis pane
    // beside it. Both stay mounted and both keep the geometry of their last layout.
    let (top, _top_tree) = laid_out_at(PROSE, 600.0);
    let (side, _side_tree) = laid_out_at(PROSE, 340.0);
    assert!(
        top.content_height().is_some(),
        "the parked arm kept its layout"
    );
    assert_ne!(
        top.content_height(),
        side.content_height(),
        "and the two arms disagree about how tall the same prose is"
    );

    let vm = vm_detached();
    let w = ids(2);
    let (top_scope, side_scope) = (LaneScope::fresh(), LaneScope::fresh());
    vm.register(w[0], top.clone(), EditorKind::Prose);
    vm.register(w[1], side.clone(), EditorKind::Prose);
    vm.set_registered_anchor(w[0], LaneAnchor::new(11, top_scope));
    vm.set_registered_anchor(w[1], LaneAnchor::new(11, side_scope));

    assert_eq!(
        vm.handle_for_item(11, EditorKind::Prose, Some(side_scope))
            .and_then(|h| h.content_height()),
        side.content_height(),
        "the Side page's lane must map against the Side arm, which is what is on screen"
    );
    assert_eq!(
        vm.handle_for_item(11, EditorKind::Prose, Some(top_scope))
            .and_then(|h| h.content_height()),
        top.content_height(),
        "and the Top page's lane against the Top arm — each answers for itself"
    );
}

/// **A surface with no editor of its own gets nothing, never a neighbour's.**
///
/// This is the half that makes the scope an answer rather than a preference. A row
/// below the fold has no editor, and `None` is what a lane already handles: it skips
/// the row. Falling back to another surface's editor would put that row's marks at
/// positions measured somewhere else — silently, and with total confidence.
#[test]
fn a_surface_with_no_editor_of_its_own_is_told_so() {
    let (_editor, handle) = loose_editor("a scene");
    let vm = vm_detached();
    let (id, _) = two_ids();
    let mine = LaneScope::fresh();
    let theirs = LaneScope::fresh();
    vm.register(id, handle, EditorKind::Prose);
    vm.set_registered_anchor(id, LaneAnchor::new(11, theirs));

    assert!(
        vm.handle_for_item(11, EditorKind::Prose, Some(mine))
            .is_none(),
        "another surface's editor may not answer for mine"
    );
    assert!(
        vm.handle_for_item(11, EditorKind::Prose, Some(theirs))
            .is_some(),
        "…and its own surface still finds it"
    );
    assert!(
        vm.handle_for_item(11, EditorKind::Prose, None).is_some(),
        "the unscoped answer is unchanged, for the editors the widget tests build"
    );
}

/// An anchor on a surface of its own, for the tests that only care which item an
/// editor is showing.
fn anchor(item: common::types::EntityId) -> crate::margin_lane::LaneAnchor {
    crate::margin_lane::LaneAnchor::new(item, crate::margin_lane::LaneScope::fresh())
}

/// Two distinct `WidgetId`s. It is a slotmap key type, so the only way to
/// mint one is from a slotmap — a throwaway one does fine, and this keeps
/// the registry tests free of a `WidgetTree`.
fn two_ids() -> (WidgetId, WidgetId) {
    let mut keys: slotmap::SlotMap<WidgetId, ()> = slotmap::SlotMap::with_key();
    (keys.insert(()), keys.insert(()))
}

/// `n` distinct ids from **one** slot map.
///
/// [`two_ids`] mints a fresh map per call, so two calls hand back the *same* pair —
/// fine for a test that only needs two, and silently wrong for one that needs three.
fn ids(n: usize) -> Vec<WidgetId> {
    let mut keys: slotmap::SlotMap<WidgetId, ()> = slotmap::SlotMap::with_key();
    (0..n).map(|_| keys.insert(())).collect()
}

/// A standalone editor over `text`, and its handle.
///
/// Everything is selected up front: `is_bold` and friends probe the format
/// at the **selection start**, so without a selection a toggle only changes
/// the typing format and the character there is still unmarked — the round
/// trip would be invisible. Same reason `toggling_bold_mirrors_the_editors_answer`
/// selects before asserting.
fn loose_editor(text: &str) -> (RichTextEditor, EditorHandle) {
    let doc = TextDocument::new();
    doc.set_markdown(text)
        .and_then(crate::test_support::finish)
        .expect("import");
    let editor = RichTextEditor::editor(doc);
    let handle = editor.handle();
    editor.select_all();
    (editor, handle)
}

/// **Reaching a named item's editor, which is not a focus question.**
///
/// Every other read here asks "which editor has focus". A margin lane asks
/// something the registry could not answer until now: *which editor is showing
/// this item*, for every row of a stream at once, all but one of which will never
/// have focus.
///
/// Keyed by `(item, kind)` rather than by item alone, because a scene tab shows the
/// same item twice — its prose column and its synopsis box — and a lane on one must
/// not convert its offsets against the other.
#[test]
fn an_editor_can_be_found_by_the_item_it_shows_without_focus() {
    let (_a_editor, a_handle) = loose_editor("scene one");
    let (_b_editor, b_handle) = loose_editor("scene two");
    let (_syn_editor, syn_handle) = loose_editor("scene one's synopsis");
    let vm = FormatViewModel::new(Rc::new(|| (None, FormatSurface::Scene)));

    let w = ids(3);
    let (a_id, b_id, syn_id) = (w[0], w[1], w[2]);
    vm.register(a_id, a_handle.clone(), EditorKind::Prose);
    vm.register(b_id, b_handle.clone(), EditorKind::Prose);
    vm.register(syn_id, syn_handle.clone(), EditorKind::Synopsis);
    vm.set_registered_anchor(a_id, anchor(11));
    vm.set_registered_anchor(b_id, anchor(22));
    vm.set_registered_anchor(syn_id, anchor(11));

    // Asserted by effect, like the tests below: `EditorHandle` has no identity API,
    // and "this is the editor holding that item's text" is the property that matters.
    assert_eq!(
        vm.handle_for_item(11, EditorKind::Prose, None)
            .map(|h| {
                h.select_all();
                h.selected_text()
            })
            .unwrap(),
        "scene one"
    );
    assert_eq!(
        vm.handle_for_item(22, EditorKind::Prose, None)
            .map(|h| {
                h.select_all();
                h.selected_text()
            })
            .unwrap(),
        "scene two"
    );
    // Same item, other kind: a different editor, not the prose one again.
    assert_eq!(
        vm.handle_for_item(11, EditorKind::Synopsis, None)
            .map(|h| {
                h.select_all();
                h.selected_text()
            })
            .unwrap(),
        "scene one's synopsis"
    );
    assert!(vm.handle_for_item(99, EditorKind::Prose, None).is_none());
}

/// A stream lane resolves every row in one call, and has to be able to tell that a
/// row simply has not been built — the normal state of everything below the fold.
#[test]
fn every_registered_editor_of_a_kind_comes_back_with_its_item() {
    let (_a_editor, a_handle) = loose_editor("row one");
    let (_b_editor, b_handle) = loose_editor("row two");
    let (_unnamed_editor, unnamed_handle) = loose_editor("the search preview");
    let vm = FormatViewModel::new(Rc::new(|| (None, FormatSurface::Scene)));

    let w = ids(3);
    let (a_id, b_id, unnamed_id) = (w[0], w[1], w[2]);
    vm.register(a_id, a_handle, EditorKind::Prose);
    vm.register(b_id, b_handle, EditorKind::Prose);
    // Registered for the formatting commands, but showing no one item's text.
    vm.register(unnamed_id, unnamed_handle, EditorKind::Prose);
    vm.set_registered_anchor(a_id, anchor(11));
    vm.set_registered_anchor(b_id, anchor(22));

    let mut items: Vec<u64> = vm
        .handles_by_item(EditorKind::Prose)
        .into_iter()
        .map(|(item, _)| item)
        .collect();
    items.sort_unstable();
    assert_eq!(
        items,
        vec![11, 22],
        "a surface showing no single item must not appear as one"
    );
    assert!(vm.handles_by_item(EditorKind::Synopsis).is_empty());
}

/// Unregistering withdraws the item lookup too. This is the whole argument for one
/// registry rather than two: `TypographyBoundEditor`'s `Drop` is the only thing
/// keeping any of these entries from pointing at a torn-down widget, and a second
/// index would have to re-earn that.
#[test]
fn a_torn_down_editor_stops_answering_for_its_item() {
    let (_editor, handle) = loose_editor("a scene");
    let vm = FormatViewModel::new(Rc::new(|| (None, FormatSurface::Scene)));
    let (id, _) = two_ids();
    vm.register(id, handle, EditorKind::Prose);
    vm.set_registered_anchor(id, anchor(11));
    assert!(vm.handle_for_item(11, EditorKind::Prose, None).is_some());

    vm.unregister(id);
    assert!(
        vm.handle_for_item(11, EditorKind::Prose, None).is_none(),
        "a lane must not be able to draw marks through a dead editor"
    );
}

/// The registry's whole reason to exist: a corkboard card and a stream row
/// build editors the per-tab resolver structurally cannot name, so without
/// this the formatting surfaces would act on the wrong document — or on
/// nothing at all.
///
/// Asserted by *effect* rather than by comparing handles: `EditorHandle` has
/// no identity API, and "the command reached this document and not that one"
/// is the property that actually matters.
#[test]
fn a_focused_registered_editor_outranks_the_resolvers_answer() {
    let (_tab_editor, tab_handle) = loose_editor("tab prose");
    let (_card_editor, card_handle) = loose_editor("card synopsis");
    let resolved = tab_handle.clone();
    let vm = FormatViewModel::new(Rc::new(move || {
        (Some(resolved.clone()), FormatSurface::Scene)
    }));
    let (card_id, _) = two_ids();
    vm.register(card_id, card_handle.clone(), EditorKind::Synopsis);

    // Not focused yet: the resolver still owns the answer.
    assert_eq!(vm.target().1, FormatSurface::Scene);
    vm.toggle_bold();
    assert!(
        tab_handle.is_bold(),
        "the resolver's editor took the command"
    );
    assert!(!card_handle.is_bold());

    // The writer clicks into the card. Now the card wins, and it is
    // classified as a synopsis however the resolver classified the tab.
    card_handle.focused_signal().set(true);
    assert_eq!(vm.target().1, FormatSurface::Synopsis);
    vm.toggle_italic();
    assert!(card_handle.is_italic(), "the focused card took the command");
    assert!(!tab_handle.is_italic());
}

/// Opening the Format menu blurs the editor. For a tab the resolver stays
/// sticky on its own; a card has no per-tab slot to be sticky in, so the
/// latch has to carry it — otherwise every Format command would land on the
/// tab's prose instead of the card the writer was editing.
#[test]
fn a_tab_never_typed_in_offers_no_caret_to_insert_at() {
    // `has_target` is true here and rightly so — there IS a document to act
    // on, which is what Save as template… and the Format menu need. But
    // nothing has a caret, so a command that inserts *at the caret* has
    // nowhere to put anything.
    let (_editor, handle) = loose_editor("tab prose");
    let resolved = handle.clone();
    let vm = FormatViewModel::new(Rc::new(move || {
        (Some(resolved.clone()), FormatSurface::Scene)
    }));
    vm.refresh();
    assert!(
        vm.has_target().get(),
        "the resolver found the tab's editor, so there is something to act on"
    );
    assert!(
        !vm.has_caret_target().get(),
        "but nobody has typed in it, so there is no caret to insert at"
    );
}

#[test]
fn a_caret_target_survives_the_menu_taking_focus() {
    // The regression a live-focus gate reintroduces (commit 2d4890b0): the
    // row would grey out at the instant the writer reached for it.
    let (_editor, handle) = loose_editor("tab prose");
    let resolved = handle.clone();
    let vm = FormatViewModel::new(Rc::new(move || {
        (Some(resolved.clone()), FormatSurface::None)
    }));
    let (id, _) = two_ids();
    vm.register(id, handle.clone(), EditorKind::Prose);

    handle.focused_signal().set(true);
    vm.refresh();
    assert!(vm.has_caret_target().get(), "the writer is in the editor");

    // The menu bar takes focus away.
    handle.focused_signal().set(false);
    vm.refresh();
    assert!(
        vm.has_caret_target().get(),
        "opening the menu must not grey the row the writer is reaching for"
    );
}

#[test]
fn a_card_stays_the_target_after_the_menu_takes_focus() {
    let (_tab_editor, tab_handle) = loose_editor("tab prose");
    let (_card_editor, card_handle) = loose_editor("card synopsis");
    let resolved = tab_handle.clone();
    // The live resolver reports `None` for the surface once focus has left
    // the editors — exactly what `App` wires.
    let vm = FormatViewModel::new(Rc::new(move || {
        (Some(resolved.clone()), FormatSurface::None)
    }));
    let (card_id, _) = two_ids();
    vm.register(card_id, card_handle.clone(), EditorKind::Synopsis);

    card_handle.focused_signal().set(true);
    // The per-frame refresh `App` drives off the frame tick. This is what
    // writes the latch, and a focus change always pumps a frame (the caret
    // has to appear), so in the app it has always run by this point.
    vm.refresh();
    // The menu bar takes focus away.
    card_handle.focused_signal().set(false);

    vm.toggle_bold();
    assert!(
        card_handle.is_bold(),
        "the command must still reach the card the writer was in"
    );
    assert!(!tab_handle.is_bold());
    assert_eq!(
        vm.target().1,
        FormatSurface::None,
        "the surface stays live so the dock empties — only the target is sticky"
    );
}

/// A popover the **dock itself** opens takes keyboard focus, so the live
/// resolver reports `None` — the same answer it gives for a click into the
/// binder, and the reason pressing the heading picker used to blank the
/// whole dock. The surface has to survive that, but only that: a real blur
/// must still empty the dock, or the "hide, don't grey" decision would be
/// undone by the first popover anyone added.
#[test]
fn a_popover_the_dock_owns_does_not_blank_it() {
    let (_editor, handle) = loose_editor("scene prose");
    let focused = handle.focused_signal();
    // `App`'s resolver, in miniature: sticky target, live surface.
    let (resolved, live) = (handle.clone(), focused.clone());
    let vm = FormatViewModel::new(Rc::new(move || {
        let surface = if live.get() {
            FormatSurface::Scene
        } else {
            FormatSurface::None
        };
        (Some(resolved.clone()), surface)
    }));

    focused.set(true);
    vm.refresh();
    assert_eq!(vm.surface_signal().get(), FormatSurface::Scene);
    assert!(vm.groups().block.get());

    // The picker opens and takes the focus with it.
    vm.set_dock_overlay_open(true);
    focused.set(false);
    vm.refresh();
    assert_eq!(
        vm.surface_signal().get(),
        FormatSurface::Scene,
        "the dock's own popover borrowing focus is not a blur"
    );
    assert!(
        vm.groups().block.get(),
        "the group holding the open picker must not hide — hiding it \
             dormants the subtree and takes the list down with it"
    );
    assert!(!vm.groups().empty.get());

    // Dismissed: the overlay manager hands focus back to the editor.
    vm.set_dock_overlay_open(false);
    focused.set(true);
    vm.refresh();
    assert_eq!(vm.surface_signal().get(), FormatSurface::Scene);

    // A genuine blur — clicking into the binder — still empties the dock.
    focused.set(false);
    vm.refresh();
    assert_eq!(vm.surface_signal().get(), FormatSurface::None);
    assert!(vm.groups().empty.get());
}

/// The latch holds the *last* surface, it does not pin `Scene`: with the
/// popover somehow still open while focus lands in another editor, the real
/// answer wins. Only the empty answer is overridden.
#[test]
fn the_latch_yields_to_a_real_surface() {
    let (_editor, handle) = loose_editor("synopsis prose");
    let surface = Signal::new(FormatSurface::Scene);
    let (resolved, reported) = (handle.clone(), surface.clone());
    let vm = FormatViewModel::new(Rc::new(move || (Some(resolved.clone()), reported.get())));

    vm.refresh();
    assert!(vm.groups().scene_breaks.get());

    vm.set_dock_overlay_open(true);
    surface.set(FormatSurface::Synopsis);
    vm.refresh();
    assert_eq!(vm.surface_signal().get(), FormatSurface::Synopsis);
    assert!(
        !vm.groups().scene_breaks.get(),
        "a live surface is a real move and must win over the latch"
    );
}

/// The registry entry lives exactly as long as the widget. A stream row
/// scrolled out of existence must not stay formattable.
#[test]
fn unregistering_drops_the_entry_and_the_latch() {
    let (_tab_editor, tab_handle) = loose_editor("tab prose");
    let (_row_editor, row_handle) = loose_editor("row prose");
    let resolved = tab_handle.clone();
    let vm = FormatViewModel::new(Rc::new(move || {
        (Some(resolved.clone()), FormatSurface::Scene)
    }));
    let (row_id, _) = two_ids();
    vm.register(row_id, row_handle.clone(), EditorKind::Prose);
    row_handle.focused_signal().set(true);
    row_handle.focused_signal().set(false);

    // The row is torn down while still holding the latch.
    vm.unregister(row_id);
    assert!(vm.registry.borrow().is_empty());
    vm.toggle_bold();
    assert!(
        tab_handle.is_bold(),
        "with the row gone the resolver's tab editor is the answer again"
    );
    assert!(!row_handle.is_bold());
}

/// A rebuild mints a fresh `EditorState` for the same widget slot, so the
/// registry must re-point rather than accumulate — and the latch with it,
/// or a command would address the widget's previous state.
#[test]
fn rebuilding_repoints_the_entry_instead_of_duplicating_it() {
    let (_first, first_handle) = loose_editor("before rebuild");
    let (_second, second_handle) = loose_editor("after rebuild");
    let vm = vm_detached();
    let (id, _) = two_ids();

    vm.register(id, first_handle.clone(), EditorKind::Prose);
    first_handle.focused_signal().set(true);
    vm.refresh(); // latches, as the frame tick would
    first_handle.focused_signal().set(false);

    // Same widget id, fresh handle — a theme or locale switch is enough.
    vm.register(id, second_handle.clone(), EditorKind::Prose);
    assert_eq!(vm.registry.borrow().len(), 1, "one slot, one entry");
    vm.toggle_bold();
    assert!(
        second_handle.is_bold(),
        "the latch must follow the rebuild, not keep the dead state"
    );
    assert!(!first_handle.is_bold());
}

/// A prose editor cannot tell a scene from a note; the tab can. The
/// registry must not flatten a note into a scene and start offering scene
/// breaks the exporter would ignore.
#[test]
fn a_registered_prose_editor_keeps_the_tabs_note_classification() {
    let (_editor, handle) = loose_editor("a note");
    let resolved = handle.clone();
    let vm = FormatViewModel::new(Rc::new(move || {
        (Some(resolved.clone()), FormatSurface::Note)
    }));
    let (id, _) = two_ids();
    vm.register(id, handle.clone(), EditorKind::Prose);
    handle.focused_signal().set(true);
    assert_eq!(vm.target().1, FormatSurface::Note);
}

#[test]
fn commands_are_inert_when_no_editor_is_focused() {
    // Every command must survive being invoked from a menu that outlived
    // its editor — the menu bar blurs the editor to open, and a tab can
    // close underneath an open overlay.
    let vm = vm_detached();
    vm.toggle_bold();
    vm.toggle_italic();
    vm.toggle_underline();
    vm.toggle_strikethrough();
    vm.clear_formatting();
    vm.set_heading(3);
    vm.set_alignment(ALIGN_CENTER);
    vm.toggle_blockquote();
    vm.toggle_bullet_list();
    vm.toggle_numbered_list();
    vm.indent();
    vm.outdent();
    vm.insert_table(3, 3);
    vm.insert_row_above();
    vm.remove_table();
    vm.undo_editor();
    vm.redo_editor();
    vm.refresh();

    assert!(!vm.bold().get(), "no editor means no state to mirror");
    assert_eq!(vm.heading().get(), 0);
    assert_eq!(vm.alignment().get(), ALIGN_LEFT);
    assert!(vm.surface_signal().get().is_empty());
}

#[test]
fn toggling_bold_mirrors_the_editors_answer() {
    let (vm, editor) = vm_over("Hello world");
    // `is_bold` probes the format at the selection start, so a selection is
    // what makes the round trip observable — without one, a toggle changes
    // the typing format and the character at the caret is still unbolded.
    editor.select_all();
    vm.sync_now();
    assert!(!vm.bold().get());

    vm.toggle_bold();
    assert!(
        vm.bold().get(),
        "the mirror follows the editor, not a guess"
    );
    assert!(editor.handle().is_bold());

    vm.toggle_bold();
    assert!(!vm.bold().get());
    assert!(!editor.handle().is_bold());
}

#[test]
fn heading_and_alignment_round_trip_through_the_radio_indices() {
    let (vm, editor) = vm_over("Hello");
    assert_eq!(vm.heading().get(), 0);

    vm.set_heading(2);
    assert_eq!(vm.heading().get(), 2);
    assert_eq!(editor.handle().get_heading_level(), 2);

    vm.set_alignment(ALIGN_CENTER);
    assert_eq!(vm.alignment().get(), ALIGN_CENTER);
    assert_eq!(editor.handle().get_alignment(), Alignment::Center);

    vm.set_alignment(ALIGN_JUSTIFY);
    assert_eq!(vm.alignment().get(), ALIGN_JUSTIFY);
    assert_eq!(editor.handle().get_alignment(), Alignment::Justify);

    vm.set_alignment(ALIGN_LEFT);
    assert_eq!(vm.alignment().get(), ALIGN_LEFT);
}

#[test]
fn exactly_one_alignment_button_is_lit() {
    let (vm, editor) = vm_over("Hello");
    let lit = |vm: &FormatViewModel| {
        (
            vm.align_left().get(),
            vm.align_center().get(),
            vm.align_justify().get(),
        )
    };
    assert_eq!(lit(&vm), (true, false, false));

    vm.set_alignment(ALIGN_JUSTIFY);
    assert_eq!(lit(&vm), (false, false, true));

    vm.set_alignment(ALIGN_CENTER);
    assert_eq!(lit(&vm), (false, true, false));

    // A justified paragraph set from elsewhere (an imported file, the undo
    // stack) lights the button too: the mirror reads the editor, not the
    // last command.
    editor.handle().set_alignment(Alignment::Justify);
    vm.sync_now();
    assert_eq!(vm.alignment().get(), ALIGN_JUSTIFY);
    assert_eq!(lit(&vm), (false, false, true));
}

#[test]
fn clear_formatting_takes_a_justified_paragraph_back_to_left() {
    let (vm, editor) = vm_over("Hello");
    vm.set_alignment(ALIGN_JUSTIFY);
    vm.clear_formatting();
    assert_eq!(editor.handle().get_alignment(), Alignment::Left);
    assert_eq!(vm.alignment().get(), ALIGN_LEFT);
    assert!(!vm.align_justify().get());
}

#[test]
fn an_out_of_range_heading_is_refused_rather_than_clamped() {
    let (vm, editor) = vm_over("Hello");
    vm.set_heading(2);
    vm.set_heading(9);
    assert_eq!(
        editor.handle().get_heading_level(),
        2,
        "H9 is a caller bug; silently giving it H6 would hide it"
    );
}

#[test]
fn an_alignment_we_do_not_offer_lights_no_button() {
    let (vm, editor) = vm_over("Hello");
    // Djot round-trips block alignment, so an imported document can arrive
    // right-aligned even though Skribisto offers no way to ask for it.
    editor.handle().set_alignment(Alignment::Right);
    vm.sync_now();
    assert_eq!(vm.alignment().get(), ALIGN_OTHER);
    assert!(!vm.align_left().get() && !vm.align_center().get() && !vm.align_justify().get());

    // And it is not a state the user can request.
    vm.set_alignment(ALIGN_OTHER);
    assert_eq!(editor.handle().get_alignment(), Alignment::Right);

    // Choosing a real alignment replaces it.
    vm.set_alignment(ALIGN_LEFT);
    assert_eq!(vm.alignment().get(), ALIGN_LEFT);
}

#[test]
fn clear_formatting_flattens_marks_and_block_structure() {
    let (vm, editor) = vm_over("Hello world");
    let handle = editor.handle();
    editor.select_all();
    handle.set_bold(true);
    handle.set_italic(true);
    handle.set_heading_level(2);
    handle.set_alignment(Alignment::Center);
    vm.sync_now();
    assert!(vm.bold().get() && vm.italic().get());

    vm.clear_formatting();

    assert!(!handle.is_bold(), "bold cleared");
    assert!(!handle.is_italic(), "italic cleared");
    assert_eq!(handle.get_heading_level(), 0, "heading flattened");
    assert_eq!(handle.get_alignment(), Alignment::Left, "alignment reset");
    assert!(!vm.bold().get(), "and the mirrors followed");
    assert_eq!(vm.heading().get(), 0);
}

#[test]
fn superscript_and_subscript_are_mutually_exclusive_in_the_mirrors() {
    let (vm, editor) = vm_over("H2O");
    editor.handle().select_range(1, 2);
    vm.sync_now();

    vm.toggle_subscript();
    assert!(vm.subscript().get() && !vm.superscript().get());

    vm.toggle_superscript();
    assert!(
        vm.superscript().get() && !vm.subscript().get(),
        "one property, two buttons — both lit would be a lie about the document"
    );

    vm.toggle_superscript();
    assert!(!vm.superscript().get() && !vm.subscript().get());
}

#[test]
fn clear_formatting_is_a_single_undo_entry() {
    // A writer clearing a bold, centred heading means one action. Without
    // the edit block this took five Ctrl+Z presses, and the first one left
    // the paragraph half-cleared.
    let (vm, editor) = vm_over("Hello world");
    let handle = editor.handle();
    editor.select_all();
    handle.set_bold(true);
    handle.set_italic(true);
    handle.set_heading_level(2);
    handle.set_alignment(Alignment::Center);
    vm.sync_now();

    vm.clear_formatting();
    assert!(!handle.is_bold() && handle.get_heading_level() == 0);

    handle.undo();
    vm.sync_now();
    assert!(handle.is_bold(), "one undo restores the marks");
    assert!(handle.is_italic(), "...all of them");
    assert_eq!(handle.get_heading_level(), 2, "...and the block format too");
    assert_eq!(handle.get_alignment(), Alignment::Center);
}

#[test]
fn clear_formatting_takes_the_block_out_of_a_list() {
    // `outdent` bottoms out at depth 0 by design, so before
    // `remove_from_list` existed a cleared paragraph stayed a list item.
    let (vm, editor, doc) = vm_over_doc("item");
    let handle = editor.handle();
    handle.insert_list(false);
    vm.sync_now();
    assert!(
        doc.block_at_position(0).expect("block").list().is_some(),
        "precondition: the block is a list item"
    );

    vm.clear_formatting();
    assert!(
        doc.block_at_position(0).expect("block").list().is_none(),
        "clearing formatting must leave a plain paragraph"
    );
}

#[test]
fn the_bullets_button_makes_and_takes_away_a_list() {
    let (vm, editor, doc) = vm_over_doc("item");
    vm.sync_now();
    assert!(!vm.bullet_list().get() && !vm.numbered_list().get());

    vm.toggle_bullet_list();
    assert!(vm.bullet_list().get(), "the mirror follows the editor");
    assert!(!vm.numbered_list().get());
    assert!(doc.block_at_position(0).expect("block").list().is_some());

    vm.toggle_bullet_list();
    assert!(!vm.bullet_list().get());
    assert!(
        doc.block_at_position(0).expect("block").list().is_none(),
        "pressed again, the button takes the list away"
    );
    drop(editor);
}

#[test]
fn numbering_in_a_bullet_list_switches_its_kind() {
    let (vm, editor) = vm_over("item");
    vm.toggle_bullet_list();
    vm.toggle_numbered_list();
    assert!(vm.numbered_list().get());
    assert!(!vm.bullet_list().get(), "never both at once");
    assert_eq!(
        editor.handle().current_list_style(),
        Some(teksilo::text_document::ListStyle::Decimal)
    );
}

/// The buttons follow the caret: in a list item one is pressed, in a plain
/// paragraph neither is.
#[test]
fn the_list_buttons_follow_the_caret() {
    let (vm, editor, doc) = vm_over_doc("- First\n\nPlain\n");
    let handle = editor.handle();
    handle.select_range(1, 1);
    vm.sync_now();
    assert!(vm.bullet_list().get(), "the caret is in the list");

    let text = doc.to_plain_text().expect("text");
    let plain = text[..text.find("Plain").expect("needle")].chars().count() + 1;
    handle.select_range(plain, plain);
    vm.sync_now();
    assert!(!vm.bullet_list().get() && !vm.numbered_list().get());
}

/// A circle bullet is a bullet and a roman numeral a number: the buttons stand
/// for the kind of list, not one style of it.
#[test]
fn the_buttons_stand_for_the_kind_of_list() {
    use teksilo::text_document::ListStyle;
    let (vm, editor) = vm_over("item");
    let handle = editor.handle();
    handle.create_list(ListStyle::Circle);
    vm.sync_now();
    assert!(vm.bullet_list().get());
    handle.set_list_style(ListStyle::UpperRoman);
    vm.sync_now();
    assert!(vm.numbered_list().get() && !vm.bullet_list().get());
}

/// Clearing a paragraph that is in no list leaves no undo entry behind: list
/// membership is read before it is cleared, like everything else.
#[test]
fn clear_formatting_on_plain_text_pushes_no_undo_entry() {
    let (vm, editor) = vm_over("Hello world");
    let handle = editor.handle();
    vm.sync_now();
    assert!(!handle.can_undo().get(), "precondition: fresh history");
    vm.clear_formatting();
    assert!(
        !handle.can_undo().get(),
        "nothing to clear, nothing to undo"
    );
}

#[test]
fn remove_from_list_is_reachable_on_its_own() {
    // The dock offers it as its own control, not only via clear-formatting.
    let (vm, editor, doc) = vm_over_doc("item");
    editor.handle().insert_list(true);
    assert!(doc.block_at_position(0).expect("block").list().is_some());

    vm.remove_from_list();
    assert!(doc.block_at_position(0).expect("block").list().is_none());

    // Outside a list it is a no-op, not an error.
    vm.remove_from_list();
    assert!(doc.block_at_position(0).expect("block").list().is_none());
}

#[test]
fn clear_formatting_flattens_superscript() {
    let (vm, editor) = vm_over("E=mc2");
    let handle = editor.handle();
    handle.select_range(4, 5);
    vm.toggle_superscript();
    assert!(vm.superscript().get());

    vm.clear_formatting();
    assert!(
        !handle.is_superscript(),
        "superscript is a character mark and goes with the rest"
    );
    assert!(!vm.superscript().get());
}

#[test]
fn clear_formatting_terminates_on_a_blockquote() {
    // `decrease_blockquote_depth` is driven blind (depth is not queryable),
    // so the loop must be bounded — this test would hang, not fail, on a
    // regression that let it spin.
    let (vm, editor) = vm_over("Hello");
    editor.handle().toggle_blockquote();
    vm.sync_now();

    vm.clear_formatting();
    assert!(!editor.handle().is_in_blockquote());
    assert!(!vm.blockquote().get());
}

/// One Clear formatting takes a quotation off however deep Tab nested it, and one undo
/// puts every level back. It used to stop after sixteen, leaving the paragraph quoted
/// and the quote button lit, with nothing saying how many more presses it needed.
#[test]
fn clear_formatting_unwraps_every_level_of_a_deep_quotation() {
    for levels in [2usize, 17, 64, 100] {
        let (vm, editor) = vm_over("Hello");
        let handle = editor.handle();
        handle.toggle_blockquote();
        for _ in 1..levels {
            handle.increase_blockquote_depth();
        }
        vm.sync_now();
        let quoted = handle.to_djot();
        assert!(
            blockquote_levels_bound(&quoted) >= levels.min(64),
            "{levels}: {quoted:.80}"
        );

        vm.clear_formatting();
        assert!(!handle.is_in_blockquote(), "{levels} levels: still quoted");
        assert!(!vm.blockquote().get(), "{levels} levels: the button is lit");

        handle.undo();
        vm.sync_now();
        assert_eq!(
            handle.to_djot(),
            quoted,
            "{levels}: one undo puts every level back"
        );
    }
}

#[test]
fn the_quotation_bound_is_the_most_markers_on_a_line() {
    assert_eq!(blockquote_levels_bound(""), 0);
    assert_eq!(blockquote_levels_bound("Plain words."), 0);
    assert_eq!(blockquote_levels_bound("> a\n>\n> > b\n\nc"), 2);
    assert_eq!(
        blockquote_levels_bound(&format!("{}deep", "> ".repeat(64))),
        64
    );
}

#[test]
fn refresh_re_reads_only_when_the_editor_reports_a_change() {
    let (vm, editor) = vm_over("Hello world");
    let handle = editor.handle();
    editor.select_all();
    vm.refresh();
    assert!(!vm.bold().get());

    // Toggle behind the view-model's back, the way typing Ctrl+B in the
    // editor does. `format_version` is bumped by the editor's *batched*
    // event drain, which the frame loop runs — so with no frame loop it
    // stays put, and `refresh` correctly declines to re-read the document.
    // That is the whole point of the gate: it runs every frame, and an
    // unguarded version would wake every bound widget continuously.
    handle.toggle_bold();
    vm.refresh();
    assert!(
        !vm.bold().get(),
        "no version bump yet, so nothing to re-read"
    );

    // Stand in for the drain the frame loop would have done. In the app the
    // dock calls `refresh` from a frame-tick effect, which fires *after*
    // the editor's own tick closure has drained and released its borrow.
    let version = handle.format_version();
    version.set(version.get() + 1);
    vm.refresh();
    assert!(vm.bold().get(), "a version bump makes refresh re-read");
}

#[test]
fn a_command_updates_the_mirrors_without_waiting_for_a_frame() {
    // Commands routed through the view-model re-sync unconditionally, so a
    // button lights up on click rather than a frame later — and, on a mixed
    // selection, shows the editor's answer rather than `IconButton`'s
    // optimistic flip.
    let (vm, editor) = vm_over("Hello world");
    editor.select_all();
    vm.refresh();

    vm.toggle_bold();
    assert!(
        vm.bold().get(),
        "no format_version bump happened, yet the mirror is current"
    );
    assert!(editor.handle().is_bold());
}

#[test]
fn a_degenerate_table_is_refused() {
    let (vm, editor) = vm_over("Hello");
    vm.insert_table(0, 3);
    vm.insert_table(3, 0);
    assert!(
        !editor.handle().is_in_table(),
        "a zero-sized table is not a table"
    );

    vm.insert_table(2, 2);
    assert!(editor.handle().is_in_table());
    assert!(vm.in_table().get(), "and the table group unlocks");
}

/// Format ▸ Insert line break puts one line separator at the caret, in the caret's
/// paragraph, and it can be taken back in one step. In a table cell, which a save keeps
/// on one line, the row is off.
#[test]
fn insert_line_break_starts_a_line_in_the_same_paragraph() {
    let (vm, editor, doc) = vm_over_doc("Roses are red,");
    let handle = editor.handle();
    let end = doc.character_count();
    handle.select_range(end, end);
    vm.sync_now();
    assert!(vm.can_break_line().get());
    vm.insert_line_break();
    assert_eq!(doc.block_count(), 1);
    assert_eq!(doc.to_plain_text().unwrap(), "Roses are red,\u{2028}");
    handle.undo();
    assert_eq!(doc.to_plain_text().unwrap(), "Roses are red,");

    let (vm, _editor) = vm_over("Hello");
    vm.insert_table(2, 2);
    assert!(vm.in_table().get());
    assert!(
        !vm.can_break_line().get(),
        "a table cell is one line once saved"
    );
    let detached = vm_detached();
    detached.sync_now();
    assert!(!detached.can_break_line().get());

    // Nor in a code block, which the editor refuses a line break: the row used to
    // stay lit there over a call that did nothing.
    let (vm, editor, doc) = vm_over_doc("```\nlet x = 1;\n```");
    let handle = editor.handle();
    handle.select_range(2, 2);
    vm.sync_now();
    assert!(
        !vm.can_break_line().get(),
        "a code block takes no line break"
    );
    let before = handle.to_djot();
    vm.insert_line_break();
    assert_eq!(
        handle.to_djot(),
        before,
        "and the call writes nothing there"
    );
    assert_eq!(doc.block_count(), 1);
}

/// A trashed item's text is a read-only editor, where Shift+Enter writes nothing; the
/// row is off there, and the call writes nothing either.
#[test]
fn insert_line_break_leaves_a_read_only_editor_alone() {
    let doc = TextDocument::new();
    doc.set_markdown("Roses are red,")
        .and_then(crate::test_support::finish)
        .expect("import");
    let editor = RichTextEditor::read_only(doc.clone());
    let handle = editor.handle();
    let end = doc.character_count();
    handle.select_range(end, end);
    let target = handle.clone();
    let vm = FormatViewModel::new(Rc::new(move || {
        (Some(target.clone()), FormatSurface::Scene)
    }));
    vm.sync_now();
    assert!(!vm.can_break_line().get(), "the row is off");
    vm.insert_line_break();
    assert_eq!(doc.to_plain_text().unwrap(), "Roses are red,");
}

/// **No Format command writes into a trashed item's text.**
///
/// It is a read-only editor, which refuses every key, and its handle still writes
/// when asked: the Format menu and the dock used to bold it, list it, table it and
/// link it. Every command now refuses it, every enablement says so, and a toggle's
/// optimistic flip is taken back. The same commands over an ordinary editor are the
/// control: they do change the text.
#[test]
fn a_read_only_editor_takes_no_format_command() {
    fn run_every_command(vm: &FormatViewModel) {
        vm.toggle_bold();
        vm.toggle_italic();
        vm.toggle_strikethrough();
        vm.set_heading(1);
        vm.set_alignment(ALIGN_CENTER);
        vm.toggle_blockquote();
        vm.toggle_bullet_list();
        vm.insert_mark("\u{a0}");
        vm.apply_link("Roses", "https://example.org");
        vm.insert_table(2, 2);
    }
    fn over(read_only: bool) -> (FormatViewModel, RichTextEditor, TextDocument) {
        let doc = TextDocument::new();
        doc.set_markdown("Roses are red")
            .and_then(crate::test_support::finish)
            .expect("import");
        let editor = if read_only {
            RichTextEditor::read_only(doc.clone())
        } else {
            RichTextEditor::editor(doc.clone())
        };
        editor.handle().select_range(0, 5);
        let target = editor.handle();
        let vm = FormatViewModel::new(Rc::new(move || {
            (Some(target.clone()), FormatSurface::Scene)
        }));
        vm.note_scene_focused(true);
        vm.refresh();
        (vm, editor, doc)
    }

    let (vm, editor, doc) = over(true);
    assert!(vm.has_target().get(), "there is an editor to read");
    assert!(!vm.can_edit().get(), "and none to write into");
    assert!(!vm.can_break_scene().get());
    assert!(!vm.can_break_line().get());
    assert!(!vm.can_edit_at_caret().get());
    assert!(vm.link_request().is_none(), "the Link dialog does not open");
    assert!(
        vm.writable_handle().is_none(),
        "nor do images and templates"
    );
    let before = editor.handle().to_djot();
    run_every_command(&vm);
    vm.clear_formatting();
    assert_eq!(editor.handle().to_djot(), before, "the text is as it was");
    assert_eq!(doc.block_count(), 1, "no table, no new paragraph");
    assert!(!vm.bold().get(), "the Bold toggle's flip was taken back");

    let (vm, editor, _doc) = over(false);
    assert!(vm.can_edit().get() && vm.can_break_scene().get());
    let before = editor.handle().to_djot();
    run_every_command(&vm);
    assert_ne!(
        editor.handle().to_djot(),
        before,
        "positive control: the same commands write into an ordinary editor"
    );
}

/// **Under "Always forward", no Format command takes words away.**
///
/// The game refuses what deletes, and the editor's keys honour it, but a command
/// writing through the handle does not ask: a formatting mark over a selection
/// replaced it, a renamed link replaced its words, and the table removals took the
/// cells with them. Insertions still go in, after the selection; the removals are
/// off. An ordinary editor is the control.
#[test]
fn always_forward_keeps_every_word_from_the_format_commands() {
    use teksilo::widgets::rich_text::CommandFilter;

    let (vm, editor, doc) = vm_over_doc("Roses are red");
    let handle = editor.handle();
    handle.set_command_filter(CommandFilter::ForwardOnly);

    handle.select_range(6, 9);
    vm.insert_mark("\u{a0}");
    assert_eq!(
        doc.to_plain_text().unwrap(),
        "Roses are\u{a0} red",
        "the mark goes in after the selected word, not over it"
    );

    handle.select_range(0, 5);
    vm.apply_link("Tulips", "https://example.org");
    assert!(
        doc.to_plain_text().unwrap().starts_with("Roses "),
        "the link goes onto the words in place, which stay"
    );

    // The table half on a fresh editor, caret at its start, as the table test above
    // does: there the new table holds the caret.
    let (vm, editor, _doc) = vm_over_doc("Hello");
    let handle = editor.handle();
    handle.set_command_filter(CommandFilter::ForwardOnly);
    vm.insert_table(2, 2);
    vm.refresh();
    assert!(handle.is_in_table(), "a table still goes in");
    assert!(vm.can_edit_table().get(), "and takes rows and columns");
    assert!(
        !vm.can_delete_in_table().get(),
        "but gives none up under Always forward"
    );
    let with_table = handle.to_djot();
    vm.remove_row();
    vm.remove_column();
    vm.remove_table();
    assert_eq!(handle.to_djot(), with_table, "the removals did nothing");

    handle.set_command_filter(CommandFilter::All);
    vm.refresh();
    assert!(vm.can_delete_in_table().get(), "control: with the game off");
    vm.remove_table();
    assert!(!handle.is_in_table(), "control: the table goes");
}

/// **The write mirrors follow the editor's filter, not only its text.**
///
/// They used to be re-read only past `refresh`'s gate, which moves with the text,
/// the caret and whether Undo is allowed. "Always forward" and read-only both refuse
/// Undo, so going from one to the other under a still caret passed nothing through,
/// and the rows kept offering a write the editor no longer took.
#[test]
fn the_write_mirrors_follow_the_filter_without_an_edit() {
    use teksilo::widgets::rich_text::CommandFilter;

    let (vm, editor, _doc) = vm_over_doc("Roses are red");
    let handle = editor.handle();
    vm.note_scene_focused(true);
    handle.set_command_filter(CommandFilter::ForwardOnly);
    vm.refresh();
    assert!(
        vm.can_edit().get() && vm.can_break_line().get() && vm.can_break_scene().get(),
        "Always forward takes writes"
    );

    handle.set_command_filter(CommandFilter::ReadOnly);
    vm.refresh();
    assert!(
        !vm.can_edit().get(),
        "read-only now, with nothing else moved"
    );
    assert!(!vm.can_break_line().get());
    assert!(!vm.can_break_scene().get());
}

/// Under "Always forward" the row takes nothing away: over a selection, the line break
/// goes in after it, as Shift+Enter does, rather than replacing the selected words.
#[test]
fn insert_line_break_keeps_a_selection_under_always_forward() {
    use teksilo::widgets::rich_text::CommandFilter;

    let (vm, editor, doc) = vm_over_doc("Roses are red");
    let handle = editor.handle();
    handle.set_command_filter(CommandFilter::ForwardOnly);
    handle.select_range(6, 9);
    vm.sync_now();
    assert!(vm.can_break_line().get());
    vm.insert_line_break();
    assert_eq!(doc.block_count(), 1);
    assert_eq!(doc.to_plain_text().unwrap(), "Roses are\u{2028} red");

    let (vm, editor, doc) = vm_over_doc("Roses are red");
    editor.handle().select_range(6, 9);
    vm.insert_line_break();
    assert_eq!(
        doc.to_plain_text().unwrap(),
        "Roses \u{2028} red",
        "positive control: with the game off, the line break replaces the selection"
    );
}

/// A synopsis is a real formatting target, not a second-class one: the
/// commands must reach it, and the surface must say what it is so the dock
/// drops the one group a synopsis has no use for.
///
/// This is the gap that shipped first time round — `App` could only ever
/// resolve a tab's *main prose* handle, so the caret sitting in a synopsis
/// produced `None` and the dock showed its empty state over perfectly
/// formattable text.
#[test]
fn a_synopsis_is_a_formattable_target_of_its_own_kind() {
    let doc = TextDocument::new();
    doc.set_markdown("a synopsis line")
        .and_then(crate::test_support::finish)
        .expect("import");
    let editor = RichTextEditor::editor(doc);
    editor.select_all();
    let handle = editor.handle();
    let vm = FormatViewModel::new(Rc::new(move || {
        (Some(handle.clone()), FormatSurface::Synopsis)
    }));

    vm.refresh();
    assert_eq!(vm.surface_signal().get(), FormatSurface::Synopsis);

    let g = vm.groups();
    assert!(
        g.marks.get() && g.lists.get(),
        "a synopsis is prose: marks and lists both apply"
    );
    assert!(
        g.block.get() && g.tables.get(),
        "and so do headings, alignment and tables — an outline and a beat \
             sheet are exactly what a synopsis is for"
    );
    assert!(
        !g.scene_breaks.get(),
        "only the scene breaks go, and only because the exporter never \
             scans a synopsis for their markers"
    );
    assert!(!g.empty.get(), "and it is emphatically not the empty state");

    // The commands reach it like any other editor.
    vm.toggle_bold();
    assert!(vm.bold().get(), "bold must apply to a synopsis");
    assert!(editor.handle().is_bold());
}

/// A note's synopsis classifies as `Synopsis`, never `Note` — the structural reason the
/// insert command cannot reach a synopsis box.
#[test]
fn a_notes_synopsis_classifies_as_synopsis_not_note() {
    let vm = FormatViewModel::new(Rc::new(|| (None, FormatSurface::None)));
    assert_eq!(
        vm.classify(EditorKind::Synopsis, FormatSurface::Note),
        FormatSurface::Synopsis,
        "the editor kind wins over the tab's own note-ness"
    );
    assert_eq!(
        vm.classify(EditorKind::Prose, FormatSurface::Note),
        FormatSurface::Note
    );
}

#[test]
fn surface_decides_which_groups_appear() {
    use FormatSurface::*;

    // Scene prose is the only place a scene break means anything — the same
    // predicate the compiler uses to decide what it scans.
    assert!(Scene.shows_scene_breaks());
    assert!(!Note.shows_scene_breaks());
    assert!(!Synopsis.shows_scene_breaks());

    // A synopsis is real prose, and gets every group a note does. Headings,
    // alignment and tables were once withheld here on the grounds that a
    // synopsis "is not chapter-structured"; an outline with levels and a
    // beat sheet in a table are both ordinary planning, and the compiler
    // pushes a synopsis through the same `push_prose` as a scene, so there
    // was nothing behind the restriction but the guess.
    assert!(Synopsis.shows_marks());
    assert!(Synopsis.shows_lists());
    assert!(Synopsis.shows_block());
    assert!(Synopsis.shows_tables());

    // Scene breaks are the whole of the difference between a synopsis and a
    // scene. If a second predicate ever narrows again, it needs a reason as
    // concrete as this one's.
    for surface in [Scene, Note, Synopsis] {
        assert!(surface.shows_block());
        assert!(surface.shows_tables());
    }

    // Marks and lists are the high-frequency groups: they never vanish while
    // there is anywhere to type, so moving between a scene and its synopsis
    // does not make the dock flicker.
    for surface in [Scene, Note, Synopsis] {
        assert!(surface.shows_marks());
        assert!(surface.shows_lists());
        assert!(!surface.is_empty());
    }

    // And nothing focused shows nothing at all.
    assert!(None.is_empty());
    assert!(!None.shows_marks());
    assert!(!None.shows_lists());
}

#[test]
fn the_surface_signal_only_fires_on_a_real_change() {
    let vm = vm_detached();
    assert_eq!(vm.surface_signal().get(), FormatSurface::None);
    vm.set_surface(FormatSurface::Scene);
    assert_eq!(vm.surface_signal().get(), FormatSurface::Scene);
    vm.set_surface(FormatSurface::Scene);
    assert_eq!(vm.surface_signal().get(), FormatSurface::Scene);
}

#[test]
fn losing_focus_clears_the_mirrors() {
    // A stale "bold" lingering over the empty state would be a lie about a
    // document the user is no longer in.
    let flip: Rc<Cell<bool>> = Rc::new(Cell::new(true));
    let doc = TextDocument::new();
    doc.set_markdown("Hello")
        .and_then(crate::test_support::finish)
        .expect("import");
    let editor = RichTextEditor::editor(doc);
    editor.select_all();
    editor.handle().set_bold(true);

    let handle = editor.handle();
    let gate = flip.clone();
    let vm = FormatViewModel::new(Rc::new(move || {
        if gate.get() {
            (Some(handle.clone()), FormatSurface::Scene)
        } else {
            (None, FormatSurface::None)
        }
    }));

    vm.refresh();
    assert!(vm.bold().get());

    flip.set(false);
    vm.refresh();
    assert!(!vm.bold().get(), "mirrors clear when the editor goes away");
}

#[test]
fn a_fresh_paragraph_reads_as_automatic_direction() {
    let (vm, _editor) = vm_over("Hello");
    vm.refresh();
    assert_eq!(vm.direction().get(), DIR_AUTO);
    assert!(!vm.dir_rtl().get());
}

#[test]
fn pinning_a_direction_is_reported_back() {
    let (vm, _editor) = vm_over("Hello");
    vm.refresh();

    vm.set_direction(DIR_RTL);
    vm.refresh();
    assert_eq!(vm.direction().get(), DIR_RTL);
    assert!(vm.dir_rtl().get(), "the dock toggle should light up");

    vm.set_direction(DIR_LTR);
    vm.refresh();
    assert_eq!(vm.direction().get(), DIR_LTR);
    assert!(
        !vm.dir_rtl().get(),
        "an explicit left-to-right is not right-to-left"
    );
}

#[test]
fn automatic_is_a_state_the_writer_can_get_back_to() {
    // The reason `clear_direction` had to exist: pinning
    // left-to-right is *not* the same as never having chosen, and
    // only an unset direction lets Arabic auto-detect as RTL.
    let (vm, _editor) = vm_over("Hello");
    vm.refresh();

    vm.set_direction(DIR_RTL);
    vm.refresh();
    assert_eq!(vm.direction().get(), DIR_RTL);

    vm.set_direction(DIR_AUTO);
    vm.refresh();
    assert_eq!(
        vm.direction().get(),
        DIR_AUTO,
        "choosing Automatic must unset the direction, not pin LTR"
    );
    assert!(!vm.dir_rtl().get());
}

#[test]
fn the_dock_toggle_flips_between_rtl_and_automatic() {
    let (vm, _editor) = vm_over("Hello");
    vm.refresh();

    vm.toggle_direction();
    vm.refresh();
    assert_eq!(vm.direction().get(), DIR_RTL);

    // Off returns to automatic rather than pinning left-to-right —
    // the writer is undoing a choice, not making the opposite one.
    vm.toggle_direction();
    vm.refresh();
    assert_eq!(vm.direction().get(), DIR_AUTO);
}

#[test]
fn clearing_formatting_also_unsets_the_direction() {
    let (vm, _editor) = vm_over("Hello");
    vm.refresh();
    vm.set_direction(DIR_RTL);
    vm.refresh();

    vm.clear_formatting();
    assert_eq!(
        vm.direction().get(),
        DIR_AUTO,
        "clear formatting must unset the direction, not leave the \
             paragraph pinned right-to-left"
    );
}

/// A footnote binding over a `Content` row with a known id.
fn binding_over(content_id: u64) -> crate::footnotes::FootnoteBinding {
    let ctx = Rc::new(frontend::AppContext::new());
    let docs = crate::models::OpenDocsStore::new(ctx.clone());
    let model = crate::models::FootnotesListModel::new(
        ctx.clone(),
        crate::app_ids::AppIds::new(),
        docs.clone(),
    );
    let vm = crate::footnotes::FootnotesViewModel::new(model, docs, Signal::new(None));
    vm.binding(crate::singles::SingleContent::from_id(ctx, content_id))
}

/// A footnote goes into the editor the **caret** is in, and annotates *that*
/// editor's `Content` row.
///
/// The regression this pins is the one that shipped: the command resolved its
/// handle from the focused *tab* instead, which in a stream is the container's
/// prose rather than the row being typed in — and which reports a caret of 0
/// for an editor nobody is in. Every marker landed at the top of the document,
/// wherever the writer had actually put the caret.
#[test]
fn a_footnote_targets_the_focused_editors_own_content_row() {
    let vm = vm_detached();
    let (synopsis_id, prose_id) = two_ids();
    let synopsis = RichTextEditor::editor(TextDocument::new());
    let prose = RichTextEditor::editor(TextDocument::new());
    let (sh, ph) = (synopsis.handle(), prose.handle());
    vm.register(synopsis_id, sh.clone(), EditorKind::Synopsis);
    vm.set_registered_footnotes(synopsis_id, binding_over(11));
    vm.register(prose_id, ph.clone(), EditorKind::Prose);
    vm.set_registered_footnotes(prose_id, binding_over(22));

    assert!(
        vm.footnote_target().is_none(),
        "nothing focused and nothing latched: refusing is the honest answer, \
             and inserting into an arbitrary editor at its stale caret is not"
    );

    // The prose editor wins, and hands back *its own* door — the identity
    // that matters is which registration answered, since the row behind it
    // may not even exist yet (see `FootnoteBinding::ensure_content_id`).
    ph.focused_signal().set(true);
    let (handle, _) = vm.footnote_target().expect("the focused prose editor");
    assert!(
        handle.focused_signal().get(),
        "resolved an editor that is not the one holding the caret"
    );

    // Reaching the menu takes focus away; the latch carries the command through.
    ph.focused_signal().set(false);
    assert!(
        vm.footnote_target().is_some(),
        "the latch must survive the menu overlay taking focus"
    );

    // A synopsis is planning text: a note attached there prints into a
    // synopsis export and nowhere in the book.
    sh.focused_signal().set(true);
    assert!(
        vm.footnote_target().is_none(),
        "a synopsis is not where a footnote goes"
    );
}

/// An editor with no footnote door at all is not a target: the surfaces that
/// have one are the prose surfaces, and guessing a row for the others is how
/// a note would end up on a different scene than its marker.
#[test]
fn an_editor_with_no_footnote_binding_is_not_a_target() {
    let vm = vm_detached();
    let (id, _) = two_ids();
    let editor = RichTextEditor::editor(TextDocument::new());
    let handle = editor.handle();
    vm.register(id, handle.clone(), EditorKind::Prose);
    handle.focused_signal().set(true);
    assert!(vm.footnote_target().is_none());
}

// ── Links ───────────────────────────────────────────────────────
//
// The Link command is the only formatting command that carries data, so it is
// the only one with real branching: link the selection, link at a bare caret,
// edit an existing link's destination, rename its text, remove it. Each branch
// is asserted through the document's own Djot, which is what a save writes.

/// A view-model over one editor with the caret parked at `position` and
/// nothing selected — the shape "the caret is inside a link" needs.
fn vm_at(text: &str, position: usize) -> (FormatViewModel, RichTextEditor, EditorHandle) {
    let doc = TextDocument::new();
    doc.set_djot(text)
        .and_then(crate::test_support::finish)
        .expect("import");
    let editor = RichTextEditor::editor(doc);
    let handle = editor.handle();
    handle.select_range(position, position);
    let h = handle.clone();
    let vm = FormatViewModel::new(Rc::new(move || (Some(h.clone()), FormatSurface::Scene)));
    (vm, editor, handle)
}

#[test]
fn linking_a_selection_wraps_exactly_it() {
    let (vm, _editor, handle) = vm_at("Read the manual today", 0);
    handle.select_range(9, 15);

    vm.apply_link("manual", "https://example.com");

    assert_eq!(
        handle.to_djot().trim(),
        "Read the [manual](https://example.com) today"
    );
}

#[test]
fn linking_keeps_formatting_already_on_the_words() {
    // The reason the link is applied as a format rather than by reinserting
    // the text: retyping the words would drop the italic they carry.
    let (vm, _editor, handle) = vm_at("Read the _manual_ today", 0);
    handle.select_range(9, 15);

    vm.apply_link("manual", "https://example.com");

    assert_eq!(
        handle.to_djot().trim(),
        "Read the _[manual](https://example.com)_ today"
    );
}

#[test]
fn linking_at_a_bare_caret_inserts_the_name() {
    let (vm, _editor, handle) = vm_at("Read  today", 5);

    vm.apply_link("the manual", "https://example.com");

    assert_eq!(
        handle.to_djot().trim(),
        "Read [the manual](https://example.com) today"
    );
}

#[test]
fn editing_a_links_destination_leaves_its_words_alone() {
    let (vm, _editor, handle) = vm_at("Read [the manual](https://old.example) today", 10);

    // The caret is inside the link and the name is unchanged, so this is a
    // pure format merge — no text is rewritten.
    vm.apply_link("the manual", "https://new.example");

    assert_eq!(
        handle.to_djot().trim(),
        "Read [the manual](https://new.example) today"
    );
}

#[test]
fn renaming_a_link_replaces_only_its_own_words() {
    let (vm, _editor, handle) = vm_at("Read [the manual](https://example.com) today", 10);

    vm.apply_link("the handbook", "https://example.com");

    assert_eq!(
        handle.to_djot().trim(),
        "Read [the handbook](https://example.com) today"
    );
}

#[test]
fn editing_a_link_split_by_a_mark_rewrites_the_whole_link() {
    // The extent has to coalesce across the runs the italic split the link
    // into, or a rename would rewrite one fragment and leave the rest linked.
    let (vm, _editor, handle) = vm_at("Read [the _long_ manual](https://example.com) now", 12);

    vm.apply_link("the handbook", "https://example.com");

    assert_eq!(
        handle.to_djot().trim(),
        "Read [the handbook](https://example.com) now"
    );
}

#[test]
fn removing_a_link_keeps_its_words() {
    let (vm, _editor, handle) = vm_at("Read [the manual](https://example.com) today", 10);

    vm.remove_link();

    assert_eq!(handle.to_djot().trim(), "Read the manual today");
}

#[test]
fn the_link_mirror_reports_whether_the_caret_is_on_one() {
    let (vm, _editor, handle) = vm_at("Read [the manual](https://example.com) today", 10);
    vm.refresh();
    assert!(vm.link().get(), "the caret is inside the link");

    handle.select_range(1, 1);
    vm.refresh();
    assert!(!vm.link().get(), "the caret is out in plain prose");
}

#[test]
fn the_link_request_pre_fills_from_the_link_under_the_caret() {
    let (vm, _editor, _handle) = vm_at("Read [the manual](https://example.com) today", 10);

    let req = vm.link_request().expect("an editor is focused");
    assert_eq!(req.name, "the manual");
    assert_eq!(req.href, "https://example.com");
    assert!(
        req.editing,
        "an existing link is an edit, and offers removal"
    );
}

#[test]
fn the_link_request_pre_fills_from_the_selection_when_there_is_no_link() {
    let (vm, _editor, handle) = vm_at("Read the manual today", 0);
    handle.select_range(9, 15);

    let req = vm.link_request().expect("an editor is focused");
    assert_eq!(req.name, "manual", "the selected words become the name");
    assert!(req.href.is_empty());
    assert!(!req.editing, "a fresh link offers no removal");
}

#[test]
fn clearing_formatting_takes_the_link_off_too() {
    // "Plain prose" means plain: a link left behind by Clear formatting would
    // be a surprise, and the writer has no other way to reach it from there.
    let (vm, _editor, handle) = vm_at("Read [the manual](https://example.com) today", 10);

    vm.clear_formatting();

    assert_eq!(handle.to_djot().trim(), "Read the manual today");
}

#[test]
fn the_link_mirror_is_the_signal_the_dock_and_menu_bind() {
    // The Link command travels by intent, so it cannot use `toggle_button`'s
    // constructor — which is how its button first shipped with no state at all,
    // silently inert while every other mark lit up. This pins the property
    // those two surfaces depend on: the signal a *caller* holds is the one that
    // moves, so a button or a menu row bound to it reflects the document.
    let (vm, _editor, handle) = vm_at("Read [the manual](https://example.com) today", 1);

    // Held the way `intent_toggle_button(.., vm.link(), ..)` and the menu's
    // `.checked(f.link())` hold it: cloned once, up front, never re-read.
    let bound = vm.link();
    vm.refresh();
    assert!(!bound.get(), "the caret starts out in plain prose");

    handle.select_range(10, 10);
    vm.refresh();
    assert!(
        bound.get(),
        "moving the caret into a link must reach a signal cloned before the move"
    );

    handle.select_range(1, 1);
    vm.refresh();
    assert!(!bound.get(), "and leaving it must clear the same signal");
}

/// A typography bundle for a registered editor, told apart by its kind.
fn bundle(kind: crate::settings::TypographyKind) -> crate::settings::EditorTypography {
    crate::settings::EditorTypography {
        font_family: Signal::new("Literata".to_string()),
        size: Signal::new(1.0),
        line_height: Signal::new(1.5),
        first_line_indent: Signal::new(0.0),
        para_spacing_before: Signal::new(0.0),
        para_spacing_after: Signal::new(0.0),
        justify_new_text: Signal::new(false),
        ink: None,
        size_range: crate::settings::TypographySizeRange::standard(kind, 1.0),
    }
}

/// Ctrl+= must resize the editor the writer is actually in — which in a stream
/// or on a corkboard is a *row*, not the tab. The registry is the only thing
/// that can tell those apart, which is why the size commands resolve through it
/// rather than through the focused tab.
#[test]
fn the_size_commands_resolve_the_focused_editors_own_bundle() {
    let vm = vm_detached();
    let (prose_id, synopsis_id) = two_ids();
    let (_prose_editor, prose) = loose_editor("Manuscript prose");
    let (_syn_editor, synopsis) = loose_editor("A summary");

    vm.register(prose_id, prose.clone(), EditorKind::Prose);
    vm.set_registered_typography(prose_id, bundle(crate::settings::TypographyKind::Scene));
    vm.register(synopsis_id, synopsis.clone(), EditorKind::Synopsis);
    vm.set_registered_typography(
        synopsis_id,
        bundle(crate::settings::TypographyKind::Synopsis),
    );

    prose.focused_signal().set(true);
    assert_eq!(
        vm.focused_typography().map(|t| t.size_range.kind),
        Some(crate::settings::TypographyKind::Scene),
    );

    prose.focused_signal().set(false);
    synopsis.focused_signal().set(true);
    assert_eq!(
        vm.focused_typography().map(|t| t.size_range.kind),
        Some(crate::settings::TypographyKind::Synopsis),
        "focus moving to the synopsis must re-point the size commands"
    );
}

/// Reaching the command through the View menu takes focus off the editor before
/// the action runs. The sticky latch is what keeps it working — the same latch
/// the mark commands already rely on, reused deliberately rather than duplicated.
#[test]
fn the_size_commands_survive_the_menu_stealing_focus() {
    let vm = vm_detached();
    let (id, _other) = two_ids();
    let (_editor, handle) = loose_editor("Manuscript prose");

    vm.register(id, handle.clone(), EditorKind::Prose);
    vm.set_registered_typography(id, bundle(crate::settings::TypographyKind::Notes));

    handle.focused_signal().set(true);
    assert!(vm.focused_typography().is_some(), "latch it while focused");

    // Opening the menu blurs the editor; nothing else takes focus.
    handle.focused_signal().set(false);
    assert_eq!(
        vm.focused_typography().map(|t| t.size_range.kind),
        Some(crate::settings::TypographyKind::Notes),
        "the latched editor must still answer once the menu has focus"
    );
}

/// A registered surface with no size preference of its own — the search preview
/// band registers for the formatting commands but honours no typography — must
/// report nothing rather than let the commands resize some other editor.
#[test]
fn a_registered_surface_without_typography_resizes_nothing() {
    let vm = vm_detached();
    let (id, _other) = two_ids();
    let (_editor, handle) = loose_editor("A search hit in context");

    vm.register(id, handle.clone(), EditorKind::Prose);
    handle.focused_signal().set(true);

    assert!(
        vm.focused_typography().is_none(),
        "no bundle registered means nothing for the size commands to move"
    );
}

/// Nothing focused and nothing ever latched: the commands no-op.
#[test]
fn nothing_focused_resizes_nothing() {
    let vm = vm_detached();
    assert!(vm.focused_typography().is_none());
}

/// **The two lookups answer different questions, and only one of them is scope-free.**
///
/// `document_view` is for the row's text, which every view of it shares; `handle_for_item`
/// is for a position in that text, which they do not share. Confusing them is how a lane
/// came to convert offsets against a column nobody was looking at, so this pins that
/// `document_view` takes no scope and `handle_for_item` still demands one.
#[test]
fn the_document_lookup_is_scope_free_and_the_position_one_is_not() {
    let vm = FormatViewModel::detached();
    // Nothing registered: both answer `None`, and neither invents a handle.
    assert!(vm.document_view(1, EditorKind::Prose).is_none());
    assert!(vm.handle_for_item(1, EditorKind::Prose, None).is_none());
}

/// The writing game is not escapable through the view-model.
///
/// `undo_editor` is now the **only** door this view-model has onto undo — the
/// dock's History buttons are gone and `undo`/`redo` with them — so the
/// `command_filter` gate inside it stopped being belt-and-braces and became the
/// thing that makes `ProseDomain::frozen()` mean something. "Always forward"
/// switches that filter while the caret and the document both stand still, so
/// nothing else in the chain would notice.
#[test]
fn undo_editor_refuses_a_frozen_editor() {
    use teksilo::widgets::rich_text::CommandFilter;

    let (vm, editor) = vm_over("one");
    let handle = editor.handle();
    editor.select_all();
    handle.set_bold(true);
    assert!(handle.is_bold());
    assert!(!vm.history_frozen(), "nothing is frozen yet");

    handle.set_command_filter(CommandFilter::ForwardOnly);
    assert!(vm.history_frozen(), "the game freezes this editor");
    vm.undo_editor();
    assert!(
        handle.is_bold(),
        "the writing game is not escapable through the view-model"
    );

    handle.set_command_filter(CommandFilter::All);
    assert!(!vm.history_frozen());
    vm.undo_editor();
    assert!(
        !handle.is_bold(),
        "positive control: with the game off the same call really does step back"
    );
}

/// The Edit menu reads whether there is something to take back from these mirrors,
/// and the editor publishes it through a debounce of up to 150 ms, so it can move after
/// the frame the edit moved `format_version` or the caret on. Refreshed only behind that
/// gate, the mirrors kept their old answer until the caret next moved: Redo stayed
/// unavailable after an undo.
#[test]
fn the_history_mirrors_follow_what_the_editor_publishes_after_its_debounce() {
    let (handle, tree) = laid_out_at("Phileas Fogg", 400.0);
    let resolved = handle.clone();
    let vm = FormatViewModel::new(Rc::new(move || {
        (Some(resolved.clone()), FormatSurface::Scene)
    }));
    // More frames than the debounce window, the way a pumped window runs them.
    let frames = || {
        for _ in 0..8 {
            tree.frame_tick().set(0.05);
            vm.refresh();
        }
    };

    frames();
    assert!(!vm.can_undo().get(), "a text just opened has no history");

    handle.select_range(0, 7);
    vm.toggle_bold();
    frames();
    assert!(vm.can_undo().get(), "the Bold can be taken back");
    assert!(!vm.can_redo().get(), "and there is nothing to redo yet");

    // As Ctrl+Z does it: the focused editor answers the chord itself, so nothing here
    // runs `sync_now`.
    handle.undo();
    frames();
    assert!(vm.can_redo().get(), "the Bold can be put back");
    assert!(!vm.can_undo().get(), "and the history is empty again");
}

/// What the Go pair's Alt+Up/Alt+Down are gated on. It follows the live focus
/// and is never latched: the moment the writer moves to the binder, the chord
/// must belong to the binder, unlike `has_caret_target`, which deliberately
/// outlives the focus loss a menu causes.
#[test]
fn writing_focused_follows_the_keyboard_focus_and_is_never_latched() {
    let (_editor, handle) = loose_editor("tab prose");
    let resolved = handle.clone();
    let vm = FormatViewModel::new(Rc::new(move || {
        (Some(resolved.clone()), FormatSurface::Scene)
    }));
    let (id, _) = two_ids();
    vm.register(id, handle.clone(), EditorKind::Prose);

    vm.refresh();
    assert!(
        !vm.writing_focused().get(),
        "the resolver's tab editor alone is not a focused editor"
    );

    handle.focused_signal().set(true);
    vm.refresh();
    assert!(vm.writing_focused().get(), "the writer is in the editor");

    handle.focused_signal().set(false);
    vm.refresh();
    assert!(
        !vm.writing_focused().get(),
        "focus has left the editor, and the latch must not keep the chord from the binder"
    );
    assert!(
        vm.has_caret_target().get(),
        "the premise: the caret latch itself does outlive the focus"
    );
}

/// A scratchpad is formatted as a synopsis, takes no footnote even with a binding, and
/// is the target of Ctrl+= for its **own** bundle only.
#[test]
fn a_scratchpad_is_a_synopsis_surface_with_no_footnote_and_its_own_size_bundle() {
    let (_tab_editor, tab_handle) = loose_editor("tab prose");
    let resolved = tab_handle.clone();
    let vm = FormatViewModel::new(Rc::new(move || {
        (Some(resolved.clone()), FormatSurface::Scene)
    }));
    let w = ids(2);
    let (_notes_editor, notes) = loose_editor("a note");
    let (_pad_editor, pad) = loose_editor("jotted down");
    vm.register(w[0], notes.clone(), EditorKind::Prose);
    vm.set_registered_typography(w[0], bundle(crate::settings::TypographyKind::Notes));
    vm.register(w[1], pad.clone(), EditorKind::Scratchpad);
    vm.set_registered_typography(w[1], bundle(crate::settings::TypographyKind::Scratchpad));
    // Even with a footnote door on it, the registry must refuse it.
    vm.set_registered_footnotes(w[1], binding_over(33));

    pad.focused_signal().set(true);
    assert_eq!(
        vm.target().1,
        FormatSurface::Synopsis,
        "the resolver said Scene; the scratchpad classifies as a synopsis"
    );
    assert!(
        vm.footnote_target().is_none(),
        "a footnote must never go into a scratchpad"
    );
    assert_eq!(
        vm.focused_typography().map(|t| t.size_range.kind),
        Some(crate::settings::TypographyKind::Scratchpad),
        "Ctrl+= in a scratchpad must resolve the scratchpad bundle, not Notes"
    );
    vm.toggle_bold();
    assert!(pad.is_bold(), "the focused scratchpad took the command");
    assert!(!tab_handle.is_bold());

    pad.focused_signal().set(false);
    notes.focused_signal().set(true);
    assert_eq!(
        vm.focused_typography().map(|t| t.size_range.kind),
        Some(crate::settings::TypographyKind::Notes),
    );
}

/// A scratchpad is registered with no item, so it answers no `(item, kind)` lookup
/// whatever kind or item is asked for: the margin lane, the comment layer and the cast
/// overlay must never be handed it as an item's text.
#[test]
fn a_scratchpad_answers_no_item_lookup() {
    let vm = vm_detached();
    let w = ids(1);
    let (_editor, pad) = loose_editor("jotted down");
    vm.register(w[0], pad, EditorKind::Scratchpad);

    for item in [0, 1, 11, 33] {
        for kind in [
            EditorKind::Prose,
            EditorKind::Synopsis,
            EditorKind::Scratchpad,
        ] {
            assert!(
                vm.handle_for_item(item, kind, None).is_none(),
                "{item} {kind:?}"
            );
            assert!(vm.document_view(item, kind).is_none(), "{item} {kind:?}");
        }
    }
    assert!(vm.handles_by_item(EditorKind::Scratchpad).is_empty());
    assert!(vm.handles_by_item(EditorKind::Prose).is_empty());
    assert!(vm.handles_by_item(EditorKind::Synopsis).is_empty());
}

/// **The caret's item is the tab editor the writer is typing in, and nothing else.**
///
/// What the Scratchpad dock follows inside a Full Chapter: the row with the caret. It
/// is live, so it goes back to `None` when focus leaves the editors, and it never names
/// the scratchpad editor (registered with no anchor and as a scratchpad) or an editor in
/// a dock (the search preview band, which shows an item's text but is not where the
/// writer is writing). Either reads as "not in a tab", so the dock keeps its row.
#[test]
fn the_caret_item_is_the_tab_editor_with_focus_and_never_a_dock() {
    let (_row_a, a_handle) = loose_editor("row one");
    let (_row_b, b_handle) = loose_editor("row two");
    let (_preview, preview_handle) = loose_editor("row two, in the preview band");
    let (_pad, pad_handle) = loose_editor("notes");
    let vm = FormatViewModel::new(Rc::new(|| (None, FormatSurface::None)));
    let w = ids(4);
    // Rows 11 and 22 of chapter 5's Full Chapter.
    let chapter = crate::margin_lane::LaneScope::in_tab(5);
    vm.register(w[0], a_handle.clone(), EditorKind::Prose);
    vm.set_registered_anchor(w[0], crate::margin_lane::LaneAnchor::new(11, chapter));
    vm.register(w[1], b_handle.clone(), EditorKind::Synopsis);
    vm.set_registered_anchor(w[1], anchor(22));
    vm.register(w[2], preview_handle.clone(), EditorKind::Prose);
    vm.set_registered_anchor(w[2], anchor(22));
    vm.set_registered_in_dock(w[2]);
    vm.register(w[3], pad_handle.clone(), EditorKind::Scratchpad);

    vm.refresh();
    assert_eq!(vm.caret_item().get(), None, "nothing focused");

    a_handle.focused_signal().set(true);
    vm.refresh();
    assert_eq!(
        vm.caret_item().get(),
        Some(CaretItem {
            item: 11,
            tab: Some(5)
        }),
        "the row, and the tab whose stream it is a row of"
    );

    a_handle.focused_signal().set(false);
    b_handle.focused_signal().set(true);
    vm.refresh();
    assert_eq!(
        vm.caret_item().get(),
        Some(CaretItem {
            item: 22,
            tab: None
        }),
        "a synopsis row counts too; a surface no tab built names no tab"
    );

    b_handle.focused_signal().set(false);
    pad_handle.focused_signal().set(true);
    vm.refresh();
    assert_eq!(
        vm.caret_item().get(),
        None,
        "the scratchpad is no tab editor"
    );

    pad_handle.focused_signal().set(false);
    preview_handle.focused_signal().set(true);
    vm.refresh();
    assert_eq!(vm.caret_item().get(), None, "neither is the preview band");
}

/// **A name goes where "Add as note" files from**: a text, a synopsis, never the
/// scratchpad; and the Insert a name shortcut is live only while there is such a text.
#[test]
fn the_story_bible_names_go_into_an_items_text_and_not_a_scratchpad() {
    let vm = vm_detached();
    let w = ids(2);
    let (_scene_editor, scene) = loose_editor("scene text");
    let (_pad_editor, pad) = loose_editor("jotted down");
    vm.register(w[0], scene.clone(), EditorKind::Prose);
    vm.register(w[1], pad.clone(), EditorKind::Scratchpad);

    vm.refresh();
    assert!(!vm.can_insert_name().get(), "no caret anywhere yet");

    pad.focused_signal().set(true);
    vm.refresh();
    assert!(vm.name_target().is_none(), "never into a scratchpad");
    assert!(!vm.can_insert_name().get());

    pad.focused_signal().set(false);
    scene.focused_signal().set(true);
    vm.refresh();
    assert_eq!(
        vm.name_target().map(|h| h.to_plain_text()),
        Some("scene text".to_string())
    );
    assert!(vm.can_insert_name().get());
}
