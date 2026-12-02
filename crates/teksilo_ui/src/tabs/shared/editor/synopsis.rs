// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The synopsis editors — the second half of every writing row.
//!
//! Every writing row owns a main text *and* a synopsis, which is what the dual
//! pane is for. Three surfaces render one: the box under the prose, the card on
//! the corkboard, and the column beside the prose when the tab is wide enough
//! (that last one's geometry lives in [`super::scroll_sync`], because it is a
//! property of the two panes together rather than of the synopsis alone).

use super::*;

use teksilo::core::color_prop::ColorProp;
use teksilo::widgets::Accordion;

/// How tall a *growing* synopsis editor starts: enough to invite a couple of lines,
/// then it grows with its content like a writing column.
pub const SYNOPSIS_MIN_LINES: u32 = 3;

/// How a synopsis editor sizes itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SynopsisFit {
    /// Capped at six lines and scrolling inside its own box — the *subordinate* pane
    /// above a scene's prose, where it must not push the writing surface off screen.
    Compact,
    /// Intrinsic-height, no inner scroll bar: it grows with the text and the page's
    /// outer `ScrollArea` scrolls it — same flowing behaviour as [`writing_column`].
    /// This is what a synopsis needs wherever it *is* the writing surface: a Full
    /// Synopsis stream row, or a container's own page.
    Growing,
    /// Fills a `Splitter` pane and scrolls **inside** it — the synopsis beside the
    /// prose rather than above it (Side placement).
    ///
    /// Greedy like [`card_synopsis_editor`]: neither `min_lines` nor `max_lines`,
    /// so it consumes the exact height the pane hands it. A `Splitter` places each
    /// pane at a concrete pixel height, which is precisely the "give it an exact
    /// height, never an unbounded one" the greedy recipe requires.
    ///
    /// It also paints **nothing** of its own — no bordered box, and the editor body
    /// is transparent — so the pane's `SurfaceRole::Main` shows through and the
    /// strip reads as dock chrome rather than as a second sheet of paper laid on
    /// the manuscript.
    Side,
}

/// The bordered synopsis editor box (caller sizes/centres it). User edits flip the
/// tab's dirty flag via `on_change`. `split` adds the caret-aware "Split scene" action
/// to its context menu — in a Full Synopsis stream the synopsis is the text being cut.
// Many parameters, and each is a distinct thing this surface has to be handed:
// the document, its typography, the dirty callback, and the optional sessions
// (find, spell, replace-while-typing) it drives. Bundling them into a config
// struct would add a type whose only job is to be destructured immediately,
// and would hide which call sites opt into which session — the thing worth
// seeing at a glance. Allowed rather than restructured.
#[allow(clippy::too_many_arguments)]
pub fn synopsis_editor(
    doc: &TextDocument,
    typo: &EditorTypography,
    fit: SynopsisFit,
    on_change: impl Fn() + 'static,
    split: Option<SplitAction>,
    spell: Option<Rc<SpellSession>>,
    replacement: Option<Rc<TextReplacementSession>>,
    // Where to re-attach this editor's handle so tab-level commands can find
    // it. `None` for surfaces with no tab (the corkboard card's own editor).
    handle_sink: Option<Rc<RefCell<Option<EditorHandle>>>>,
    format: Option<FormatViewModel>,
    typewriter: Option<crate::shared::TypewriterSettings>,
    // The ambient caret band for this surface — the shared preference plus this
    // document's language. `None` on the surfaces built without an app around
    // them (the widget tests), which draw no band.
    caret: Option<crate::shared::CaretBand>,
    // The writing games this project is playing (currently "Always forward"),
    // which may freeze this surface while one is on. `None` on the surfaces
    // built with no app around them (the widget tests). Which surfaces a game
    // covers is the game's own decision, taken against this editor's kind.
    games: Option<crate::writing_session::WritingGamesViewModel>,
    // The synopsis is a *different* `Content` row than the body, so it carries
    // its own binding — anchoring both to "the item" would merge two distinct
    // annotations into one.
    comments: Option<crate::comments::binding::CommentBinding>,
    // Where this editor fetches an image it meets but its document does not
    // have — a picture pasted in from another editor, or brought back by an
    // undo. `None` on the surfaces built without a project around them.
    images: Option<crate::shared::images::ImageSource>,
    // Whether this surface may be typed into — see `writing_column`.
    read_only: bool,
    // The `BinderItem` whose synopsis this is **and the surface showing it**,
    // announced to the formatting registry so a lane can reach this editor by name
    // rather than through focus. `None` on the surfaces built with no project
    // around them.
    //
    // The surface travels with the item because the item alone does not identify an
    // editor — see `crate::margin_lane::LaneAnchor`.
    anchor: Option<crate::margin_lane::LaneAnchor>,
    // Forwarded straight to the editor — see [`writing_column`]'s own note.
    estimate_height: bool,
    // This project's tags, for the "Add as note" submenu — a writer picks a name out of
    // a synopsis as readily as out of the prose. `None` on the surfaces built with no
    // project around them and on the corkboard card, which is a preview rather than a
    // writing surface; the row is then not offered at all.
    capture: Option<crate::tabs::shared::editor::CapturePalette>,
    // What a screen reader calls this editor: "Synopsis", or "Epigraph" for the
    // quotation that opens a chapter, which is built here too. Without one, the two
    // were announced as bare edit fields, indistinguishable from each other and from
    // the text.
    name: LocalizedString,
    // The language this text is written in, declared on the editor alone. See
    // `writing_column`'s note. `None` on the surfaces built with no project around them.
    language: Option<Signal<Option<LanguageTag>>>,
) -> impl Widget {
    field_editor(
        doc,
        typo,
        fit,
        on_change,
        split,
        spell,
        replacement,
        handle_sink,
        format,
        typewriter,
        caret,
        games,
        comments,
        images,
        read_only,
        anchor,
        estimate_height,
        capture,
        name,
        language,
        EditorKind::Synopsis,
        if fit == SynopsisFit::Side {
            side_synopsis_ink(typo)
        } else {
            synopsis_ink(typo)
        },
        (6.0, 30.0),
        None,
    )
}

/// The colour a synopsis editor set in `typo` writes in.
///
/// The bundle's own choice when it has one, which only the Synopsis bundle does, and
/// the manuscript's ink otherwise: see [`EditorTypography::ink`] for the texts that
/// reach this editor through another bundle and why none of them is dimmed.
///
/// A role, never a resolved colour, so the editor resolves it against the theme in
/// force at every paint. And bound to the setting rather than read once, so a change
/// on the Synopsis page repaints every open synopsis without rebuilding it.
///
/// This editor's box is a piece of the page, so both choices are the page's roles:
/// see [`SynopsisInk::text_role`](crate::shared::SynopsisInk::text_role).
pub(crate) fn synopsis_ink(typo: &EditorTypography) -> ColorProp {
    match &typo.ink {
        Some(ink) => ink.map(|ink| ink.text_role()).into(),
        None => crate::shared::SynopsisInk::Normal.text_role().into(),
    }
}

/// As [`synopsis_ink`], for a synopsis docked at the side of the text.
///
/// That one has no sheet of its own: it sits flush on the pane's chrome, so
/// "normal" there is the interface's text and not the manuscript's ink. The two
/// are one colour in the stock themes; a theme with a page of its own (pale ink
/// on a dark page, in a light window) would otherwise write the side synopsis
/// in an ink chosen for a surface it is not on.
pub(crate) fn side_synopsis_ink(typo: &EditorTypography) -> ColorProp {
    let on_chrome = |ink: &crate::shared::SynopsisInk| match ink {
        crate::shared::SynopsisInk::Normal => TextRole::Primary,
        crate::shared::SynopsisInk::Dimmed => TextRole::Secondary,
    };
    match &typo.ink {
        Some(ink) => ink.map(on_chrome).into(),
        None => TextRole::Primary.into(),
    }
}

/// The one construction behind [`synopsis_editor`] and [`scratchpad_editor`]: a bordered
/// (or, for [`SynopsisFit::Side`], borderless) field editor over a document that is not the
/// item's main text.
///
/// `kind` is what the formatting registry and the writing games know the editor as,
/// `text_color` its ink (a synopsis's is the writer's choice, see [`synopsis_ink`]; a
/// scratchpad's is the interface's), `padding` its margins, and `description` what
/// a screen reader adds to its name. Every other difference between the two is an `Option`
/// the caller leaves `None`.
#[allow(clippy::too_many_arguments)]
fn field_editor(
    doc: &TextDocument,
    typo: &EditorTypography,
    fit: SynopsisFit,
    on_change: impl Fn() + 'static,
    split: Option<SplitAction>,
    spell: Option<Rc<SpellSession>>,
    replacement: Option<Rc<TextReplacementSession>>,
    // Where to re-attach this editor's handle so tab-level commands can find
    // it. `None` for surfaces with no tab (the corkboard card's own editor).
    handle_sink: Option<Rc<RefCell<Option<EditorHandle>>>>,
    format: Option<FormatViewModel>,
    typewriter: Option<crate::shared::TypewriterSettings>,
    // The ambient caret band for this surface — the shared preference plus this
    // document's language. `None` on the surfaces built without an app around
    // them (the widget tests), which draw no band.
    caret: Option<crate::shared::CaretBand>,
    // The writing games this project is playing (currently "Always forward"),
    // which may freeze this surface while one is on. `None` on the surfaces
    // built with no app around them (the widget tests). Which surfaces a game
    // covers is the game's own decision, taken against this editor's kind.
    games: Option<crate::writing_session::WritingGamesViewModel>,
    // The synopsis is a *different* `Content` row than the body, so it carries
    // its own binding — anchoring both to "the item" would merge two distinct
    // annotations into one.
    comments: Option<crate::comments::binding::CommentBinding>,
    // Where this editor fetches an image it meets but its document does not
    // have — a picture pasted in from another editor, or brought back by an
    // undo. `None` on the surfaces built without a project around them.
    images: Option<crate::shared::images::ImageSource>,
    // Whether this surface may be typed into — see `writing_column`.
    read_only: bool,
    // The `BinderItem` whose synopsis this is **and the surface showing it**,
    // announced to the formatting registry so a lane can reach this editor by name
    // rather than through focus. `None` on the surfaces built with no project
    // around them.
    //
    // The surface travels with the item because the item alone does not identify an
    // editor — see `crate::margin_lane::LaneAnchor`.
    anchor: Option<crate::margin_lane::LaneAnchor>,
    // Forwarded straight to the editor — see [`writing_column`]'s own note.
    estimate_height: bool,
    // This project's tags, for the "Add as note" submenu — a writer picks a name out of
    // a synopsis as readily as out of the prose. `None` on the surfaces built with no
    // project around them and on the corkboard card, which is a preview rather than a
    // writing surface; the row is then not offered at all.
    capture: Option<crate::tabs::shared::editor::CapturePalette>,
    // What a screen reader calls this editor: "Synopsis", or "Epigraph" for the
    // quotation that opens a chapter, which is built here too. Without one, the two
    // were announced as bare edit fields, indistinguishable from each other and from
    // the text.
    name: LocalizedString,
    // The language this text is written in, declared on the editor alone. See
    // `writing_column`'s note. `None` on the surfaces built with no project around them.
    language: Option<Signal<Option<LanguageTag>>>,
    kind: EditorKind,
    text_color: ColorProp,
    // The (vertical, horizontal) gap between the text and the editor's edge.
    padding: (f32, f32),
    description: Option<LocalizedString>,
) -> impl Widget {
    // Stand by to supply an image this document does not have. A picture
    // pasted in from another editor arrives as a reference — pixels live on the
    // document that owns them, and a clipboard fragment is not a document — so
    // without this it lays out at full size and paints nothing.
    let mut editor = if read_only {
        RichTextEditor::read_only(doc.clone())
    } else {
        RichTextEditor::editor(doc.clone())
    }
    .estimate_height_before_layout(estimate_height);
    if let Some(source) = &images {
        let resolve = source.resolver();
        editor = editor.on_image_missing(resolve);
    }
    let mut editor = editor
        .style(WritingEditorStyle)
        .label(name)
        .on_change(on_change)
        // A synopsis and an epigraph are fields on a page: Tab goes on to the next
        // control, as in any form. Keeping it for indenting made them a trap for a
        // writer moving with Tab, who typed tab characters into them unawares.
        .tab_key(teksilo::widgets::TabKey::MoveFocus)
        // A synopsis is a formattable surface, so the Link command reaches it —
        // and a link nobody can follow reads as a broken app. Same opener, same
        // scheme allowlist, as the manuscript editors.
        .on_link_activated(|href, ctx| {
            crate::resources::links::activate_link(href, ctx);
        })
        .content_padding_symmetric(padding.0, padding.1)
        .text_color(text_color)
        .typography_defaults(typo_defaults(typo))
        .font_size_scale(typo.size.get());
    if fit == SynopsisFit::Side {
        // Sit flush on the pane's own Main fill. Dropping the bordered `Panel`
        // below is not enough on its own: `WritingEditorStyle` paints a page
        // rect behind the viewport too, and that rect covers nearly the whole
        // strip. This is the framework's supported way to say "no surface of your
        // own" — no second style type needed.
        editor = editor.background(SurfaceRole::Transparent);
    }
    // Re-attached on every rebuild, exactly as `writing_column` does for the
    // prose handle: a tab rebuild mints a fresh editor, so a stored handle would
    // address the one the writer *used* to be typing in.
    if let Some(sink) = &handle_sink {
        *sink.borrow_mut() = Some(editor.handle());
    }
    editor = match fit {
        SynopsisFit::Compact => editor
            .min_lines(1)
            .max_lines(6)
            .v_scroll_policy(ScrollPolicy::Auto),
        // No `max_lines` → the editor sizes to its content; its own scroll bar is
        // suppressed so the page scrolls instead. Mirrors `writing_column`, so it
        // windows the render to the visible clip too. (Compact stays self-scrolling
        // and must NOT window — its cull follows its own scroll offset.)
        SynopsisFit::Growing => editor
            .min_lines(SYNOPSIS_MIN_LINES)
            .v_scroll_policy(ScrollPolicy::AlwaysOff)
            .window_to_clip(true),
        // Greedy (no line bounds) so it takes the pane's exact height, and
        // self-scrolling because nothing outside the pane will scroll it. Not
        // `window_to_clip`: that is for an editor laid out at full document
        // height inside someone else's scroll — this one culls from its own
        // scroll offset, exactly as `Compact` does.
        SynopsisFit::Side => editor.v_scroll_policy(ScrollPolicy::Auto),
    };
    {
        let handle = editor.handle();
        // The row, off the anchor, for the reason `writing_column` gives beside its
        // own capture submenu.
        let item = anchor.map(|a| a.item);
        let cursor = editor.cursor_position_signal();
        let doc = doc.clone();
        let spell = spell.clone();
        let menu_format = format.clone();
        editor = editor.context_menu(move |pt, ctx| {
            // A pointer only, as in the writing surface's menu.
            if ctx.context_menu_trigger().is_some_and(|t| t.is_pointer()) {
                handle.reposition_caret_for_context_menu(pt);
            }
            let recents = super::capture_recents(ctx, capture.as_ref());
            Some(Box::new(editor_context_menu(
                handle.clone(),
                cursor.clone(),
                split.clone(),
                doc.clone(),
                spell.clone(),
                comments.clone(),
                item,
                capture.clone(),
                recents,
                menu_format.clone(),
            )))
        });
    }
    // The session hears how text arrived, to act on typed text only. No arrival
    // tally on a synopsis, so this is the editor's one listener.
    if let Some(session) = &replacement {
        editor = editor.on_text_inserted(session.arrival_listener());
    }
    let mut bound = TypographyBoundEditor::new(
        editor,
        typo.clone(),
        spell,
        replacement.map(|s| (doc.clone(), s)),
        kind,
        format,
    )
    .with_new_text(doc.clone());
    if let Some(description) = description {
        bound = bound.with_access_description(description);
    }
    if let Some(g) = games {
        bound = bound.with_writing_games(g);
    }
    if let Some(anchor) = anchor {
        bound = bound.with_anchor(anchor);
    }
    // Only the page-sized synopsis pins. `Compact` is a six-line box with its
    // own scrollbar — holding a line at a fixed height inside it would mean
    // nothing, and would fight the box's own caret-follow.
    if let (SynopsisFit::Growing, Some(tw)) = (fit, typewriter) {
        bound = bound.with_typewriter(tw);
    }
    if let Some(band) = caret {
        bound = bound.with_caret_band(band);
    }
    // Side draws no box: the strip's own Main fill is the background, and a
    // bordered Content card on top of it would re-paper the dock chrome the
    // placement exists to match. A *transparent* Panel (rather than dropping the
    // wrapper) keeps one return type here — and paints nothing, so it also sidesteps
    // the Panel-vs-theme-override hazard the distraction-free surface documents.
    let (fill, border_width, radius) = match fit {
        SynopsisFit::Side => (SurfaceRole::Transparent, 0.0, 0.0),
        // A synopsis is the writer's text, so its box is a piece of the page.
        SynopsisFit::Compact | SynopsisFit::Growing => (crate::shared::page::PAGE, 1.0, 6.0),
    };
    teksu!(
        Panel {
            background: fill
            border_color: BorderRole::Default
            border_width: border_width
            corner_radius: radius
            child: bound.content_language(super::language_prop(language))
        }
    )
}

/// The scratchpad editor: an item's private free text, filling a dock pane.
///
/// Built on the same construction as [`synopsis_editor`], with these differences:
///
/// * It is an [`EditorKind::Scratchpad`], so the writing games never freeze it, and it is
///   registered with **no** `LaneAnchor`, so no `(item, kind)` lookup finds it.
/// * It has no comment binding, no footnote binding, no arrival tally, no typewriter, no
///   writing game and no "Split scene" or "Add as note" row: a scratchpad is not part of
///   the work. The context menu keeps cut, copy, paste, the formatting strip and the
///   spelling group (suggestions, Add to dictionary).
/// * Its ink is the interface's text colour, whatever the Synopsis page says.
/// * It fills the pane it is given and scrolls inside it (greedy, like
///   [`SynopsisFit::Side`], whose sizing and flush look it shares), so give it a pane of an
///   exact height.
/// * The caret band is drawn, but the fade around the caret never is: the fade is for the
///   manuscript, and `caret`'s own fade setting is replaced by "off".
///
/// `on_change` is the caller's: the dock passes the open document's
/// `mark_scratchpad_dirty_fn`, which flags the autosave without touching `edit_gen`. It runs
/// inside the editor's frame tick, so it must not call an `EditorHandle` method.
/// `name` is what a screen reader calls the editor and `description` what it adds to that.
/// `read_only` is for a trashed item. `handle_sink` receives the editor's handle on every
/// build, as [`synopsis_editor`]'s does; hold it weakly or not at all in any stored callback.
// Many parameters, each a distinct thing this surface has to be handed, for the reason
// given on `synopsis_editor`.
#[allow(clippy::too_many_arguments)]
pub fn scratchpad_editor(
    doc: &TextDocument,
    typo: &EditorTypography,
    on_change: impl Fn() + 'static,
    spell: Option<Rc<SpellSession>>,
    replacement: Option<Rc<TextReplacementSession>>,
    handle_sink: Option<Rc<RefCell<Option<EditorHandle>>>>,
    format: Option<FormatViewModel>,
    caret: Option<crate::shared::CaretBand>,
    images: Option<crate::shared::images::ImageSource>,
    read_only: bool,
    name: LocalizedString,
    description: LocalizedString,
    language: Option<Signal<Option<LanguageTag>>>,
) -> impl Widget {
    // The band, never the fade, and never a page to fade as one with other editors.
    let caret = caret.map(|band| crate::shared::CaretBand {
        dim: crate::shared::CaretDimSettings::off(),
        page: None,
        ..band
    });
    field_editor(
        doc,
        typo,
        SynopsisFit::Side,
        on_change,
        None,
        spell,
        replacement,
        handle_sink,
        format,
        None,
        caret,
        None,
        None,
        images,
        read_only,
        None,
        false,
        None,
        name,
        language,
        EditorKind::Scratchpad,
        TextRole::Primary.into(),
        (8.0, 12.0),
        Some(description),
    )
}

/// The corkboard card's editable synopsis: **borderless** (like the scene main
/// editor) and **bounded** — it fills the caller's box and scrolls internally
/// (`Auto`) rather than growing, so a long synopsis never overflows the fixed-height
/// card or the expand modal, and the caret stays in view while typing. Same
/// right-click menu (incl. **Split scene**) as the Full-* editors.
///
/// **Greedy on purpose:** it sets neither `min_lines` nor `max_lines`, so it
/// *consumes the proposal* — the bounded height its parent hands it — instead of
/// growing to the text's intrinsic height. That is what makes `ScrollPolicy::Auto`
/// engage: an intrinsic (`min_lines`) editor reports the whole document's height and
/// so never has an overflowing viewport to scroll or to keep the caret inside. A
/// bounded box + greedy sizing + `Auto` is the standard "fill this and scroll"
/// editor (it is the plain `RichTextEditor::editor` default).
///
/// **Give it its height with a `FixedSize`, never an `Expand`.** A greedy editor
/// only bounds when its parent *proposes an exact height* in its layout pass;
/// `Expand` measures its child with an unspecified height (a ~100 px fallback), so
/// the editor never learns the box and overflows — vertically centered, scrollbar
/// pinned. Both call sites (the card and the modal) wrap this in a `FixedSize`.
// Many parameters, and each is a distinct thing this surface has to be handed:
// the document, its typography, the dirty callback, and the optional sessions
// (find, spell, replace-while-typing) it drives. Bundling them into a config
// struct would add a type whose only job is to be destructured immediately,
// and would hide which call sites opt into which session — the thing worth
// seeing at a glance. Allowed rather than restructured.
#[allow(clippy::too_many_arguments)]
pub fn card_synopsis_editor(
    doc: TextDocument,
    typo: EditorTypography,
    on_change: impl Fn() + 'static,
    split: Option<SplitAction>,
    spell: Option<Rc<SpellSession>>,
    replacement: Option<Rc<TextReplacementSession>>,
    format: Option<FormatViewModel>,
    // The ambient caret band for this surface — the shared preference plus this
    // document's language. `None` on the surfaces built without an app around
    // them (the widget tests), which draw no band.
    caret: Option<crate::shared::CaretBand>,
    // The writing games this project is playing (currently "Always forward"),
    // which may freeze this surface while one is on. `None` on the surfaces
    // built with no app around them (the widget tests). Which surfaces a game
    // covers is the game's own decision, taken against this editor's kind.
    games: Option<crate::writing_session::WritingGamesViewModel>,
    // Where this editor fetches an image it meets but its document does not
    // have — a picture pasted in from another editor, or brought back by an
    // undo. `None` on the surfaces built without a project around them.
    images: Option<crate::shared::images::ImageSource>,
    // The `BinderItem` this card is about; see `writing_column`'s own note.
    // Feeds "Add as note", same as every other editor's context menu.
    item: Option<common::types::EntityId>,
    // What a screen reader calls the card's editor; see [`synopsis_editor`]'s note.
    name: LocalizedString,
    // What a screen reader adds to that name, when this surface has more to say.
    description: Option<LocalizedString>,
    // The language this text is written in, declared on the editor alone. See
    // `writing_column`'s note. `None` on the surfaces built with no project around them.
    language: Option<Signal<Option<LanguageTag>>>,
) -> (impl Widget, EditorHandle) {
    // Stand by to supply an image this document does not have. A picture
    // pasted in from another editor arrives as a reference — pixels live on the
    // document that owns them, and a clipboard fragment is not a document — so
    // without this it lays out at full size and paints nothing.
    let mut editor = RichTextEditor::editor(doc.clone());
    if let Some(source) = &images {
        let resolve = source.resolver();
        editor = editor.on_image_missing(resolve);
    }
    let mut editor = editor
        .style(WritingEditorStyle)
        .label(name)
        .on_change(on_change)
        // A card's synopsis is a field, like the synopsis on the item's own page.
        .tab_key(teksilo::widgets::TabKey::MoveFocus)
        // A synopsis is a formattable surface, so the Link command reaches it —
        // and a link nobody can follow reads as a broken app. Same opener, same
        // scheme allowlist, as the manuscript editors.
        .on_link_activated(|href, ctx| {
            crate::resources::links::activate_link(href, ctx);
        })
        .content_padding_symmetric(4.0, 8.0)
        .v_scroll_policy(ScrollPolicy::Auto)
        .typography_defaults(typo_defaults(&typo))
        .font_size_scale(typo.size.get());
    {
        let handle = editor.handle();
        let cursor = editor.cursor_position_signal();
        let doc = doc.clone();
        let spell = spell.clone();
        let menu_format = format.clone();
        editor = editor.context_menu(move |pt, ctx| {
            // A pointer only, as in the writing surface's menu.
            if ctx.context_menu_trigger().is_some_and(|t| t.is_pointer()) {
                handle.reposition_caret_for_context_menu(pt);
            }
            Some(Box::new(editor_context_menu(
                handle.clone(),
                cursor.clone(),
                split.clone(),
                doc.clone(),
                spell.clone(),
                // A corkboard card is a preview surface, not a writing surface —
                // it offers no comment affordances.
                None,
                item,
                // No palette here: a card is built with no tab around it. "Add as note"
                // is still offered, and comes down to Untagged.
                Option::None,
                // No palette, so nothing to rank.
                Vec::new(),
                menu_format.clone(),
            )))
        });
    }
    // Taken before the editor moves into its wrappers, so a caller can put the
    // caret in it after mount — a descendant walk from outside cannot reach it
    // (see `SynopsisModal::build`).
    let handle = editor.handle();
    // The session hears how text arrived, to act on typed text only. No arrival
    // tally on a synopsis, so this is the editor's one listener.
    if let Some(session) = &replacement {
        editor = editor.on_text_inserted(session.arrival_listener());
    }
    let mut bound = TypographyBoundEditor::new(
        editor,
        typo.clone(),
        spell,
        replacement.map(|s| (doc.clone(), s)),
        EditorKind::Synopsis,
        format,
    )
    .with_new_text(doc.clone());
    if let Some(g) = games {
        bound = bound.with_writing_games(g);
    }
    if let Some(description) = description {
        bound = bound.with_access_description(description);
    }
    let widget = match caret {
        Some(band) => bound.with_caret_band(band),
        None => bound,
    };
    (
        widget.content_language(super::language_prop(language)),
        handle,
    )
}

/// A one-line name input bound to `field.value`, wired so an edit marks the tab dirty.
///
/// `name` is what a screen reader calls the field: nothing on screen labels it, and a
/// placeholder is gone once the field holds a title, and is never a name.
///
/// `TextInput` has no `on_change` hook and its text is a plain `Signal`, so the edit is
/// detected by watching that signal and **diffing against the loaded value** — an effect
/// that also fires on registration must not mark a freshly-opened tab dirty.
///
/// Without this, renaming a chapter in its own editor never set the dirty flag: no
/// autosave, no unsaved-changes prompt, and the edit was lost unless something else
/// happened to flush the tab.
pub fn title_input(
    field: &TitleField,
    name: impl Into<LocalizedString>,
    placeholder: impl Into<LocalizedString>,
    on_change: impl Fn() + 'static,
    on_commit: impl Fn() + 'static,
    // The language the title is written in, the item's own: a chapter title is the
    // writer's text, read and shaped like its prose. See `writing_column`'s note.
    language: Option<Signal<Option<LanguageTag>>>,
) -> impl Widget {
    title_widget(field, name, placeholder, on_change, on_commit, language).0
}

pub(crate) fn searchable_title_input(
    field: &TitleField,
    pending: crate::search::editor_result::PendingHit,
    name: impl Into<LocalizedString>,
    placeholder: impl Into<LocalizedString>,
    on_change: impl Fn() + 'static,
    on_commit: impl Fn() + 'static,
    language: Option<Signal<Option<LanguageTag>>>,
) -> impl Widget {
    let (widget, handle) = title_widget(field, name, placeholder, on_change, on_commit, language);
    crate::search::editor_result::Destination::new(
        widget,
        pending,
        frontend::common::entities::MatchField::Title,
        move |hit, id, ctx| {
            use teksilo::core::text_input_document::TextInputEditor;
            let length = hit.matched.chars().count();
            if handle
                .text()
                .chars()
                .skip(hit.start)
                .take(length)
                .eq(hit.matched.chars())
                && handle
                    .set_selection(hit.start..hit.start + length, false)
                    .is_ok()
            {
                ctx.ensure_widget_visible(id);
                ctx.request_focus_into(id);
            }
            true
        },
    )
}

fn title_widget(
    field: &TitleField,
    name: impl Into<LocalizedString>,
    placeholder: impl Into<LocalizedString>,
    on_change: impl Fn() + 'static,
    on_commit: impl Fn() + 'static,
    language: Option<Signal<Option<LanguageTag>>>,
) -> (impl Widget, teksilo::widgets::primitives::TextFieldHandle) {
    // `on_commit` fires when editing finishes (the field losing focus, or a click on a
    // control that takes none, before that control's command runs) and on Enter. A name
    // is also an identifier (the tree, the tab and the Inspector all show it), so it must
    // not wait for the autosave debounce the way prose can.
    let commit = Rc::new(on_commit);
    let (finished, submit) = (commit.clone(), commit);
    let input = TextInput::new(field.value.clone())
        .label(name)
        .placeholder(placeholder)
        .on_commit_fn(move |_ctx| finished())
        .on_submit_fn(move |_ctx| submit());
    let handle = input.handle();
    let widget = DirtyOnEdit {
        input: Some(input),
        value: field.value.clone(),
        is_edited: field.edited_probe(),
        on_change: Rc::new(on_change),
        child_id: None,
    }
    .content_language(super::language_prop(language));
    (widget, handle)
}

/// Wraps a title `TextInput` and reports genuine edits (see [`title_input`]).
pub(super) struct DirtyOnEdit {
    pub(super) input: Option<TextInput>,
    pub(super) value: Signal<String>,
    /// Reads back whether the field currently differs from what was loaded.
    pub(super) is_edited: Rc<dyn Fn() -> bool>,
    pub(super) on_change: Rc<dyn Fn()>,
    pub(super) child_id: Option<WidgetId>,
}

impl std::fmt::Debug for DirtyOnEdit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DirtyOnEdit").finish_non_exhaustive()
    }
}

impl Widget for DirtyOnEdit {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let input = self.input.take().expect("DirtyOnEdit built once");
        let id = ctx.add(input);
        self.child_id = Some(id);
        let (edited, on_change) = (self.is_edited.clone(), self.on_change.clone());
        ctx.effect(&self.value, move |_| {
            if edited() {
                on_change();
            }
        });
        vec![id]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.child_id
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }

    fn place_children(
        &self,
        bounds: Rect,
        _proposal: SizeProposal,
        children: &mut [WidgetPlacement],
        _ctx: &LayoutContext,
    ) {
        for child in children.iter_mut() {
            child.origin = Point::new(bounds.x, bounds.y);
            child.size = bounds.size();
        }
    }

    fn children(&self) -> Vec<WidgetId> {
        self.child_id.into_iter().collect()
    }
}

/// The **compact** synopsis box (a touch narrower than the main column so it reads as
/// subordinate) under a "Synopsis" disclosure — the dual-pane editor's upper half, where
/// it sits above the prose and must not push it off screen.
///
/// A disclosure like the epigraph's, so the writer can fold it away for one item and
/// keep it for another. `expanded` is the tab's own
/// [`ContentTab::synopsis_expanded`](crate::tabs::ContentTab::synopsis_expanded), which
/// remembers that fold per item.
///
/// Centred through [`CenterColumnFlowing`], **not** an `HStack` + `Spacer` — for the
/// same reason spelled out on [`synopsis_column`], which this had quietly drifted away
/// from. An alignment widget measures its child with an *unbounded* proposal, so the
/// `MaxSize` reported its full cap and this box stayed ~656px wide in a 300px window,
/// overhanging the tab to the right for the whole height of the scene. That overhang is
/// what the renderer then tried to stripe, and it froze the app (see [`centered`]).
//
// One parameter per independently-optional editor service (find, spell, replacement,
// format, typewriter, caret band, comments). Bundling them into a struct would only
// move the same list somewhere else while hiding which surfaces opt out of what —
// the sibling builders in this module carry the same allow for the same reason.
#[allow(clippy::too_many_arguments)]
pub fn synopsis_section(
    doc: &TextDocument,
    column_width: &Signal<f32>,
    typo: &EditorTypography,
    on_change: impl Fn() + 'static,
    spell: Option<Rc<SpellSession>>,
    replacement: Option<Rc<TextReplacementSession>>,
    // Where the built editor re-attaches its handle, so tab-level commands
    // (the format dock) can act on the synopsis the caret is actually in.
    handle_sink: Option<Rc<RefCell<Option<EditorHandle>>>>,
    format: Option<FormatViewModel>,
    // The ambient caret band for this surface — the shared preference plus this
    // document's language. `None` on the surfaces built without an app around
    // them (the widget tests), which draw no band.
    caret: Option<crate::shared::CaretBand>,
    // The writing games this project is playing (currently "Always forward"),
    // which may freeze this surface while one is on. `None` on the surfaces
    // built with no app around them (the widget tests). Which surfaces a game
    // covers is the game's own decision, taken against this editor's kind.
    games: Option<crate::writing_session::WritingGamesViewModel>,
    comments: Option<crate::comments::binding::CommentBinding>,
    // Where this editor fetches an image it meets but its document does not
    // have — a picture pasted in from another editor, or brought back by an
    // undo. `None` on the surfaces built without a project around them.
    images: Option<crate::shared::images::ImageSource>,
    // Whether this surface may be typed into — see `writing_column`.
    read_only: bool,
    // Forwarded straight to [`synopsis_editor`] — see its own note.
    anchor: Option<crate::margin_lane::LaneAnchor>,
    // Forwarded straight to [`synopsis_editor`] — see its own note.
    estimate_height: bool,
    // This project's tags, for the "Add as note" submenu — a writer picks a name out of
    // a synopsis as readily as out of the prose. `None` on the surfaces built with no
    // project around them and on the corkboard card, which is a preview rather than a
    // writing surface; the row is then not offered at all.
    capture: Option<crate::tabs::shared::editor::CapturePalette>,
    // The language this text is written in, declared on the editor alone. See
    // `writing_column`'s note. `None` on the surfaces built with no project around them.
    language: Option<Signal<Option<LanguageTag>>>,
    // Whether the disclosure is open. Written by its header, read by the tab.
    expanded: Signal<bool>,
) -> impl Widget {
    let synopsis_width = column_width.map(|w| (w - SYNOPSIS_WIDTH_INSET).max(0.0));
    // Laid out exactly like the epigraph's disclosure (`panes::epigraph_section`): the
    // header on the full text column, the box inset and centred under it. With the
    // header on the inset box instead, the two headers sat `SYNOPSIS_WIDTH_INSET / 2`
    // apart on a page that shows both.
    centered(
        teksu!(Accordion::new(tr!(synopsis()), expanded) {
            // The header is written on the page, above the box.
            title_color: crate::shared::page::INK
            content: CenterColumnFlowing::new(teksu!(
                MaxSize::width(synopsis_width.get()) {
                    max_width: synopsis_width.clone()
                    Expand::horizontal {
                        synopsis_editor(
                            doc,
                            typo,
                            SynopsisFit::Compact,
                            on_change,
                            Option::None,
                            spell,
                            replacement,
                            handle_sink,
                            format,
                            // Compact: a bounded six-line box, never pinned.
                            Option::None,
                            caret,
                            games,
                            comments,
                            images.clone(),
                            read_only,
                            anchor,
                            estimate_height,
                            capture.clone(), tr!(synopsis()),
                            language,
                        )
                    }
                }
            ))
        }),
        column_width,
    )
}

/// The centered, capped, **growing** synopsis column — no "Synopsis" caption (in a
/// stream it would repeat on every row, and the segment already says it).
///
/// Built exactly like [`writing_column`], and for the same reason: the editor is
/// intrinsic-sized and its own scroll bar suppressed, so it grows with the text while
/// the page's outer `ScrollArea` does the scrolling. It must go through
/// [`CenterColumnFlowing`], *not* an `HStack` + `Spacer` — an alignment widget measures
/// its child with an **unbounded** proposal, so the `MaxSize` would report its full cap
/// and the editor would never wrap or shrink to fit.
// Same shape as the builders above — see the note on `writing_column`.
#[allow(clippy::too_many_arguments)]
pub fn synopsis_column(
    doc: &TextDocument,
    column_width: &Signal<f32>,
    typo: &EditorTypography,
    on_change: impl Fn() + 'static,
    split: Option<SplitAction>,
    spell: Option<Rc<SpellSession>>,
    replacement: Option<Rc<TextReplacementSession>>,
    // Where the built editor re-attaches its handle, so tab-level commands
    // (the format dock) can act on the synopsis the caret is actually in.
    handle_sink: Option<Rc<RefCell<Option<EditorHandle>>>>,
    format: Option<FormatViewModel>,
    typewriter: Option<crate::shared::TypewriterSettings>,
    // The ambient caret band for this surface — the shared preference plus this
    // document's language. `None` on the surfaces built without an app around
    // them (the widget tests), which draw no band.
    caret: Option<crate::shared::CaretBand>,
    // The writing games this project is playing (currently "Always forward"),
    // which may freeze this surface while one is on. `None` on the surfaces
    // built with no app around them (the widget tests). Which surfaces a game
    // covers is the game's own decision, taken against this editor's kind.
    games: Option<crate::writing_session::WritingGamesViewModel>,
    comments: Option<crate::comments::binding::CommentBinding>,
    // Where this editor fetches an image it meets but its document does not
    // have — a picture pasted in from another editor, or brought back by an
    // undo. `None` on the surfaces built without a project around them.
    images: Option<crate::shared::images::ImageSource>,
    // Whether this surface may be typed into.
    //
    // A **construction-time** choice, not a runtime flag: `RichTextEditor` fixes
    // its read-only policy when it is built, and nothing can flip it afterwards.
    // That is why a tab is rebuilt when a trashed item is *restored* rather
    // than merely re-bound (see `EditorsViewModel::items_updated`). Trashing
    // goes the other way: the tab is closed, and this surface is then reached
    // only by opening a still-trashed item from the Trash dock.
    //
    // Read-only rather than disabled, deliberately. A trashed item's text is
    // still the writer's text: they must be able to select it, read it and copy
    // it out — the one thing a disabled surface takes away and the one thing
    // someone looking at a scene they just deleted actually wants.
    //
    // **What it covers.** The policy applies to the *input* paths: the IME
    // descriptor is left unset and drops are refused, so nothing a writer types
    // or drags reaches the text. It is **not** a policy on `EditorHandle`, whose
    // `insert_text`/`insert_djot` write straight to the cursor — that is the API
    // paste, Insert footnote and a version restore all go through, and gating it
    // here would make restoring into a trashed item impossible. A command that
    // must respect the trash has to check it itself; see the
    // `the_gate_stops_typing_and_not_the_programmatic_api` test.
    read_only: bool,
    // This tab's view-state ports, and the caret it opens at, for the combinations
    // whose **main** widget is their synopsis: a Part, a BookBegin, and the own page
    // of a Part, a Book or a plain folder. Those have no prose column to publish a
    // handle or to put the remembered caret back, so this does it instead.
    //
    // `None` everywhere else, and deliberately so. A scene's compact synopsis box
    // must not claim the slot its prose editor owns, a stream shows one synopsis per
    // row so there is no single "the" caret to remember, and an epigraph is a field
    // on a page rather than the page itself.
    view_state: Option<crate::shared::ViewStateBinding>,
    // Forwarded straight to [`synopsis_editor`] — see its own note.
    anchor: Option<crate::margin_lane::LaneAnchor>,
    // Forwarded straight to [`synopsis_editor`] — see its own note.
    estimate_height: bool,
    // This project's tags, for the "Add as note" submenu — a writer picks a name out of
    // a synopsis as readily as out of the prose. `None` on the surfaces built with no
    // project around them and on the corkboard card, which is a preview rather than a
    // writing surface; the row is then not offered at all.
    capture: Option<crate::tabs::shared::editor::CapturePalette>,
    // Forwarded straight to [`synopsis_editor`] — see its own note.
    name: LocalizedString,
    // The language this text is written in, declared on the editor alone. See
    // `writing_column`'s note. `None` on the surfaces built with no project around them.
    language: Option<Signal<Option<LanguageTag>>>,
) -> CenterColumnFlowing {
    let synopsis_width = column_width.map(|w| (w - SYNOPSIS_WIDTH_INSET).max(0.0));
    // Read back below, once the editor has been constructed. Cloned first because
    // the sink itself is moved into the builder.
    let sink_probe = view_state.as_ref().and(handle_sink.clone());
    let mut column = CenterColumnFlowing::new(teksu!(
        MaxSize::width(synopsis_width.get()) {
            max_width: synopsis_width.clone()
            Expand::horizontal {
                synopsis_editor(
                    doc,
                    typo,
                    SynopsisFit::Growing,
                    on_change,
                    split,
                    spell,
                    replacement,
                    handle_sink,
                    format,
                    typewriter,
                    caret,
                    games,
                    comments,
                    images.clone(),
                    read_only,
                    anchor,
                    estimate_height,
                    capture.clone(), name,
                    language,
                )
            }
        }
    ));
    // `synopsis_editor` fills `handle_sink` as it constructs the editor, so the
    // handle is already in it by the time the builder above has returned. The same
    // construction-time contract `writing_column` relies on for the prose handle,
    // and the reason this can be done here rather than from a `build`.
    if let Some(vs) = &view_state
        && let Some(handle) = sink_probe.and_then(|s| s.borrow().clone())
    {
        *vs.page_editor.borrow_mut() = Some(handle.clone());
        // The page's main editor, so a press on the empty page around it lands
        // here, as it does around the prose of a page that has some.
        let caret = super::PageCaret::new(&handle, doc);
        *vs.page_caret.borrow_mut() = Some(caret.clone());
        column = column.caret_beside(caret);
        // Unclamped, for the reason `writing_column` gives: the cursor's own
        // `set_position` clamps to the maximum cursor position, and
        // `character_count` is a smaller number that does not count block
        // separators.
        handle.select_range(vs.initial.caret, vs.initial.caret);
    }
    column
}
