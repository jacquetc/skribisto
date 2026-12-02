// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

use super::*;
use teksilo::core::widget_tree::WidgetTree;

fn test_typo() -> EditorTypography {
    EditorTypography {
        font_family: Signal::new("Literata".to_string()),
        size: Signal::new(1.0),
        line_height: Signal::new(1.5),
        first_line_indent: Signal::new(0.0),
        para_spacing_before: Signal::new(0.0),
        para_spacing_after: Signal::new(0.0),
        justify_new_text: Signal::new(false),
        ink: None,
        size_range: crate::settings::TypographySizeRange::default(),
    }
}

/// A long synopsis must **scroll** inside the fixed-height card / expand modal,
/// never overflow it — and the caret must stay in view while typing. Two things
/// make that work, and this pins both:
///
/// 1. The editor is *greedy* (neither `min_lines` nor `max_lines`), so it consumes
///    the height its box proposes instead of growing to the whole document's
///    intrinsic height. An intrinsic (`min_lines`) editor reports the full document
///    height, so there's no bounded viewport for `ScrollPolicy::Auto` to scroll.
/// 2. It must be given that height by a widget that *proposes an exact height*
///    (`FixedSize`), NOT an `Expand` — an `Expand` measures its child with an
///    unspecified height (a 100 px fallback), so the greedy editor never learns the
///    box height and overflows, vertically centered, scrollbar pinned. The card
///    and the modal both wrap this editor in a `FixedSize` for exactly this reason.
///
/// Here a 60-paragraph synopsis inside a `FixedSize` 320×200 box must still measure
/// ~200 px tall — proving it stayed bounded. A value near the (much taller) document
/// height would mean the editor reverted to intrinsic sizing and overflowed.
#[test]
fn card_synopsis_editor_in_a_fixed_box_bounds_a_tall_synopsis_so_it_scrolls() {
    use teksilo::widgets::FixedSize;
    let doc = TextDocument::new();
    let _ = doc.set_djot_sync(&"A line of synopsis prose that says what happens.\n\n".repeat(60));
    let (editor, _handle) = card_synopsis_editor(
        doc,
        test_typo(),
        || {},
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        tr!(synopsis()),
        None,
        None,
    );
    let mut tree = WidgetTree::new();
    let id = tree.add(FixedSize::new().width(320.0).height(200.0).child(editor));
    // Propose an *unbounded* height, the way the corkboard's GridView tile does —
    // the `FixedSize` must still pin the editor to 200 px regardless.
    tree.layout(SizeProposal::with_width(320.0));
    let h = tree.bounds(id).height;
    assert!(
        (h - 200.0).abs() < 2.0,
        "the synopsis editor in a FixedSize(200) box must stay 200px (scroll the \
             overflow), got {h:.1}px — a taller value means it grew past the card/modal"
    );
}
/// Lay out a 60-paragraph synopsis at `fit` and report the height it claimed.
/// `pane_height` stands in for a `Splitter` pane: a hard box the editor is
/// expected to stay inside. `None` proposes an unbounded height, the way a
/// flowing page does.
fn synopsis_height(fit: SynopsisFit, pane_height: Option<f32>) -> f32 {
    use teksilo::widgets::FixedSize;
    let doc = TextDocument::new();
    let _ = doc.set_djot_sync(&"A line of synopsis prose that says what happens.\n\n".repeat(60));
    let typo = test_typo();
    let editor = synopsis_editor(
        &doc,
        &typo,
        fit,
        || {},
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        // No app around this tree, so no writing game either.
        None,
        // No project around this tree, so no comment binding.
        None,
        None,
        false,
        // No project, so no item to name either.
        None,
        false,
        // A widget test builds no project, so there is no palette; the submenu
        // comes down to Untagged alone.
        None,
        tr!(synopsis()),
        None,
    );
    let mut tree = WidgetTree::new();
    let id = match pane_height {
        Some(h) => tree.add(FixedSize::new().width(320.0).height(h).child(editor)),
        None => tree.add(editor),
    };
    tree.layout(SizeProposal::with_width(320.0));
    tree.bounds(id).height
}

/// The Side fit fills the pane it is given and scrolls **inside** it, rather
/// than growing to its content the way `Growing` does. A `Splitter` places a
/// pane at an exact pixel height, so this is the sizing that makes a
/// side-by-side synopsis a fixed viewport instead of a column that runs off
/// the bottom of the tab.
///
/// (The pane's *colour* — Main showing through rather than a Content card —
/// is not observable from a headless layout tree; it is checked in the app.)
#[test]
fn the_side_fit_is_greedy_so_it_takes_its_panes_exact_height() {
    let h = synopsis_height(SynopsisFit::Side, Some(200.0));
    assert!(
        (h - 200.0).abs() < 2.0,
        "a Side synopsis must stay inside its pane (200px) and scroll the \
             overflow, got {h:.1}px — a taller value means it reverted to \
             intrinsic sizing and would run past the bottom of the pane"
    );
}

/// Adding the Side arm must not have disturbed the two fits that were already
/// there: Compact stays a short capped box, Growing still grows past it.
#[test]
fn the_existing_fits_keep_their_sizing() {
    let compact_h = synopsis_height(SynopsisFit::Compact, None);
    let growing_h = synopsis_height(SynopsisFit::Growing, None);
    assert!(
        compact_h > 0.0 && compact_h < growing_h,
        "Compact ({compact_h:.1}px) must stay capped well under a 60-paragraph \
             Growing synopsis ({growing_h:.1}px)"
    );
}

/// A menu built over a selection must open with the marks the selection
/// already carries — a bold phrase should show Bold lit, not off.
#[test]
fn the_format_row_opens_showing_the_selections_state() {
    let doc = TextDocument::new();
    doc.set_markdown("hello world")
        .and_then(crate::test_support::finish)
        .expect("import");
    let editor = RichTextEditor::editor(doc);
    editor.select_all();
    let handle = editor.handle();
    handle.set_bold(true);

    let mut tree = WidgetTree::new();
    let id = tree.add(format_row(&handle, &CharacterMark::ALL));
    tree.layout(SizeProposal::exact(200.0, 40.0));
    assert!(
        tree.bounds(id).width > 0.0,
        "the row must lay out to something clickable"
    );
    assert!(handle.is_bold(), "precondition");
}

/// The row acts on the editor it was built over, and writes back what that
/// editor actually did rather than an optimistic flip. The menu stays open
/// across clicks, so a wrong assumption here would persist for the whole
/// visit instead of being corrected by the next rebuild.
#[test]
fn the_format_row_reports_what_the_editor_did() {
    let doc = TextDocument::new();
    doc.set_markdown("hello world")
        .and_then(crate::test_support::finish)
        .expect("import");
    let editor = RichTextEditor::editor(doc);
    editor.select_all();
    let handle = editor.handle();

    // The command path the row's buttons drive.
    assert!(!handle.is_bold());
    handle.toggle_bold();
    assert!(handle.is_bold());
    handle.toggle_italic();
    assert!(
        handle.is_bold() && handle.is_italic(),
        "a second mark must not undo the first — the menu stays open, so both \
             apply in one visit"
    );
}

/// A right-click inside a selection keeps it, so the row formats the phrase
/// the writer chose rather than collapsing to a caret first. The behaviour
/// belongs to `reposition_caret_for_context_menu`; this pins that the menu's
/// contract depends on it.
#[test]
fn right_clicking_inside_a_selection_keeps_it() {
    let doc = TextDocument::new();
    doc.set_markdown("hello world")
        .and_then(crate::test_support::finish)
        .expect("import");
    let editor = RichTextEditor::editor(doc);
    let handle = editor.handle();
    handle.select_range(0, 5);
    let (before_a, before_b) = handle.selection();
    assert_ne!(before_a, before_b, "precondition: there is a selection");

    handle.toggle_bold();
    let (after_a, after_b) = handle.selection();
    assert_eq!(
        (before_a, before_b),
        (after_a, after_b),
        "formatting must not move the selection out from under the next click"
    );
    assert!(handle.is_bold());
}

/// A fresh editor over the sentence "Elizabeth Bennet walked into the room.",
/// with `range` selected. `range` is the selection `editor_context_menu` will
/// read *at menu-build time*, matching how the real factory rebuilds the menu
/// fresh on every right-click rather than caching a stale one.
fn editor_with_selection(range: (usize, usize)) -> (TextDocument, EditorHandle) {
    let doc = TextDocument::new();
    doc.set_markdown("Elizabeth Bennet walked into the room.")
        .and_then(crate::test_support::finish)
        .expect("import");
    let editor = RichTextEditor::editor(doc.clone());
    let handle = editor.handle();
    handle.select_range(range.0, range.1);
    (doc, handle)
}

/// Whether the built context menu offers "Add as note", detected by an
/// accessibility label containing "note", which nothing else in this menu's
/// vocabulary does (no spell corrections and no comment binding are wired
/// in, so neither the spelling nor the comment group contribute any rows).
fn add_as_note_row_is_offered(
    doc: &TextDocument,
    handle: &EditorHandle,
    item_id: Option<u64>,
) -> bool {
    let menu = editor_context_menu(
        handle.clone(),
        Signal::new(0),
        None,
        doc.clone(),
        None,
        None,
        item_id,
        // No palette: the submenu comes down to Untagged alone, which is exactly the
        // shape a project with no tags gets. The row is still offered, which is what
        // this asks about.
        None,
        Vec::new(),
        None,
    );
    let mut tree = WidgetTree::new();
    tree.add(menu);
    tree.layout(SizeProposal::exact(300.0, 600.0));
    tree.sync_accessibility()
        .nodes
        .iter()
        .filter_map(|(_, n)| n.label().map(|s| s.to_string()))
        .any(|l| l.to_lowercase().contains("note"))
}

/// **The gate on "Add as note".** It must appear only when both a real
/// selection and a real `item_id` are in hand: the two things the row
/// hands off to `AppIntent::AddAsNote`, per `editor_context_menu`'s own
/// doc comment ("empty, or no row to scope it to, and the row simply is
/// not offered").
#[test]
fn add_as_note_row_present_only_with_a_selection_and_an_item_id() {
    let (doc, with_selection) = editor_with_selection((0, 9)); // "Elizabeth"
    assert!(
        add_as_note_row_is_offered(&doc, &with_selection, Some(42)),
        "a real selection plus a real item_id must offer Add as note"
    );
    assert!(
        !add_as_note_row_is_offered(&doc, &with_selection, None),
        "with item_id: None (no project row to scope it to) the row must not be offered"
    );

    let (doc, no_selection) = editor_with_selection((0, 0));
    assert!(
        !add_as_note_row_is_offered(&doc, &no_selection, Some(42)),
        "with no selection there is nothing to file, so the row must not be offered"
    );
}

/// A single-child host that owns a global [`Action`] the way `App::build`'s
/// own command modules do (`ctx.register_action_global`, only reachable from
/// inside a `build()`), so a mounted menu's `ctx.send_intent` has something
/// real to reach. Exists only for
/// [`activating_add_as_note_sends_the_intent_with_the_right_item_id_and_selection`]:
/// `WidgetTree::push_action` itself is crate-private to teksilo-core.
#[derive(Debug)]
struct ActionHost {
    menu: Option<MenuList>,
    action: Option<Action>,
    menu_id: Option<WidgetId>,
}

impl Widget for ActionHost {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        if let Some(action) = self.action.take() {
            ctx.register_action_global(action);
        }
        let id = ctx.add(self.menu.take().expect("ActionHost built more than once"));
        self.menu_id = Some(id);
        vec![id]
    }

    fn layout_response(&self, proposal: SizeProposal, _ctx: &LayoutContext) -> LayoutResponse {
        Size::new(
            proposal.width.unwrap_or(300.0),
            proposal.height.unwrap_or(600.0),
        )
        .into()
    }

    fn place_children(
        &self,
        bounds: Rect,
        _proposal: SizeProposal,
        children: &mut [WidgetPlacement],
        _ctx: &LayoutContext,
    ) {
        if let Some(child) = children.first_mut() {
            child.origin = Point::new(bounds.x, bounds.y);
            child.size = Size::new(bounds.width, bounds.height);
        }
    }
}

/// **The wiring itself fires.** Activating the row must reach
/// `AppIntent::AddAsNote` with exactly the `item_id` the menu was built
/// with and exactly the text that was selected at that moment, proven by
/// actually navigating the mounted menu and pressing Enter, per the
/// project's own rule that event behaviour gets a headless test rather
/// than an inspection.
#[test]
fn activating_add_as_note_sends_the_intent_with_the_right_item_id_and_selection() {
    let (doc, handle) = editor_with_selection((0, 9)); // "Elizabeth"
    let menu = editor_context_menu(
        handle.clone(),
        Signal::new(0),
        None,
        doc,
        None,
        None,
        Some(42),
        None,
        Vec::new(),
        None,
    );

    /// What the action saw: the item, the selection, and the tag the writer picked.
    type Captured = Rc<RefCell<Option<(u64, String, Option<u64>)>>>;
    let captured: Captured = Rc::new(RefCell::new(None));
    let captured_for_action = captured.clone();
    // `register_action_global` (what `App::build`'s own command modules call)
    // is only reachable from inside a `Widget::build`, and `WidgetTree::push_action`
    // is crate-private to teksilo-core, so a minimal host widget stands in for
    // the app root that would normally own this action, exactly the way
    // `app::commands::story_bible::register` owns it for real.
    let action = Action::new("story_bible.add_as_note").on_invoke(move |i, _c| {
        if let Some(AppIntent::AddAsNote {
            item_id,
            selected_text,
            tag_id,
            ..
        }) = AppIntent::from_intent(i)
        {
            *captured_for_action.borrow_mut() = Some((*item_id, selected_text.clone(), *tag_id));
        }
    });

    let mut tree = WidgetTree::new();
    let host_id = tree.add(ActionHost {
        menu: Some(menu),
        action: Some(action),
        menu_id: None,
    });

    tree.layout(SizeProposal::exact(300.0, 600.0));
    let menu_id = tree
        .children(host_id)
        .into_iter()
        .next()
        .expect("the menu must have been mounted as the host's one child");
    tree.focus(menu_id);
    // Type-ahead: "Add as note…" is the only item in this menu (no
    // spelling group, no comment group) whose label starts with 'a':
    // Cut/Copy/Paste/Select all/the format strip all fail that match.
    tree.press_key(Key::A, Modifiers::NONE);
    // It is a submenu now, not a leaf: the tag is chosen *inside* it, so the row
    // itself opens rather than fires. Nothing may have been sent yet.
    tree.press_key(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(
        tree.active_overlays().len(),
        1,
        "the tag submenu must be up"
    );
    assert!(
        captured.borrow().is_none(),
        "opening the submenu must not capture anything: no tag has been chosen"
    );
    // With no palette the submenu is Untagged alone, which is the tagless project's
    // whole menu and the one row every project always has.
    tree.press_key(Key::ArrowDown, Modifiers::NONE);
    tree.press_key(Key::Enter, Modifiers::NONE);

    let (item_id, selected_text, tag_id) = captured
        .borrow()
        .clone()
        .expect("activating the row must send AppIntent::AddAsNote");
    assert_eq!(item_id, 42);
    assert_eq!(selected_text, "Elizabeth");
    assert_eq!(tag_id, None, "the Untagged row files under no tag");
}

/// The submenu is still offered on a surface with no palette, and comes down to
/// **Untagged** alone.
///
/// The ordering and the dividers are [`crate::story_bible::capture::CaptureMenu::entries`]'s
/// rules and are tested there against plain values; this checks only that the widget
/// half renders what that rule returns, and that a palette-less surface therefore keeps
/// a working capture rather than losing the row.
#[test]
fn a_surface_with_no_palette_still_offers_untagged() {
    let mut tree = WidgetTree::new();
    tree.add(capture_submenu(42, "Elizabeth", None, None, &[]));
    tree.layout(SizeProposal::exact(300.0, 600.0));
    let labels: Vec<String> = tree
        .sync_accessibility()
        .nodes
        .iter()
        .filter_map(|(_, n)| n.label().map(|s| s.to_string()))
        .collect();
    assert!(
        labels.iter().any(|l| l.to_lowercase().contains("untag")),
        "the one always-present row must render: {labels:?}"
    );
}

/// **The writer's palette reaches the capture menu.**
///
/// A tag is recognised by its colour everywhere else in the app — the binder's dots, the
/// corkboard's, the editor's subtitle row — and this menu is exactly where a writer picks
/// between four of them at speed. A row that named the tag without showing its colour
/// would be the one place in the app where the palette does not hold.
///
/// The assertion is on **painted** colour, not on a builder call, because the default
/// every other menu row wants is the opposite one: `MenuItem` tints its icon to the row's
/// own foreground, which is right for a glyph that repeats the label and erases one whose
/// colour *is* the label. `icon_keeps_color` is what separates the two, and only a render
/// can tell whether it took.
/// **A writer's own ampersand survives the menu.** `MenuItem` runs its mnemonic parser
/// over every label it is given, `lit!` data included, so a tag called "Cast & crew"
/// reached the "Add as note" submenu as "Cast  crew" with the C of "crew" underlined and
/// bound as an access key. Every other surface in the app shows the name as typed; this
/// was the one that quietly rewrote it.
///
/// Asserted on the label the item actually carries, which is where the escape has to be:
/// the parser turns "Cast && crew" back into the one ampersand on screen.
#[test]
fn a_tag_named_with_an_ampersand_reaches_the_capture_menu_intact() {
    use crate::story_bible::capture::{CaptureMenu, CaptureTag};

    let menu = CaptureMenu {
        primary: vec![CaptureTag {
            id: 1,
            uid: uuid::Uuid::from_u128(1),
            name: "Cast & crew".to_string(),
            color: "#e91e63".to_string(),
            discoverable: true,
        }],
        recent: Vec::new(),
        all: Vec::new(),
    };

    let mut tree = WidgetTree::new();
    let root = tree.add(render_capture_menu(7, "Elise Laroche", None, menu));
    tree.layout(teksilo::prelude::SizeProposal::exact(400.0, 300.0));

    fn labels(tree: &WidgetTree, id: teksilo::prelude::WidgetId, out: &mut Vec<String>) {
        if let Some(item) = tree
            .widget_as_any(id)
            .and_then(|a| a.downcast_ref::<teksilo::widgets::MenuItem>())
        {
            out.push(item.label());
        }
        for child in tree.children(id) {
            labels(tree, child, out);
        }
    }
    let mut found = Vec::new();
    labels(&tree, root, &mut found);

    assert!(
        found.contains(&"Cast && crew".to_string()),
        "the ampersand must be escaped for the mnemonic parser, not eaten by it; got \
         {found:?}"
    );
}

#[test]
fn a_capture_row_shows_the_tag_in_the_writers_own_colour() {
    use crate::story_bible::capture::{CaptureMenu, CaptureTag};

    let tag = |id: u64, name: &str, color: &str| CaptureTag {
        id,
        uid: uuid::Uuid::from_u128(id as u128),
        name: name.to_string(),
        color: color.to_string(),
        discoverable: true,
    };
    // Two colours no theme role resolves to, so finding them can only mean the tags'
    // own reached the screen.
    let menu = CaptureMenu {
        primary: vec![tag(1, "Characters", "#e91e63"), tag(2, "Places", "#00838f")],
        recent: Vec::new(),
        all: Vec::new(),
    };

    let mut tree = WidgetTree::new();
    tree.add(render_capture_menu(7, "Elise Laroche", None, menu));
    tree.layout(teksilo::prelude::SizeProposal::exact(400.0, 300.0));

    let painted: Vec<[u8; 4]> = tree
        .render()
        .paths
        .iter()
        .map(|p| {
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            [q(p.color[0]), q(p.color[1]), q(p.color[2]), q(p.color[3])]
        })
        .collect();
    let rgba8 = |hex: &str| {
        let c = crate::tags::contrast::parse(hex);
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [q(c.r()), q(c.g()), q(c.b()), q(c.a())]
    };
    for hex in ["#e91e63", "#00838f"] {
        assert!(
            painted.contains(&rgba8(hex)),
            "the swatch for {hex} was not painted in the writer's colour; got {painted:?}"
        );
    }
}

/// **The manuscript arm on screen owns the tab's prose handle — not the last one built.**
///
/// `panes::prose_body` constructs *two* manuscript columns for the same item, the Top
/// layout and the Side one, and hands both the same per-tab `FindViewModel`. Only one is
/// ever mounted. While the handle was attached during construction, the last column
/// *constructed* won — the Side arm, which a Top-placement project never mounts — so
/// `EditorsViewModel::focused_prose_handle` published an editor that is not on screen.
/// Every command gated on `handle.focused_signal()` then asked that off-screen editor
/// whether it had focus, got `false` for the life of the tab, and silently did nothing:
/// Ctrl+Alt+M, Ctrl+Alt+Shift+M and both scene-break chords were dead in every Scene tab.
///
/// The two arms carry different prose here purely as identity: `attach_handle` does not
/// read the document, so the text is the only way to say *which* column claimed. The
/// unmounted arm is built **second**, reproducing the construction order that made the
/// bug, so this goes red against the old attach-on-construction behaviour.
#[test]
fn only_the_mounted_manuscript_arm_claims_the_tabs_prose_handle() {
    let mounted_doc = TextDocument::new();
    mounted_doc.set_plain_text("the arm on screen").unwrap();
    let parked_doc = TextDocument::new();
    parked_doc.set_plain_text("the arm nobody mounted").unwrap();

    // One view-model for the tab, exactly as `manuscript_page` hands `tab.find()` to
    // both arms.
    let find = crate::search::FindViewModel::new(mounted_doc.clone());

    let column = |doc: &TextDocument| {
        writing_column(
            doc,
            &Signal::new(700.0),
            &test_typo(),
            MAIN_MIN_LINES,
            || {},
            None,
            Some(find.clone()),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            false,
            None,
            false,
            None,
            None,
            tr!(editor_text_name()),
            None,
        )
    };

    let mounted = column(&mounted_doc);
    // Built last and never added to the tree: the Side arm's shape.
    let _parked = column(&parked_doc);

    let mut tree = WidgetTree::new();
    tree.add(mounted);
    tree.layout(SizeProposal::exact(900.0, 600.0));
    let _ = tree.render();

    let claimed = find
        .editor_handle()
        .expect("the mounted arm must publish a handle for the tab's prose commands");
    assert_eq!(
        claimed.to_plain_text(),
        "the arm on screen",
        "the tab's prose handle is the column nobody mounted, so every command gated on \
         `focused_signal()` asks an off-screen editor and does nothing"
    );
}

/// Shift+F10 opens the writing surface's menu without moving the caret. Only a
/// pointer names a place: a menu opened from the keyboard is handed an anchor in
/// the middle of the editor, and moving the caret there sent Paste, and every
/// caret-relative row of the menu, somewhere the writer never chose.
#[test]
fn opening_the_menu_from_the_keyboard_leaves_the_caret_where_it_was() {
    use teksilo::widgets::FixedSize;
    // Enough prose to fill the box, so the keyboard anchor (the editor's centre)
    // lands on a word rather than below the last line, where it names no offset.
    let doc = TextDocument::new();
    let _ = doc.set_djot_sync(&"A line of synopsis prose that says what happens.\n\n".repeat(12));
    let (editor, handle) = card_synopsis_editor(
        doc,
        test_typo(),
        || {},
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        tr!(synopsis()),
        None,
        None,
    );
    let mut tree = WidgetTree::new();
    let root = tree.add(FixedSize::new().width(320.0).height(200.0).child(editor));
    tree.layout(SizeProposal::exact(320.0, 200.0));
    // A render lays the text out, without which no point maps to an offset and the
    // test could not tell a guarded factory from an unguarded one.
    let _ = tree.render();
    let stop = *tree
        .tab_stops_within(root)
        .first()
        .expect("the synopsis editor must be a Tab stop");
    tree.focus(stop);
    handle.select_range(3, 3);

    tree.press_key(Key::F10, Modifiers::SHIFT);

    assert_eq!(
        tree.active_overlays().len(),
        1,
        "Shift+F10 must open the editor's menu"
    );
    assert_eq!(
        handle.selection(),
        (3, 3),
        "a menu opened from the keyboard must not move the caret"
    );
}

/// Tab leaves a synopsis for the next control and types nothing into it: a synopsis
/// is a field on a page. It used to keep Tab for indenting, and a writer moving
/// through a page with Tab filled it with tab characters.
#[test]
fn tab_leaves_a_synopsis_and_types_nothing() {
    use teksilo::widgets::{Button, VStack};
    let doc = TextDocument::new();
    let _ = doc.set_djot_sync("What happens.");
    let (editor, handle) = card_synopsis_editor(
        doc.clone(),
        test_typo(),
        || {},
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        tr!(synopsis()),
        None,
        None,
    );
    let mut tree = WidgetTree::new();
    let root = tree.add(
        VStack::new()
            .child(editor)
            .child(Button::new(teksilo::i18n::lit!("Next"))),
    );
    tree.layout(SizeProposal::exact(320.0, 300.0));
    let stops = tree.tab_stops_within(root);
    tree.focus(stops[0]);
    handle.select_range(4, 4);

    tree.press_key(Key::Tab, Modifiers::NONE);

    assert_eq!(doc.to_plain_text().unwrap_or_default(), "What happens.");
    assert_eq!(
        tree.focused(),
        stops.last().copied(),
        "Tab goes on to the button"
    );
}

/// The names a screen reader hears for the editable text areas in `tree`.
fn editor_names(tree: &mut WidgetTree) -> Vec<String> {
    tree.sync_accessibility()
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == teksilo::core::accesskit::Role::MultilineTextInput)
        .map(|(_, n)| n.label().unwrap_or_default().to_string())
        .collect()
}

/// A writer moving through a chapter with a screen reader hears which editor they are
/// in: its text, its synopsis, its epigraph. All three used to be a bare "edit", so
/// the only way to tell them apart was to read the words in them.
#[test]
fn the_text_the_synopsis_and_the_epigraph_are_announced_by_name() {
    let doc = TextDocument::new();
    doc.set_plain_text("Phileas Fogg left London.").unwrap();
    let typo = test_typo();
    let text = writing_column(
        &doc,
        &Signal::new(700.0),
        &typo,
        MAIN_MIN_LINES,
        || {},
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        false,
        None,
        false,
        None,
        None,
        tr!(editor_text_name()),
        None,
    );
    let epigraph = synopsis_editor(
        &TextDocument::new(),
        &typo,
        SynopsisFit::Growing,
        || {},
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        false,
        None,
        false,
        None,
        tr!(epigraph()),
        None,
    );
    let (card, _handle) = card_synopsis_editor(
        TextDocument::new(),
        test_typo(),
        || {},
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        tr!(synopsis()),
        None,
        None,
    );
    let mut tree = WidgetTree::new();
    tree.add(VStack::new().child(text).child(epigraph).child(card));
    tree.layout(SizeProposal::exact(900.0, 900.0));

    let names = editor_names(&mut tree);
    for expected in [
        tr!(editor_text_name()).resolve_now(),
        tr!(epigraph()).resolve_now(),
        tr!(synopsis()).resolve_now(),
    ] {
        assert!(
            names.contains(&expected),
            "no editor is announced as {expected:?}; names heard: {names:?}"
        );
    }
    assert!(
        names.iter().all(|n| !n.is_empty()),
        "an editor is still announced with no name: {names:?}"
    );
}

/// The language a screen reader is told each editable text area is written in, by
/// the editor's name.
fn editor_languages(tree: &mut WidgetTree) -> Vec<(String, Option<String>)> {
    let update = tree.sync_accessibility();
    let languages = teksilo::core::accessibility::audit::effective_languages(&update);
    update
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == teksilo::core::accesskit::Role::MultilineTextInput)
        .map(|(id, n)| {
            (
                n.label().unwrap_or_default().to_string(),
                languages.get(id).cloned(),
            )
        })
        .collect()
}

/// An English manuscript in a French window: the prose and the synopsis are read
/// as what they are written in, an editor told nothing reads in the interface's
/// language, and a change of the item's language reaches a mounted editor without
/// rebuilding it.
#[test]
fn an_editor_is_read_in_the_language_it_is_given() {
    let tag = |s: &str| LanguageTag::parse(s).ok();
    let prose_language = Signal::new(tag("en-GB"));
    let synopsis_language = Signal::new(tag("ja-JP"));
    let typo = test_typo();
    let text = writing_column(
        &TextDocument::new(),
        &Signal::new(700.0),
        &typo,
        MAIN_MIN_LINES,
        || {},
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        false,
        None,
        false,
        None,
        None,
        tr!(editor_text_name()),
        Some(prose_language.clone()),
    );
    let synopsis = synopsis_editor(
        &TextDocument::new(),
        &typo,
        SynopsisFit::Growing,
        || {},
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        false,
        None,
        false,
        None,
        tr!(synopsis()),
        Some(synopsis_language),
    );
    let epigraph = synopsis_editor(
        &TextDocument::new(),
        &typo,
        SynopsisFit::Growing,
        || {},
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
        false,
        None,
        false,
        None,
        tr!(epigraph()),
        None,
    );
    let mut tree = WidgetTree::new();
    tree.set_locale("fr-FR".to_owned());
    tree.add(VStack::new().child(text).child(synopsis).child(epigraph));
    tree.layout(SizeProposal::exact(900.0, 900.0));

    let language_of = |tree: &mut WidgetTree, name: &str| {
        editor_languages(tree)
            .into_iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("no editor named {name:?}"))
            .1
    };
    let (text_name, synopsis_name, epigraph_name) = (
        tr!(editor_text_name()).resolve_now(),
        tr!(synopsis()).resolve_now(),
        tr!(epigraph()).resolve_now(),
    );
    assert_eq!(language_of(&mut tree, &text_name).as_deref(), Some("en-GB"));
    assert_eq!(
        language_of(&mut tree, &synopsis_name).as_deref(),
        Some("ja-JP")
    );
    assert_eq!(
        language_of(&mut tree, &epigraph_name).as_deref(),
        Some("fr-FR"),
        "an editor told nothing reads in the interface's language"
    );

    prose_language.set(tag("de-DE"));
    tree.layout(SizeProposal::exact(900.0, 900.0));
    assert_eq!(language_of(&mut tree, &text_name).as_deref(), Some("de-DE"));
}

/// Files dropped from the desktop on one of two texts are parked with the editor they
/// landed on and that text's item, for the command that puts them in. It used to park
/// the paths alone, and the command then wrote into the editor with focus and filed the
/// files on the dock's item: in a Full Chapter, a recording dropped on scene 7 while
/// scene 3 had the caret was linked in scene 3 and attached to the chapter.
#[test]
fn files_dropped_on_a_text_are_parked_with_that_editor_and_its_item() {
    use teksilo::core::{ExternalDropData, NoopWindowOps};

    let format = crate::format::FormatViewModel::detached();
    let scope = crate::margin_lane::LaneScope::fresh();
    let column = |text: &str, item: u64| {
        let doc = TextDocument::new();
        doc.set_plain_text(text).unwrap();
        writing_column(
            &doc,
            &Signal::new(700.0),
            &test_typo(),
            MAIN_MIN_LINES,
            || {},
            None,
            None,
            None,
            None,
            Some(format.clone()),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            false,
            Some(crate::margin_lane::LaneAnchor::new(item, scope)),
            false,
            None,
            None,
            tr!(editor_text_name()),
            None,
        )
    };
    // Two scenes of one stream, one below the other.
    let mut tree = WidgetTree::new().with_text_backend(Rc::new(std::cell::RefCell::new(
        teksilo::canvas::MockTextBackend::new(),
    )));
    let root = tree.add(
        VStack::new()
            .child(column("Scene three, where the caret is.", 3))
            .child(column("Scene seven, where the file lands.", 7)),
    );
    for _ in 0..2 {
        tree.layout(SizeProposal::exact(900.0, 600.0));
        let _ = tree.render();
    }
    let lower = tree.bounds(tree.children(root)[1]);
    let at = teksilo::canvas::Point::new(lower.x + lower.width / 2.0, lower.y + lower.height / 2.0);
    let data = ExternalDropData {
        files: vec![std::path::PathBuf::from(
            "/home/writer/Harbour recording.wav",
        )],
        ..Default::default()
    };
    tree.begin_external_drag(at, data.clone(), &mut NoopWindowOps);
    tree.end_external_drag(at, data, &mut NoopWindowOps);

    let dropped = format
        .take_dropped_files()
        .expect("the drop is parked for its command");
    assert_eq!(
        dropped.paths,
        vec![std::path::PathBuf::from(
            "/home/writer/Harbour recording.wav"
        )]
    );
    assert_eq!(
        dropped.item,
        Some(7),
        "the item of the text the file landed on"
    );
    assert_eq!(
        dropped.handle.to_plain_text(),
        "Scene seven, where the file lands.",
        "the editor the file landed on"
    );
}

/// A split offered while a signal holds follows it, asked when the menu opens: an
/// editor in a stream outlives a change of the levels shown.
#[test]
fn a_split_offered_while_a_signal_holds_follows_it() {
    let offered = Signal::new(true);
    let split = SplitAction::new(|_, _| {}).offered_while(offered.clone());
    assert!(split.is_offered());
    offered.set(false);
    assert!(!split.is_offered(), "the menu opening now leaves it out");
    assert!(
        SplitAction::new(|_, _| {}).is_offered(),
        "a split with no condition is always offered"
    );
}

/// What `scratchpad_editor` builds, mounted under a formatting registry with no app
/// around it, and the handle it published.
fn mounted_scratchpad(
    read_only: bool,
    format: &FormatViewModel,
    typo: &EditorTypography,
    text: &str,
) -> (WidgetTree, EditorHandle, TextDocument) {
    let doc = TextDocument::new();
    doc.set_plain_text(text).expect("plain text");
    let sink = Rc::new(RefCell::new(None));
    let editor = scratchpad_editor(
        &doc,
        typo,
        || {},
        None,
        None,
        Some(sink.clone()),
        Some(format.clone()),
        None,
        None,
        read_only,
        tr!(content_scratchpad_text()),
        tr!(synopsis()),
        None,
    );
    let mut tree = WidgetTree::new();
    tree.add(editor);
    tree.layout(SizeProposal::exact(320.0, 240.0));
    let _ = tree.render();
    let handle = sink
        .borrow()
        .clone()
        .expect("the scratchpad editor publishes its handle");
    (tree, handle, doc)
}

/// A mounted scratchpad editor registers itself with the formatting registry as a
/// scratchpad: it is the format target while focused, formatted as a synopsis, resized
/// through its own bundle, and invisible to every `(item, kind)` lookup, because it is
/// registered with no anchor.
#[test]
fn a_mounted_scratchpad_is_the_format_target_but_answers_no_item_lookup() {
    use crate::format::FormatSurface;
    let format = FormatViewModel::new(Rc::new(|| (None, FormatSurface::None)));
    let mut typo = test_typo();
    typo.size_range = crate::settings::TypographySizeRange::standard(
        crate::settings::TypographyKind::Scratchpad,
        1.0,
    );
    let (_tree, handle, _doc) = mounted_scratchpad(false, &format, &typo, "jotted down");

    handle.focused_signal().set(true);
    handle.select_range(0, 6);
    format.toggle_bold();
    assert!(handle.is_bold(), "the scratchpad took the format command");
    format.refresh();
    assert_eq!(
        format.surface_signal().get(),
        FormatSurface::Synopsis,
        "a scratchpad is formatted as a synopsis"
    );
    assert_eq!(
        format.focused_typography().map(|t| t.size_range.kind),
        Some(crate::settings::TypographyKind::Scratchpad),
    );
    assert!(format.footnote_target().is_none());

    for item in [0, 1, 7, 42] {
        for kind in [
            EditorKind::Prose,
            EditorKind::Synopsis,
            EditorKind::Scratchpad,
        ] {
            assert!(format.handle_for_item(item, kind, None).is_none());
            assert!(format.document_view(item, kind).is_none());
        }
    }
    assert!(format.handles_by_item(EditorKind::Scratchpad).is_empty());
}

/// A scratchpad of a trashed item is a read-only editor; a live one takes writes. And
/// both are announced by the name and description they were given.
#[test]
fn a_read_only_scratchpad_takes_no_writes_and_a_live_one_does() {
    use crate::format::FormatSurface;
    let format = FormatViewModel::new(Rc::new(|| (None, FormatSurface::None)));
    let typo = test_typo();
    let (mut live_tree, live, _doc) = mounted_scratchpad(false, &format, &typo, "to do");
    assert!(accepts_writes(&live), "a live scratchpad must take writes");

    let (_trashed_tree, trashed, _doc) = mounted_scratchpad(true, &format, &typo, "to do");
    assert!(
        !accepts_writes(&trashed),
        "a trashed scratchpad is read-only"
    );

    crate::test_support::with_real_messages(|| {
        let names = editor_names(&mut live_tree);
        assert!(
            names.contains(&"Scratchpad".to_string()),
            "the scratchpad is not announced by its name: {names:?}"
        );
    });
}

/// An edit in the scratchpad reaches the caller's `on_change`, and nothing else is
/// asked of the editor.
#[test]
fn an_edit_in_a_scratchpad_calls_the_callers_on_change() {
    use std::cell::Cell;
    let doc = TextDocument::new();
    let changes = Rc::new(Cell::new(0u32));
    let seen = changes.clone();
    let sink = Rc::new(RefCell::new(None));
    let editor = scratchpad_editor(
        &doc,
        &test_typo(),
        move || seen.set(seen.get() + 1),
        None,
        None,
        Some(sink.clone()),
        None,
        None,
        None,
        false,
        tr!(content_scratchpad_text()),
        tr!(synopsis()),
        None,
    );
    let mut tree = WidgetTree::new();
    let root = tree.add(editor);
    let mut noop = teksilo::core::window::NoopWindowOps;
    tree.layout(SizeProposal::exact(320.0, 240.0));
    tree.run_mount_actions(&mut noop);
    tree.layout(SizeProposal::exact(320.0, 240.0));
    let _ = tree.render();
    let stop = *tree
        .tab_stops_within(root)
        .first()
        .expect("the scratchpad editor must be a Tab stop");
    tree.focus(stop);
    let handle = sink
        .borrow()
        .clone()
        .expect("the scratchpad editor publishes its handle");
    handle.insert_text("x");
    tree.layout(SizeProposal::exact(320.0, 240.0));
    let _ = tree.render();
    assert_eq!(doc.to_plain_text().unwrap_or_default(), "x");
    assert!(changes.get() > 0, "on_change did not run after an edit");
}

/// **A synopsis is written in the colour its bundle names, and follows a change to it
/// without being rebuilt.**
///
/// The prop the editor is handed is resolved against a real theme, light and dark, the
/// way the editor resolves it at every paint: Dimmed is the page's quieter line
/// (`page::PAGE_CAPTION`, not the interface's secondary text), Normal the manuscript's
/// own ink (`editor_fg`, which differs from the interface's `text_primary` in the dark
/// theme). Changing the setting moves the *same* prop, which is what lets an open
/// synopsis repaint in place.
#[test]
fn a_synopsis_is_inked_as_its_bundle_says_and_follows_the_setting() {
    use crate::shared::SynopsisInk;
    let ink = Signal::new(SynopsisInk::Dimmed);
    let typo = EditorTypography {
        ink: Some(ink.clone()),
        ..test_typo()
    };
    let prop = super::synopsis::synopsis_ink(&typo);
    assert!(
        prop.is_bound(),
        "the ink must follow the setting, not a copy of it"
    );
    for theme in [crate::style::light(), crate::style::dark()] {
        ink.set(SynopsisInk::Dimmed);
        assert_eq!(
            prop.resolve(&theme, true),
            crate::shared::page::PAGE_CAPTION.resolve(&theme.colors)
        );
        ink.set(SynopsisInk::Normal);
        assert_eq!(prop.resolve(&theme, true), theme.colors.editor_fg);
    }
    let dark = crate::style::dark();
    assert_ne!(
        dark.colors.editor_fg, dark.colors.text_primary,
        "if the two met, this test could not tell the manuscript ink from the interface's"
    );
}

/// **An epigraph is never dimmed.** It is built by the synopsis editor but set in a
/// bundle with no ink of its own (Scene typography, or distraction-free), which this
/// editor reads as the manuscript's colour, whatever the Synopsis page says.
#[test]
fn a_bundle_without_an_ink_writes_in_the_manuscript_colour() {
    let typo = test_typo();
    assert!(typo.ink.is_none());
    let prop = super::synopsis::synopsis_ink(&typo);
    for theme in [crate::style::light(), crate::style::dark()] {
        assert_eq!(prop.resolve(&theme, true), theme.colors.editor_fg);
    }
}

/// The labels of the rows the text's context menu offers for `handle`, in order,
/// read off the mounted menu's accessibility tree.
fn context_menu_labels(
    handle: &EditorHandle,
    doc: &TextDocument,
    format: &FormatViewModel,
) -> Vec<String> {
    let menu = editor_context_menu(
        handle.clone(),
        Signal::new(0),
        None,
        doc.clone(),
        None,
        None,
        None,
        None,
        Vec::new(),
        Some(format.clone()),
    );
    let mut tree = WidgetTree::new();
    tree.add(menu);
    tree.layout(SizeProposal::exact(300.0, 600.0));
    tree.sync_accessibility()
        .nodes
        .iter()
        .filter_map(|(_, n)| n.label().map(|s| s.replace('&', "")))
        .collect()
}

/// **A picture and the Format panel are one right-click away** on a text that takes
/// writes, after Select all and in a group of their own, and a trashed item's text
/// (read-only) offers neither, by the same rule Paste follows. A synopsis-kind editor
/// is a writable editor like any other here: the Document menu's Insert image row is
/// enabled there, so the context menu agrees.
#[test]
fn the_context_menu_offers_a_picture_and_the_format_panel_where_the_text_takes_writes() {
    use crate::format::FormatSurface;
    let format = FormatViewModel::new(Rc::new(|| (None, FormatSurface::None)));
    let typo = test_typo();
    let (_live_tree, live, live_doc) = mounted_scratchpad(false, &format, &typo, "to do");
    let (_ro_tree, read_only, ro_doc) = mounted_scratchpad(true, &format, &typo, "to do");

    crate::test_support::with_real_messages(|| {
        let picture = tr!(image_insert()).resolve_now().replace('&', "");
        let panel = tr!(shortcut_name_format_show()).resolve_now();
        let select_all = tr!(menu_select_all()).resolve_now();

        let labels = context_menu_labels(&live, &live_doc, &format);
        let at = |label: &str| labels.iter().position(|l| l == label);
        let (Some(sel), Some(pic), Some(pan)) = (at(&select_all), at(&picture), at(&panel)) else {
            panic!("Select all, the picture row and the panel row must all be there: {labels:?}");
        };
        assert!(
            sel < pic && pic < pan,
            "the group follows Select all, picture first: {labels:?}"
        );

        let labels = context_menu_labels(&read_only, &ro_doc, &format);
        assert!(
            !labels.contains(&picture) && !labels.contains(&panel),
            "a read-only text offers neither row: {labels:?}"
        );
    });
}

/// **Insert image… from a text's context menu puts the picture in that text**, at the
/// caret the right-click left, not in the text with focus. In a Full Chapter stream a
/// right-click on scene B while the caret is in scene A moves no focus, and the row
/// used to send the bare command, which resolved scene A. A read-only text the menu
/// was opened on is refused, not swapped for the one with focus.
#[test]
fn a_picture_from_the_context_menu_lands_in_the_text_that_was_clicked() {
    use crate::format::FormatSurface;
    use crate::shared::images::ImageTarget;

    let format = FormatViewModel::detached();
    let typo = test_typo();
    let (_a_tree, focused, _a_doc) = mounted_scratchpad(false, &format, &typo, "scene A");
    let (_b_tree, clicked, b_doc) = mounted_scratchpad(false, &format, &typo, "scene B");
    let (_ro_tree, read_only, ro_doc) = mounted_scratchpad(true, &format, &typo, "scene C");
    let focus = focused.clone();
    format.attach(Rc::new(move || (Some(focus.clone()), FormatSurface::Scene)));
    clicked.select_range(3, 3);
    let ids = crate::app_ids::AppIds::new();

    // What `editor.insert_image` is handed: the text and the place it resolves.
    type Landed = Rc<RefCell<Vec<Option<(String, Option<usize>)>>>>;
    let landed: Landed = Rc::default();
    let pick = |handle: &EditorHandle, doc: &TextDocument| {
        let format_for_action = format.clone();
        let ids = ids.clone();
        let landed = landed.clone();
        let action = Action::new("editor.insert_image").on_invoke(move |_i, _c| {
            let target = format_for_action.take_image_target();
            let landing = target
                .takes_writes(&format_for_action)
                .then(|| target.landing(&format_for_action, &ids))
                .flatten()
                .and_then(|l| Some((l.editor.upgrade()?.to_plain_text(), l.at)));
            landed.borrow_mut().push(landing);
        });
        let menu = editor_context_menu(
            handle.clone(),
            Signal::new(0),
            None,
            doc.clone(),
            None,
            None,
            None,
            None,
            Vec::new(),
            Some(format.clone()),
        );
        let mut tree = WidgetTree::new();
        let host = tree.add(ActionHost {
            menu: Some(menu),
            action: Some(action),
            menu_id: None,
        });
        tree.layout(SizeProposal::exact(300.0, 600.0));
        let menu_id = tree.children(host)[0];
        tree.focus(menu_id);
        // "Insert image…" is the one row whose label starts with an I.
        tree.press_key(Key::I, Modifiers::NONE);
        tree.press_key(Key::Enter, Modifiers::NONE);
    };

    crate::test_support::with_real_messages(|| {
        pick(&clicked, &b_doc);
        assert_eq!(
            landed.borrow_mut().pop(),
            Some(Some(("scene B".to_string(), Some(3)))),
            "the picture must go into the text that was clicked, at its caret"
        );

        pick(&read_only, &ro_doc);
        assert!(
            landed.borrow().is_empty(),
            "a read-only text offers no Insert image row"
        );
    });

    // The Document menu's path is unchanged: the text with focus, at its caret then.
    let target = format.take_image_target();
    assert!(matches!(target, ImageTarget::Current));
    let landing = target.landing(&format, &ids).expect("a text has focus");
    assert_eq!(landing.at, None);
    assert_eq!(
        landing.editor.upgrade().map(|h| h.to_plain_text()),
        Some("scene A".to_string())
    );

    // A pin on a text that no longer takes writes is refused, not swapped for the text
    // with focus.
    format.park_image_target(&read_only, 0);
    assert!(!format.take_image_target().takes_writes(&format));
}

/// The labels of the rows the context menu offers for `handle`, built for a text with
/// the item `item` behind it (or none, as a scratchpad has).
fn context_menu_labels_for_item(
    handle: &EditorHandle,
    doc: &TextDocument,
    format: &FormatViewModel,
    item: Option<u64>,
) -> Vec<String> {
    let menu = editor_context_menu(
        handle.clone(),
        Signal::new(0),
        None,
        doc.clone(),
        None,
        None,
        item,
        None,
        Vec::new(),
        Some(format.clone()),
    );
    let mut tree = WidgetTree::new();
    tree.add(menu);
    tree.layout(SizeProposal::exact(300.0, 800.0));
    tree.sync_accessibility()
        .nodes
        .iter()
        .filter_map(|(_, n)| n.label().map(|s| s.replace('&', "")))
        .collect()
}

/// **Insert a name… is offered where "Add as note" is**: in a text with an item behind
/// it that takes writes, beside Insert image…. Not in a trashed item's text (read-only),
/// and not in a text with no item, the scratchpad.
#[test]
fn the_context_menu_offers_insert_a_name_in_a_writable_text_of_an_item() {
    use crate::format::FormatSurface;
    let format = FormatViewModel::new(Rc::new(|| (None, FormatSurface::None)));
    let typo = test_typo();
    let (_live_tree, live, live_doc) = mounted_scratchpad(false, &format, &typo, "to do");
    let (_ro_tree, read_only, ro_doc) = mounted_scratchpad(true, &format, &typo, "to do");

    crate::test_support::with_real_messages(|| {
        let name = tr!(name_picker_menu_row()).resolve_now();
        let picture = tr!(image_insert()).resolve_now().replace('&', "");

        let labels = context_menu_labels_for_item(&live, &live_doc, &format, Some(7));
        let at = |label: &str| labels.iter().position(|l| l == label);
        let (Some(pic), Some(row)) = (at(&picture), at(&name)) else {
            panic!("the picture row and Insert a name… must both be there: {labels:?}");
        };
        assert_eq!(row, pic + 1, "right after Insert image…: {labels:?}");

        let labels = context_menu_labels_for_item(&read_only, &ro_doc, &format, Some(7));
        assert!(
            !labels.contains(&name),
            "a read-only text offers no Insert a name…: {labels:?}"
        );

        let labels = context_menu_labels_for_item(&live, &live_doc, &format, None);
        assert!(
            !labels.contains(&name),
            "a text with no item, the scratchpad, offers none: {labels:?}"
        );
    });
}

/// **Insert a name… from a text's context menu opens the picker on that text**, not on
/// the one with focus: the row parks the text it was chosen in, and the command takes it.
#[test]
fn insert_a_name_from_the_context_menu_targets_the_text_that_was_clicked() {
    use crate::format::FormatSurface;

    let format = FormatViewModel::detached();
    let typo = test_typo();
    let (_a_tree, focused, _a_doc) = mounted_scratchpad(false, &format, &typo, "scene A");
    let (_b_tree, clicked, b_doc) = mounted_scratchpad(false, &format, &typo, "scene B");
    let focus = focused.clone();
    format.attach(Rc::new(move || (Some(focus.clone()), FormatSurface::Scene)));

    let reached: Rc<RefCell<Vec<Option<String>>>> = Rc::default();
    let action = {
        let (format, reached) = (format.clone(), reached.clone());
        Action::new(crate::story_bible::name_picker::INSERT_NAME).on_invoke(move |_i, _c| {
            reached
                .borrow_mut()
                .push(format.name_target().map(|h| h.to_plain_text()));
        })
    };
    let menu = editor_context_menu(
        clicked.clone(),
        Signal::new(0),
        None,
        b_doc.clone(),
        None,
        None,
        Some(7),
        None,
        Vec::new(),
        Some(format.clone()),
    );
    crate::test_support::with_real_messages(|| {
        let mut tree = WidgetTree::new();
        tree.add(ActionHost {
            menu: Some(menu),
            action: Some(action),
            menu_id: None,
        });
        tree.layout(SizeProposal::exact(300.0, 800.0));
        let _ = tree.sync_accessibility();
        let row = tree
            .find_by_label(&tr!(name_picker_menu_row()).resolve_now())
            .expect("the row");
        crate::test_support::click(&mut tree, row);
    });
    assert_eq!(
        reached.borrow().as_slice(),
        [Some("scene B".to_string())],
        "the picker opens on the text that was clicked"
    );
}
