// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! **Mounting a lane beside a writing surface.**
//!
//! The providers say where their marks are; this is what asks them, and when.
//!
//! ## Why the marks are resolved during layout
//!
//! Because that is the only moment the answer exists. A mark's position comes
//! from the editor's laid-out geometry, and the editor is laid out during layout;
//! before the first pass there is no geometry at all, and after every edit there
//! is different geometry. Resolving at build time would freeze the marks at
//! whatever the document looked like when the pane was constructed.
//!
//! So [`LaneHost`] does what [`CommentMargin`](crate::comments::margin) does:
//! computes in the layout pass and publishes the result. The difference is where
//! it publishes to — `CommentMargin` paints its own marks, and this hands them to
//! a widget that is not its own.
//!
//! **That publication is only safe because the lane binds its marks at
//! `RepaintOnly`.** Writing a signal from a layout pass is exactly the shape
//! `ScrollArea` uses for its own scroll metrics, and its source carries the
//! warning that binding one of them at `Relayout` "becomes an instant layout
//! loop". The lane's own tests pin the level.
//!
//! ## Why it is guarded twice
//!
//! Layout runs on every dirty frame, which while a writer is typing is every
//! frame. Walking the document sixty times a second to produce the same marks is
//! not acceptable, so nothing is recomputed unless an **input** actually moved —
//! a revision, a query, a comment, a height. And the publication itself is
//! guarded again by a fingerprint, so a recompute that produces identical marks
//! does not dirty the lane either.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::widgets::{LaneBar, LaneMark, LaneSpan, MarginLane};
use common::types::EntityId;
use skribisto_model::analysis::prose_stats::DialogueMarkers;
use teksilo::canvas::Rect;
use teksilo::core::binding::BindingLevel;
use teksilo::core::widget::{LayoutContext, LayoutResponse, PaintContext, Widget, WidgetPlacement};
use teksilo::core::widget_id::WidgetId;
use teksilo::prelude::*;
use teksilo::widgets::{MenuItem, MenuList, ScrollArea};

use super::{CommentAnchor, LaneCall, LaneExtent, LaneSurface, locate, query, resolve, texture};
use crate::format::EditorKind;

/// One document the lane maps.
///
/// A tab has one; a stream has as many as it has rows.
#[derive(Clone)]
pub struct LaneRow {
    pub item: EntityId,
    pub doc: teksilo::text_document::TextDocument,
    /// This document's comment door, for the live anchors. `None` where the
    /// surface has none, and the comments provider then simply contributes
    /// nothing rather than falling back to the stored offsets, which lag.
    pub comments: Option<crate::comments::binding::CommentBinding>,
    /// This document's live spell session, for the misspelling marks. `None`
    /// where the surface has none, and the provider then contributes nothing
    /// rather than re-checking the document itself -- which would flag the word
    /// the caret is in, the one thing the editor deliberately does not do.
    pub spell: Option<Rc<crate::spellcheck::SpellSession>>,
    /// How this item marks speech, for the texture. Resolved once: it changes
    /// only when the project's language or house quote style does, and both of
    /// those rebuild the surfaces anyway.
    pub markers: DialogueMarkers,
}

/// Everything a mounted lane reads, gathered once at build.
///
/// One shape for both flavours rather than two, because the tab case is genuinely
/// the stream case with one row and the whole extent — and two code paths that have
/// to agree about how a mark is placed is how they stop agreeing.
pub struct LaneInputs {
    pub app_ctx: Rc<frontend::AppContext>,
    pub ids: crate::app_ids::AppIds,
    pub surface: LaneSurface,
    pub kind: EditorKind,
    /// **The writing surface this lane is mounted on**, shared with every editor
    /// that surface built.
    ///
    /// Without it "the editor showing item X" has more than one answer and the
    /// registry broke the tie by registration order — so a dual-pane tab's Side
    /// page mapped its marks against the Top arm's frozen geometry, and a scene
    /// open both in a tab and as a row of the Full Chapter beside it had one of
    /// the two lanes converting offsets against the other's column. See
    /// [`LaneScope`](crate::margin_lane::LaneScope), and
    /// [`FormatViewModel::handle_for_item`](crate::format::FormatViewModel::handle_for_item)
    /// for why naming one means *only* that surface may answer.
    pub scope: super::LaneScope,
    pub format: crate::format::FormatViewModel,
    pub rows: LaneRows,
}

/// What a lane maps: the documents currently **placed** on its surface.
///
/// One case, not two, and a tab is genuinely the degenerate stream: one row whose
/// slice is the whole strip. Keeping a separate single-document variant would have
/// been two code paths that must agree about where a mark belongs, which is how
/// they stop agreeing — and the tab needs the placement report anyway, because that
/// is the only thing that tells its lane a reflow happened.
pub enum LaneRows {
    /// The rows are taken from what has actually been **placed**, and resolved
    /// through `row` on demand.
    ///
    /// ⚠ `row` must not open a document. It is only ever called for an item the
    /// extents already hold, which means the row was built, which means its
    /// document is already open — `StreamViewModel::row_doc` is then a cache hit.
    /// Called for a row that was never built it would perform a full synchronous
    /// Djot import, which is what once made switching a Book to Full Book freeze
    /// for seconds.
    Placed {
        extents: super::RowExtents,
        row: Rc<dyn Fn(EntityId) -> Option<LaneRow>>,
    },
}

impl LaneRows {
    /// The rows themselves, without asking where they sit.
    ///
    /// For the binding pass in `build`, which wants each row's editor and nothing
    /// about its geometry — and where a placeholder extent would read as if the
    /// numbers meant something.
    fn placed_rows(&self) -> Vec<LaneRow> {
        let Self::Placed { extents, row } = self;
        extents
            .items()
            .into_iter()
            .filter_map(|item| row(item))
            .collect()
    }

    fn extents(&self) -> &super::RowExtents {
        let Self::Placed { extents, .. } = self;
        extents
    }
}

/// One mapped row, in **both** coordinate spaces.
///
/// The two are deliberately kept apart and deliberately both here, because they
/// answer different questions and only one of them may move.
///
/// `extent` is the **map**: the row's share of the manuscript, which must hold
/// still while the writer reads. `pixels` is where the row actually landed in the
/// scroll area, which is revised for as long as estimated heights keep being
/// replaced by real ones. Mapping marks with `pixels` is the bug this module's
/// history is mostly about; but the viewport box is not a mark, and drawing *it*
/// from the map would be the opposite mistake -- it would stop tracking what the
/// writer can actually see.
///
/// So: the map is stable, the box is truthful, and this struct is the only place
/// the two meet.
struct MappedRow {
    row: LaneRow,
    /// The whole row's slice of the map, furniture included.
    ///
    /// What the **viewport box** is measured against, because scrolling through an
    /// epigraph is still scrolling through this row.
    extent: LaneExtent,
    /// The slice the row's **prose** occupies, which is the extent above narrowed
    /// to where the editor's text actually sits inside the row.
    ///
    /// A writing page is not only its manuscript. A Scene carries an epigraph and a
    /// synopsis editor above the prose, a stream row carries its heading, and all of
    /// it is inside the row and scrolls with it. Placing marks against the whole row
    /// put the first paragraph of the scene at the top of the strip while the
    /// viewport box, which measures real pixels, was still down in the epigraph:
    /// the two disagreed by exactly the height of the furniture. Reported against a
    /// Scene view, where the furniture is tall enough to see; the streams had it too
    /// and hid it, their rows being separated by nothing thicker than a heading.
    ///
    /// `locate.rs` names this as its one deliberate approximation and rests it on
    /// "for a tab that is invisible: there is nothing else in the extent". There is.
    text: LaneExtent,
    /// Top and height in the scroll content's own pixels.
    pixels: (f32, f32),
}

/// One row's placement in both spaces, without the row.
///
/// What the two conversions actually need, and what the jump handler keeps: a
/// `LaneRow` owns a `TextDocument` and a comment binding, and holding those alive
/// in a closure to answer a question about geometry would be both wasteful and a
/// lifetime nobody intended.
#[derive(Clone, Copy)]
struct RowSpan {
    /// Top and height in the scroll content's own pixels.
    pixels: (f32, f32),
    /// The row's slice of the map.
    extent: LaneExtent,
}

impl MappedRow {
    fn span(&self) -> RowSpan {
        RowSpan {
            pixels: self.pixels,
            extent: self.extent,
        }
    }
}

/// What a row's measured paragraphs were measured against: its text and its layout.
///
/// The layout is two numbers, because neither alone names it: a reflow at a new width
/// can leave the height unchanged, and two widths can break the same text into lines of
/// the same total height. See [`LaneHost::row_units`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct UnitsKey {
    revision: u64,
    height: u32,
    width: u32,
}

impl UnitsKey {
    fn of(revision: u64, handle: &teksilo::widgets::rich_text::EditorHandle) -> Self {
        Self {
            revision,
            height: handle.content_height().unwrap_or(0.0).to_bits(),
            width: handle.layout_width().unwrap_or(0.0).to_bits(),
        }
    }
}

/// One row's layout, as two fingerprint terms: the height of its laid-out text and the
/// width its lines were broken at.
///
/// A row with no laid-out text yet (or no editor at all) is distinguished from one whose
/// text happens to be zero pixels tall or wide, so the frame that gains geometry is never
/// mistaken for the frame before it.
fn layout_terms(handle: Option<&teksilo::widgets::rich_text::EditorHandle>) -> [u64; 2] {
    let term = |px: Option<f32>| px.map_or(u64::MAX, |px| u64::from(px.to_bits()));
    [
        term(handle.and_then(|h| h.content_height())),
        term(handle.and_then(|h| h.layout_width())),
    ]
}

/// **Where an editor's laid-out text begins, in window space.**
///
/// The same offset asked for in both spaces and subtracted: `window_y` is where the
/// first *line* is drawn, `content_y` is how far that line sits below the top of the
/// laid-out text, so the difference is the text's own origin — which is what every
/// local fraction [`locate::locate_span`] hands back is measured from.
///
/// A free function of two numbers so the rule can be checked against a real editor
/// without a mounted lane: what has to hold is that this does **not** move when the
/// first paragraph's top spacing does, because the text's origin does not move —
/// only the first line inside it does.
///
/// Taking the first line's window rect alone (which is what this used to do) counted
/// that spacing twice, once here and once again in the paragraph's own fraction. See
/// [`LaneHost::text_extent`].
fn content_origin(window_y: f32, content_y: f32) -> f32 {
    window_y - content_y
}

/// A row's slice, narrowed to the part of it a text occupies.
///
/// Split out from [`LaneHost::text_extent`], which is the half that has to ask a
/// live editor where its text is; this is what it does with the answer, and the
/// half worth testing.
///
/// A text taller than the row holding it means the row has not settled yet.
/// Claiming more of the strip than the row owns would put its marks on top of its
/// neighbour's, so both ends clamp inside the slice.
fn narrow(extent: LaneExtent, row_height: f32, text_top: f32, text_height: f32) -> LaneExtent {
    let scale = (text_height / row_height).min(1.0);
    let offset = (text_top / row_height).min(1.0 - scale).max(0.0);
    LaneExtent {
        offset: extent.offset + extent.scale * offset,
        scale: extent.scale * scale,
    }
}

/// Where a **pixel** position in the scroll content falls on the map.
///
/// Rows are in document order, so this walks until it finds the one containing
/// `at` and interpolates inside it. A position above the first row or below the
/// last clamps to the ends rather than extrapolating, since there is no content
/// out there to be a fraction of.
fn map_fraction_at(rows: &[RowSpan], at: f32) -> f32 {
    let Some(first) = rows.first() else {
        return 0.0;
    };
    if at <= first.pixels.0 {
        return first.extent.offset;
    }
    for span in rows {
        let (top, height) = span.pixels;
        if height > 0.0 && at < top + height {
            return span.extent.place(((at - top) / height).clamp(0.0, 1.0));
        }
    }
    rows.last()
        .map(|s| s.extent.offset + s.extent.scale)
        .unwrap_or(1.0)
}

/// The inverse: where a fraction **of the map** is, in scroll content pixels.
///
/// What a click on the lane means. Going through the same rows in the same order
/// is what makes jumping land on the thing the writer aimed at, rather than at the
/// same fraction of a differently-shaped space.
fn pixel_at_fraction(rows: &[RowSpan], fraction: f32) -> f32 {
    let Some(first) = rows.first() else {
        return 0.0;
    };
    if fraction <= first.extent.offset {
        return first.pixels.0;
    }
    for span in rows {
        let LaneExtent { offset, scale } = span.extent;
        if fraction < offset + scale {
            let local = if scale > 0.0 {
                ((fraction - offset) / scale).clamp(0.0, 1.0)
            } else {
                0.0
            };
            return span.pixels.0 + local * span.pixels.1;
        }
    }
    rows.last().map(|s| s.pixels.0 + s.pixels.1).unwrap_or(0.0)
}

/// A row's weight from its character count, kept separate from the document so
/// the rule is testable without building one.
///
/// The floor is the rule: a scene with no prose still holds a hairline of the
/// strip. It has no reading length and deserves none, but it can carry a comment,
/// and a mark with nowhere to land is worse than a mark a pixel out of place.
fn row_weight_from_chars(chars: usize) -> f32 {
    chars.max(1) as f32
}

/// What one square image is worth, in characters.
///
/// **An image is one character.** It occupies a single `U+FFFC` in the document,
/// so a scene that is a line of prose and a full-page plate weighs twenty-two --
/// and takes twenty-two characters' worth of the strip while taking most of a
/// screen to scroll past. Its marks crowd into a sliver and, in a stream, every
/// other scene is handed the room it should have had.
///
/// So an image is weighed by what it will occupy instead. Its **aspect ratio** is
/// stored, exact, and does not move -- which is the same standard the character
/// count is held to, and the reason the laid-out height is not used here even
/// though it is the number actually wanted: heights are revised as a reader
/// arrives, and a map that moves is the bug this module exists to record.
///
/// The constant is a nominal manuscript measure rather than a measurement: a
/// column is set around sixty characters wide, and is about twenty-five lines
/// tall in its own width -- so a square image is worth about sixty times
/// twenty-five. A tall image is worth proportionally more, a wide one less. It is
/// an approximation and says so; what it replaces was not an approximation but a
/// mistake.
const CHARS_PER_SQUARE_IMAGE: f32 = 1500.0;

/// Most an image may be worth, in characters.
///
/// A very tall thumbnail -- a map, a family tree -- would otherwise take a slice
/// of the lane larger than a chapter's, and a strip that is mostly one plate has
/// stopped mapping the book. Ten square images' worth is already an extreme page.
const MAX_IMAGE_CHARS: f32 = 10.0 * CHARS_PER_SQUARE_IMAGE;

/// What one image is worth, in characters. See [`CHARS_PER_SQUARE_IMAGE`].
///
/// Zero for an image with no stored width: the aspect ratio is the whole of what
/// this reads, and an image that does not say how wide it is has not said
/// anything. Zero rather than a default, because a guessed shape would put a
/// scene's marks somewhere specific and wrong.
fn image_chars(width: u32, height: u32) -> f32 {
    if width == 0 {
        return 0.0;
    }
    let aspect = height as f32 / width as f32;
    (aspect * CHARS_PER_SQUARE_IMAGE).min(MAX_IMAGE_CHARS)
}

/// A row's weight: its characters, plus what its images will occupy.
///
/// Walks the same flow snapshot the texture does, and for the same reason -- one
/// lock and one pass, where `blocks()` would re-lock per block. Nested frames are
/// not descended, matching [`texture::units`]: a table's cells are not prose and
/// do not carry the marks this weighs for.
fn row_weight(doc: &teksilo::text_document::TextDocument) -> f32 {
    use teksilo::text_document::{FlowElementSnapshot, FragmentContent};
    let mut chars = 0usize;
    let mut images = 0.0f32;
    for element in doc.snapshot_flow().elements {
        let FlowElementSnapshot::Block(block) = element else {
            continue;
        };
        chars += block.text.chars().count();
        for fragment in block.fragments {
            if let FragmentContent::Image { width, height, .. } = fragment {
                images += image_chars(width, height);
            }
        }
    }
    row_weight_from_chars(chars) + images
}

/// One switch a lane's context menu offers: what to call it, and the flag itself.
///
/// A pair rather than a widget so the list can be tested. What has to hold is
/// that the flag is *the same flag* the settings page writes, and a test that
/// built menu widgets could only look at their labels.
pub(super) struct LaneSwitch {
    pub label: LocalizedString,
    pub flag: Signal<bool>,
}

/// What a lane offers when it is right-clicked, in order.
///
/// The providers registered for this surface, then the two switches that turn
/// off what is drawing them. Ordered so the destructive one is last and cannot
/// be hit on the way to a mark.
///
/// **Every flag comes from `SettingsStore::signal`, which is get-or-create**:
/// the same key returns clones of one signal, so this menu, the Margin marks
/// settings page and the per-provider gate in [`resolve`] are
/// three views of one flag rather than three copies of a value. That is the
/// whole reason this is safe to offer in two places at once, and it is why the
/// test below flips one and reads the other.
pub(super) fn lane_switches(
    store: &teksilo::settings::SettingsStore,
    surface: LaneSurface,
) -> Vec<LaneSwitch> {
    let mut out: Vec<LaneSwitch> = super::registered_for(surface)
        .into_iter()
        .map(|spec| LaneSwitch {
            label: (spec.label)(),
            flag: store.signal(&spec.settings_key(), spec.default_on),
        })
        .collect();
    out.push(LaneSwitch {
        label: tr!(settings_margin_lane_texture()),
        flag: store.signal(
            crate::MARGIN_LANE_TEXTURE_KEY,
            crate::MARGIN_LANE_TEXTURE_DEFAULT,
        ),
    });
    out.push(LaneSwitch {
        label: tr!(settings_margin_lane_enabled()),
        flag: store.signal(
            crate::MARGIN_LANE_ENABLED_KEY,
            crate::MARGIN_LANE_ENABLED_DEFAULT,
        ),
    });
    out
}

/// The lane's own context menu: turn a kind of mark on or off where you are
/// looking at it, without going to Settings for a switch you can see the effect
/// of from here.
///
/// `checked`, not `reflect_checked`: activation writes the flag, which is what
/// makes this a control rather than a readout. The lane already binds every one
/// of these keys at `Rebuild` (see `LaneHost::build`), so the strip redraws
/// before the menu has finished closing.
///
/// Built at click time from the live registry rather than captured at mount, so
/// an extension that registers a provider after this surface was built still
/// appears in it.
///
/// The last item turns the lane itself off, so the thing that was right-clicked
/// disappears. That is the convention -- an overview ruler's own menu hides the
/// ruler -- and it is last for the same reason a delete is last.
fn lane_menu(store: &teksilo::settings::SettingsStore, surface: LaneSurface) -> MenuList {
    let switches = lane_switches(store, surface);
    let providers = switches.len().saturating_sub(2);
    let mut menu = MenuList::new();
    for (i, switch) in switches.into_iter().enumerate() {
        // Between what the lane marks and what draws it at all.
        if i == providers {
            menu = menu.separator();
        }
        menu = menu.item(MenuItem::new(switch.label).checked(switch.flag));
    }
    menu
}

/// Build the lane for a single-document surface, beside `area`.
///
/// Always returns a widget, never an `Option`: whether the lane is *shown* is a
/// live preference, and a caller that decided it at construction time would leave
/// the writer flipping the View menu switch with nothing happening until the tab
/// was rebuilt for some other reason. The host reads the switches in its own
/// `build` and binds them, so the column appears and disappears where the writer
/// expects it to.
pub fn lane_for(area: &ScrollArea, inputs: LaneInputs) -> impl Widget {
    LaneHost {
        scroll: area.scroll_y_signal().clone(),
        max_scroll: area.max_scroll_y_signal().clone(),
        viewport_top: Signal::new(0.0),
        viewport_span: Signal::new(1.0),
        map: Rc::new(RefCell::new(Vec::new())),
        weights: RefCell::new(HashMap::new()),
        row_units: RefCell::new(HashMap::new()),
        caret_pulse: Signal::new(0),
        watched: RefCell::new(HashMap::new()),
        child: None,
        marks: Signal::new(Vec::new()),
        bars: Signal::new(Vec::new()),
        caret: Signal::new(None),
        texture_on: Cell::new(false),
        store: RefCell::new(None),
        theme: RefCell::new(None),
        inputs,
        last_inputs: Cell::new(0),
        last_output: Cell::new(0),
        texture_scale: Cell::new(0),
    }
}

/// The wrapper that resolves a lane's marks against live geometry.
struct LaneHost {
    scroll: Signal<f32>,
    max_scroll: Signal<f32>,
    /// Where the viewport's top and bottom sit **on the map**, which is not where
    /// they sit in the scroll area's pixels. See [`MappedRow`].
    viewport_top: Signal<f32>,
    viewport_span: Signal<f32>,
    /// The last pass's mapping, for the jump handler.
    ///
    /// Behind an `Rc` because `on_jump` is built once, in `build`, and has to see
    /// what the newest `place_children` learned. A closure capturing the rows by
    /// value would go on answering with the shape the book had when the lane was
    /// mounted.
    map: Rc<RefCell<Vec<RowSpan>>>,
    /// Each row's weight, against the document revision it was counted at.
    weights: RefCell<HashMap<EntityId, (u64, f32)>>,
    /// Each row's paragraphs in its own coordinates, against the text revision and the
    /// layout they were measured at. See [`LaneHost::row_units`].
    #[allow(clippy::type_complexity)]
    row_units: RefCell<HashMap<EntityId, (UnitsKey, Rc<Vec<texture::Paragraph>>)>>,
    /// Bumped by the cursor and focus watches, and bound at `Relayout` so the
    /// next pass re-reads the caret. A counter rather than the answer itself,
    /// because the watches fire where the answer cannot safely be computed -- see
    /// [`LaneHost::watch_carets`].
    caret_pulse: Signal<u64>,
    /// The live cursor and focus watches, one entry per mapped row. Dropping a
    /// handle detaches its observer, so pruning this is what stops a torn-down
    /// row's editor from going on driving the rule.
    watched: RefCell<HashMap<EntityId, Vec<teksilo::core::signal::ObserverHandle>>>,
    child: Option<WidgetId>,
    marks: Signal<Vec<LaneMark>>,
    bars: Signal<Vec<LaneBar>>,
    caret: Signal<Option<f32>>,
    texture_on: Cell<bool>,
    /// Read in `build`, where a `BuildContext` exists. The panes that mount a lane
    /// are plain `fn(&ContentTab) -> impl Widget` and have none.
    store: RefCell<Option<teksilo::settings::SettingsStore>>,
    /// The **live** theme, not a copy of the palette taken at build.
    ///
    /// A mark's colour is resolved here rather than in the widget, because a
    /// provider names a palette slot and the host is what turns a slot into a
    /// colour. That resolution used to run against `ctx.theme().colors` cloned in
    /// `build` — and `WidgetTree::set_theme` marks the tree dirty for **relayout and
    /// repaint, not rebuild**, so `build` never ran again and the strip kept the
    /// previous theme's palette for as long as the tab was open. Light-to-dark left
    /// every mark in the light theme's colours, which is exactly the failure
    /// [`resolve`]'s own doc says the host takes the colour back to
    /// prevent: "a mark that fails contrast on a theme it never saw".
    ///
    /// Two things had to change together, and neither alone was enough: the theme's
    /// generation is a term of [`input_fingerprint`](Self::input_fingerprint), so a
    /// switch gets past the recompute guard, and the colour is a term of
    /// [`output_fingerprint`], so the new marks get past the publication guard.
    ///
    /// The `Theme` itself is only cloned **past** the guard: `recompute` runs on
    /// every dirty frame and `generation()` is a field read, where `get()` copies
    /// the whole theme.
    theme: RefCell<Option<Signal<teksilo::core::styles::Theme>>>,
    inputs: LaneInputs,
    /// Fingerprint of everything the marks are derived *from*.
    last_inputs: Cell<u64>,
    /// Fingerprint of the marks themselves.
    last_output: Cell<u64>,
    /// The longest paragraph the texture has ever scaled against, in words.
    ///
    /// Held here rather than derived per pass, and monotone — see
    /// [`texture::bars_from`] for the reported bug that made it so.
    texture_scale: Cell<usize>,
}

impl std::fmt::Debug for LaneHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LaneHost").finish_non_exhaustive()
    }
}

impl LaneHost {
    /// **This lane's own editor for `item`**, and the only way any of this module
    /// asks for one.
    ///
    /// One door rather than seven call sites, because the argument that makes the
    /// answer correct — the surface — is easy to leave off and fails silently when
    /// it is: the lookup falls back to whichever editor registered first and the
    /// strip goes on drawing, in the wrong places. See
    /// [`LaneInputs::scope`].
    fn handle_for(&self, item: EntityId) -> Option<teksilo::widgets::rich_text::EditorHandle> {
        self.inputs
            .format
            .handle_for_item(item, self.inputs.kind, Some(self.inputs.scope))
    }

    /// Has anything the marks depend on moved since the last pass?
    ///
    /// Every term is O(1): a document revision per row, the arbiter's generation,
    /// each comment set's generation, the row extents' generation (which is what a
    /// reflow moves), the theme's own generation, and **each row's layout**: the
    /// height of its laid-out text and the width its lines were broken at (see
    /// [`layout_terms`]).
    ///
    /// That last one is not redundant with the extents, and leaving it out was a real
    /// bug rather than a hypothetical. On the frame a page is first laid out there is
    /// no text geometry yet, so every mark resolves to nothing; on the next frame the
    /// geometry exists but every other term is identical, the guard fires, and the
    /// lane stays empty **for the life of the tab**. The height is the term that
    /// distinguishes "not laid out" from "laid out", so it is what lets the second
    /// frame do the work the first could not.
    ///
    /// The width is there for the reflow the height cannot see: re-broken at a new
    /// width, one paragraph can gain a line as another loses one, and the text is as
    /// tall as before. Every bar below the first of them has moved, and with the height
    /// alone the guard turned the pass away. A stream that sets its rows in by their
    /// level re-wraps rows that way whenever the setting changes or a part is added
    /// above them.
    ///
    /// Deliberately **not** the marks themselves: deciding whether to recompute by
    /// recomputing would defeat the whole guard.
    fn input_fingerprint(&self, rows: &[MappedRow], height: f32) -> u64 {
        let mut h = Fnv::new();
        h.add(query::active_query().generation());
        h.add(height.to_bits() as u64);
        // **The theme**, because a mark's colour is resolved here and a theme switch
        // relayouts without rebuilding. The generation rather than the palette: this
        // runs before the guard, on every dirty frame, and `get()` copies a `Theme`.
        h.add(
            self.theme
                .borrow()
                .as_ref()
                .map_or(0, |theme| theme.generation()),
        );
        h.add(self.inputs.rows.extents().generation().get());
        // Every provider that named a counter to watch, as one number. Once per
        // pass rather than per row: a provider's trigger is a property of the
        // provider, not of the document it is being asked about.
        //
        // The binding in `build` is what gets this pass to run at all; this is
        // what stops the guard below deciding nothing has changed once it does.
        // Both are needed, and either alone is silent.
        //
        // Through `refresh_generations` rather than `registered_for`, which
        // clones a spec per provider: this line is above the guard, so it runs on
        // every layout pass of a scroll, and it must not allocate to say
        // "nothing moved".
        h.add(super::refresh_generations(self.inputs.surface));
        for MappedRow { row, .. } in rows {
            h.add(row.item);
            h.add(row.doc.content_revision());
            h.add(
                row.comments
                    .as_ref()
                    .map_or(0, |c| c.view_model().model().structure_signal().get()),
            );
            // The spell session's own counter, for the same reason the comments'
            // is here: the flagged set moves without the document changing --
            // installing a dictionary, muting a language, or the caret leaving
            // the word it was exempting. Bound to the document revision alone,
            // a writer clicking away from a word they had just typed would
            // watch the page squiggle it and the lane not.
            h.add(row.spell.as_ref().map_or(0, |s| s.generation()));
            for term in layout_terms(self.handle_for(row.item).as_ref()) {
                h.add(term);
            }
        }
        h.finish()
    }

    fn recompute(&self, bounds: Rect) {
        // **A lane that is not drawn does no work.** `place_children` runs even for a
        // widget with no children, so without this the writer's own switch would
        // stop the painting and leave every keystroke still resolving marks and
        // walking documents for a strip that is not on screen. `build` is where the
        // switches are read; this is the one flag that carries their answer out.
        if self.child.is_none() {
            return;
        }
        let store = self.store.borrow();
        let theme = self.theme.borrow();
        let (Some(store), Some(theme)) = (store.as_ref(), theme.as_ref()) else {
            return;
        };
        let texture_on = self.texture_on.get();
        #[cfg(feature = "debug-traces")]
        if lane_debug() {
            eprintln!(
                "BOUNDS x={:.1} y={:.1} w={:.1} h={:.1} texture_on={texture_on} \
                 marks={} bars={} query={:?}",
                bounds.x,
                bounds.y,
                bounds.width,
                bounds.height,
                self.marks.get().len(),
                self.bars.get().len(),
                query::active_query().get().map(|q| q.text),
            );
        }
        #[cfg(feature = "debug-traces")]
        let started = lane_debug().then(std::time::Instant::now);
        let rows = self.resolve(bounds.y);

        // **The viewport box, every pass and outside the guard.** Scrolling changes
        // no document, no extent and no mark, so the fingerprint below is
        // bit-identical for it -- and the box would sit still while the writer
        // scrolled past it. Two interpolations over a row list that is already in
        // hand, and its own `set_if_changed`.
        self.publish_viewport(&rows, bounds.height);

        // **The caret first, and outside the guard.** Moving the caret changes no
        // document revision, no comment set, no extent and no height, so the
        // fingerprint below is bit-identical for it — and a writer clicking into
        // another scene or arrowing through a paragraph would watch the lane's
        // caret rule sit where it was until their next keystroke. It is two O(1)
        // reads and its own `set_if_changed`, so paying for it every pass costs
        // nothing and asking the guard about it would cost a document walk.
        self.publish_caret(&rows);

        let fingerprint = self.input_fingerprint(&rows, bounds.height);
        if fingerprint == self.last_inputs.get() {
            #[cfg(feature = "debug-traces")]
            if let Some(started) = started {
                eprintln!("LANE guard=hit us={}", started.elapsed().as_micros());
            }
            return;
        }
        self.last_inputs.set(fingerprint);

        // Past the guard, and only here: `Signal::get` copies the whole `Theme`, and
        // `recompute` runs on every dirty frame. The guard above saw the cheap half
        // of the same question — the theme's generation.
        let colors = &theme.get().colors;

        // Every row of this pass shares one read of the Work's names, for the
        // boundary marks of untitled rows.
        let _names = super::providers::names_pass();
        let mut marks = Vec::new();
        let mut units = Vec::new();
        #[cfg(feature = "debug-traces")]
        let (mut marks_us, mut units_us) = (0u128, 0u128);

        for MappedRow { row, text, .. } in &rows {
            // A row whose editor has not been built is simply skipped. That is the
            // normal state of everything below the fold in a long Book, and it is
            // why a lane must never substitute a zero position: a mark at fraction 0
            // is not "unknown", it is "the top of the manuscript", stated with total
            // confidence.
            let Some(handle) = self.handle_for(row.item) else {
                continue;
            };
            // The prose's slice, not the row's: the marks belong to the text, and
            // the furniture above it is a gap they must not spill into.
            let extent = *text;

            let locate = locate::locator(handle.clone(), extent);
            let anchors = comment_anchors(row.comments.as_ref());
            // The pushed set, so the lane marks what the reader can see
            // underlined and not the word they are still typing.
            let flagged = row.spell.as_ref().map(|s| s.flagged()).unwrap_or_default();
            let call = LaneCall {
                app_ctx: &self.inputs.app_ctx,
                ids: &self.inputs.ids,
                surface: self.inputs.surface,
                doc: &row.doc,
                item_id: row.item,
                // The host has always known which field it is mapping -- it is
                // how the editor handle above was found. It just never said.
                kind: self.inputs.kind,
                comment_anchors: &anchors,
                misspellings: &flagged,
                locate: &locate,
            };
            #[cfg(feature = "debug-traces")]
            let t_marks = lane_debug().then(std::time::Instant::now);
            marks.extend(resolve::marks(
                store,
                colors,
                self.inputs.surface,
                |spec, color, group| call.run(spec, color, group),
            ));
            #[cfg(feature = "debug-traces")]
            if let Some(t) = t_marks {
                marks_us += t.elapsed().as_micros();
            }
            #[cfg(feature = "debug-traces")]
            let t_units = lane_debug().then(std::time::Instant::now);
            if texture_on {
                // Remapped, not re-walked. The cache holds each paragraph in the
                // row's own `0.0..=1.0`, and `place` is linear, so applying the
                // extent afterwards gives exactly what locating against it would
                // have -- for two multiplications per paragraph instead of a
                // document walk and a layout query.
                units.extend(
                    self.row_units(row, &handle)
                        .iter()
                        .map(|p| texture::Paragraph {
                            owner: p.owner,
                            span: LaneSpan::new(
                                extent.place(p.span.start),
                                extent.place(p.span.end),
                            ),
                            stats: p.stats,
                        }),
                );
            }
            #[cfg(feature = "debug-traces")]
            if let Some(t) = t_units {
                units_us += t.elapsed().as_micros();
            }
        }

        // Scaled **once, across every row**. A bar's length is a fraction of the
        // longest paragraph, and in a Full Book "longest" has to mean the longest in
        // the book: normalising per scene would draw a two-paragraph note's bars the
        // same length as a chapter's, and the column would stop meaning anything
        // down the page.
        #[cfg(feature = "debug-traces")]
        let units_len = units.len();
        let bars = if texture_on {
            texture::bars_from(units, bounds.height, &self.texture_scale)
        } else {
            Vec::new()
        };

        #[cfg(feature = "debug-traces")]
        if lane_debug() {
            let with_handle = rows
                .iter()
                .filter(|MappedRow { row, .. }| self.handle_for(row.item).is_some())
                .count();
            eprintln!(
                "LANE guard=miss us={} marks_us={marks_us} units_us={units_us} rows={} handles={} placed={} max_scroll={:.1} \
                 units={} bars={} scale={}",
                started.map_or(0, |t| t.elapsed().as_micros()),
                rows.len(),
                with_handle,
                self.inputs.rows.extents().placed(),
                self.max_scroll.get(),
                units_len,
                bars.len(),
                self.texture_scale.get(),
            );
        }

        // Guarded again on the way out. A recompute that lands on the same marks —
        // a keystroke inside a paragraph that moved nothing — must not dirty the
        // lane, or every character typed repaints the strip.
        let out = output_fingerprint(&marks, &bars);
        if out == self.last_output.get() {
            return;
        }
        self.last_output.set(out);
        self.marks.set(marks);
        if texture_on {
            self.bars.set(bars);
        }
    }

    /// The rows to map this pass, each with where it sits on the lane.
    ///
    /// **A row's slice is its share of the manuscript's characters, not its share of
    /// the scroll area's pixels**, and that is the single decision this whole
    /// module exists to get right.
    ///
    /// Mapping pixels is the obvious implementation and it cannot be made to work.
    /// A row's pixel top is the sum of the heights of every row above it, and the
    /// scroll content's height is the sum of all of them; in a stream, the rows a
    /// writer has not looked at yet report *estimated* heights, so both of those
    /// sums keep being revised as they read. Measured on a real Book, `total` fell
    /// from 358 774 to 190 534 in the first seconds after opening and was still
    /// drifting by 1 293 px between consecutive frames. Every mark on the strip is
    /// placed as a fraction of that number, so every mark moved — including in
    /// chapters far from anything that had changed, which is what made this so hard
    /// to read from the screen. Estimating harder does not fix it: an estimate is
    /// revised by definition, and the map is a fixed thing the viewport moves over.
    ///
    /// Characters are exact, known without laying anything out, and they do not
    /// move. They are not free -- see [`weight_of`](Self::weight_of), which is why
    /// they are counted once per revision rather than once per frame. They are also the more honest
    /// quantity: the lane maps the manuscript, and a scene's share of a book is how
    /// much of the book it is, not how tall it happened to render.
    ///
    /// Within a row the conversion still goes through the editor's own geometry —
    /// see [`locate`], whose reasoning against character fractions
    /// applies *inside* a document, where a heading or a scene break takes height
    /// without taking characters. Across whole scenes of prose that distortion
    /// averages out, and stability is worth incomparably more than it.
    fn resolve(&self, origin: f32) -> Vec<MappedRow> {
        // Ordering still comes from the placed tops, and that is sound where the
        // heights are not: a row laid out from a wrong estimate is still laid out
        // *below* the one before it, so document order survives every revision.
        let rows = self.inputs.rows.placed_rows();
        let extents = self.inputs.rows.extents();
        let scroll = self.scroll.get();
        let weights: Vec<f32> = rows.iter().map(|r| self.weight_of(r)).collect();
        let total: f32 = weights.iter().sum();
        let mut placed = Vec::with_capacity(rows.len());
        let mut cursor = 0.0;
        for (row, weight) in rows.into_iter().zip(weights) {
            // The cursor advances whether or not the row is kept, so a row that
            // cannot be sliced leaves a *gap* rather than shifting everything below
            // it up onto someone else's ground.
            if let Some(extent) = LaneExtent::slice(cursor, weight, total) {
                let pixels = extents
                    .placement(row.item)
                    .map(|(top, height)| (top - origin, height))
                    .unwrap_or((0.0, 0.0));
                let text = self.text_extent(&row, extent, pixels, origin, scroll);
                placed.push(MappedRow {
                    row,
                    extent,
                    text,
                    pixels,
                });
            }
            cursor += weight;
        }
        // A row the writer has closed stops being remembered, so a long session
        // does not accumulate state for scenes that are gone. **Both** caches: the
        // paragraph lists are much the larger of the two — one `Vec<Paragraph>` per
        // scene ever scrolled past, against one `f32` — and only the weights were
        // ever swept, so a Full Book read end to end kept every scene's measured
        // paragraphs alive for the life of the tab. `watched` is pruned on the same
        // rule in `watch_carets`; this is the third and last of them.
        let live: HashSet<EntityId> = placed.iter().map(|m| m.row.item).collect();
        self.weights
            .borrow_mut()
            .retain(|item, _| live.contains(item));
        self.row_units
            .borrow_mut()
            .retain(|item, _| live.contains(item));
        placed
    }

    /// Narrow a row's slice to the part of it the prose actually occupies.
    ///
    /// The composition is affine, which is why this is a change to the *extent* and
    /// not to [`locate`]. A mark at fraction `y` of the text lands at
    ///
    /// ```text
    /// extent.place((text_top + y * text_height) / row_height)
    /// ```
    ///
    /// and that is `place` against an extent whose offset has moved by
    /// `text_top / row_height` of the slice and whose scale has shrunk by
    /// `text_height / row_height`. So every cached local fraction stays valid and
    /// nothing has to be measured again.
    ///
    /// Falls back to the whole slice when the row has not been laid out or the
    /// editor has no text geometry yet. That is the old behaviour, and it is the
    /// right fallback: an unknown gap is better left closed than guessed at. It is
    /// also never seen: on a frame with no text geometry [`locate::locate_span`]
    /// answers `None` for every paragraph too, so the row contributes no bars and
    /// no marks rather than badly placed ones.
    ///
    /// ⚠ **`text_top` is the top of the editor's *content box*, not of its first
    /// line.** The two differ by the first block's own top spacing, and taking the
    /// first line's window rect for the content origin counted that spacing twice —
    /// once here, and again in the paragraph's local fraction, which
    /// [`locate::locate_span`] measures from the content origin and which therefore
    /// already includes it. With `Settings ▸ Editor ▸ Typography ▸ Paragraph
    /// spacing before` at its default of zero the two are the same number and
    /// nothing showed; at 12 px every bar and every mark on the strip sat
    /// `12 / row_height` too low, and past about 32 px the clamp in [`narrow`]
    /// started biting, which made the error a function of the page's total height —
    /// so the gap above the first paragraph then moved as the writer typed.
    fn text_extent(
        &self,
        row: &LaneRow,
        extent: LaneExtent,
        pixels: (f32, f32),
        origin: f32,
        scroll: f32,
    ) -> LaneExtent {
        let (row_top, row_height) = pixels;
        let Some(handle) = self.handle_for(row.item) else {
            return extent;
        };
        let (Some(text_height), Some(first), Some(first_local)) = (
            handle.content_height(),
            handle.range_rect(0, 0),
            handle.range_content_rect(0, 0),
        ) else {
            return extent;
        };
        if row_height <= 0.0 || text_height <= 0.0 {
            return extent;
        }
        // `range_rect` is window space and the row's top is content space, so the
        // scroll offset and the viewport's own origin are what carry one into the
        // other. `RowExtent` reports `window_y + scroll`, which is why this is the
        // exact inverse of what it did.
        let row_window_top = row_top + origin - scroll;
        let text_top = (content_origin(first.y, first_local.y) - row_window_top).max(0.0);
        let out = narrow(extent, row_height, text_top, text_height);
        #[cfg(feature = "debug-traces")]
        if lane_debug() {
            eprintln!(
                "TEXT item={} row_top={row_top:.1} row_h={row_height:.1} first_y={:.1} \
                 first_local_y={:.1} row_win_top={row_window_top:.1} text_top={text_top:.1} \
                 text_h={text_height:.1} -> ({:.4},{:.4}) from ({:.4},{:.4})",
                row.item,
                first.y,
                first_local.y,
                out.offset,
                out.scale,
                extent.offset,
                extent.scale,
            );
        }
        out
    }

    /// One row's measured paragraphs, in **its own** `0.0..=1.0`, remembered until
    /// either its text or its layout changes.
    ///
    /// This is where the lane's time went. Measured on a Book of 33 scenes and 2264
    /// paragraphs, a full recompute cost 189 ms, of which the marks were 2.6 ms and
    /// this walk was **185 ms** -- 98% of it. A keystroke changes one scene, and the
    /// other 32 were being re-walked and re-queried to produce the identical answer.
    ///
    /// The key is everything that can invalidate it (see [`UnitsKey`]).
    /// `content_revision` covers the text; the layout's height **and width** cover a
    /// row that reflows at a new width, which moves every paragraph inside it without
    /// changing a character. Keying on the revision alone would have left the bars
    /// wrong after a window resize, which is the sort of staleness that looks like a
    /// rendering bug for weeks.
    ///
    /// The height alone was once the proxy for the width, and one case slipped through
    /// it: a reflow where one paragraph gains a line and another loses one, leaving the
    /// row's total height bit-identical, and its bars where the old lines had put them
    /// until the next edit to that scene. It was rare while only a window resize could
    /// do it. A stream that sets each row in by its level made it routine (a new
    /// setting, a part added above, a filter that changes the deepest level shown all
    /// re-wrap rows without touching their text), so the key carries the width the
    /// lines were actually broken at, which the editor now reports.
    ///
    /// Deliberately **not** keyed on the extent. Local coordinates do not depend on
    /// it, which is the whole reason they are stored that way: typing one character
    /// changes the total character count and so nudges every row's extent, and a
    /// cache keyed on that would miss on all 33 rows for every keystroke and buy
    /// nothing at all.
    fn row_units(
        &self,
        row: &LaneRow,
        handle: &teksilo::widgets::rich_text::EditorHandle,
    ) -> Rc<Vec<texture::Paragraph>> {
        let key = UnitsKey::of(row.doc.content_revision(), handle);
        if let Some((seen, cached)) = self.row_units.borrow().get(&row.item)
            && *seen == key
        {
            return cached.clone();
        }
        let span_of =
            |start: usize, end: usize| locate::locate_span(handle, LaneExtent::WHOLE, start, end);
        let measured = Rc::new(texture::units(row.item, &row.doc, row.markers, &span_of));
        self.row_units
            .borrow_mut()
            .insert(row.item, (key, measured.clone()));
        measured
    }

    /// One row's weight, remembered until its text changes.
    ///
    /// **Not** a micro-optimisation. `TextDocument::character_count` reads a field
    /// that is genuinely cached, but the only route to it runs
    /// `get_document_stats`, which opens a transaction, fetches every block, and
    /// materialises each one's text to whitespace-split a word count nobody here
    /// asked for. text-document's own `streaming.rs` records this cost against
    /// itself. Calling it per row per pass -- and `recompute` runs on every dirty
    /// frame, before the fingerprint guard -- is a full scan of the whole book on
    /// every keystroke and every scroll tick. That is exactly the cost this
    /// module's guards exist to avoid, and it was introduced here by a commit whose
    /// own doc comment called the count free. It is not free; it is cheap **once
    /// per revision**, which is what this makes it.
    ///
    /// `content_revision` is a plain field read, so the key costs nothing.
    fn weight_of(&self, row: &LaneRow) -> f32 {
        let revision = row.doc.content_revision();
        if let Some((seen, weight)) = self.weights.borrow().get(&row.item).copied()
            && seen == revision
        {
            return weight;
        }
        let weight = row_weight(&row.doc);
        self.weights
            .borrow_mut()
            .insert(row.item, (revision, weight));
        weight
    }

    /// Where the viewport sits **on the map**, and the mapping a jump needs.
    ///
    /// Both ends are converted separately rather than the top plus a ratio: a
    /// viewport spanning a densely-written scene and a sparse one covers different
    /// amounts of the map at each end, and a single ratio cannot say that.
    ///
    /// A span of `1.0` -- everything visible, or nothing mapped yet -- is what tells
    /// the widget not to draw a box at all.
    fn publish_viewport(&self, rows: &[MappedRow], height: f32) {
        let spans: Vec<RowSpan> = rows.iter().map(MappedRow::span).collect();
        let (top, span) = if spans.is_empty() {
            (0.0, 1.0)
        } else {
            let at = self.scroll.get();
            let top = map_fraction_at(&spans, at);
            (
                top,
                (map_fraction_at(&spans, at + height) - top).clamp(0.0, 1.0),
            )
        };
        #[cfg(feature = "debug-traces")]
        if lane_debug() {
            let at = self.scroll.get();
            let here = spans
                .iter()
                .position(|s| at >= s.pixels.0 && at < s.pixels.0 + s.pixels.1);
            eprintln!(
                "VIEW scroll={:.1} h={:.1} row_at_top={:?} top={:.5} span={:.5}",
                at, height, here, top, span,
            );
        }
        self.map.replace(spans);
        let _ = self.viewport_top.set_if_changed(top);
        let _ = self.viewport_span.set_if_changed(span);
    }

    /// Publish where the writer's caret is, as a fraction of the lane — and make
    /// sure the lane will be asked again when they move it.
    ///
    /// The row the writer is actually **in**: a stream has as many carets as it has
    /// editors, and only the focused one is theirs. `None` when the focus is
    /// anywhere else on the page, which is honest — the lane then shows no caret
    /// rule rather than the last place one happened to be.
    ///
    /// **The watch is the point.** `recompute` runs from `place_children`, so it
    /// only runs when something has asked for a layout -- and moving the caret asks
    /// for none: no document changes, no row reflows, no extent moves. The rule
    /// therefore sat where it was until the writer happened to scroll or type,
    /// which is exactly what was reported.
    fn publish_caret(&self, rows: &[MappedRow]) {
        self.watch_carets(rows);
        let at = rows.iter().find_map(|MappedRow { row, text, .. }| {
            let handle = self.handle_for(row.item)?;
            if !handle.focused_signal().get() {
                return None;
            }
            let offset = handle.cursor_position();
            let at = locate::locate_offset(&handle, *text, offset);
            #[cfg(feature = "debug-traces")]
            if lane_debug() {
                eprintln!(
                    "CARET item={} offset={offset} rect_y={:?} text_h={:?} \
                     extent=({:.5},{:.5}) -> at={at:?}",
                    row.item,
                    handle.offset_content_rect(offset).map(|r| r.y),
                    handle.content_height(),
                    text.offset,
                    text.scale,
                );
            }
            at
        });
        let _ = self.caret.set_if_changed(at);
    }

    /// Watch each row's editor for the two things that move the rule: the cursor,
    /// and which editor has the focus.
    ///
    /// Focus matters as much as position. Clicking from one scene into another can
    /// leave both carets exactly where they were, and only the focus says which of
    /// them the rule is now about.
    ///
    /// ⚠ **An observer here must not touch the editor it is watching.** It fires
    /// from inside the editor's own mutation, which is holding that editor's state
    /// `RefCell` mutably; every query the caret needs -- `focused_signal`,
    /// `cursor_position`, `offset_content_rect`, `content_height` -- borrows it
    /// again. Reading them here panicked the application with "RefCell already
    /// mutably borrowed" on the first arrow key.
    ///
    /// So the observer does the one thing that is safe from inside a mutation:
    /// it moves a counter. The counter is bound at `Relayout`, so the read happens
    /// in the next layout pass, from `recompute`, where nothing is part-way through
    /// changing.
    fn watch_carets(&self, rows: &[MappedRow]) {
        let live: HashSet<EntityId> = rows.iter().map(|m| m.row.item).collect();
        self.watched
            .borrow_mut()
            .retain(|item, _| live.contains(item));

        for MappedRow { row, .. } in rows {
            if self.watched.borrow().contains_key(&row.item) {
                continue;
            }
            let Some(handle) = self.handle_for(row.item) else {
                continue;
            };
            let pulse = self.caret_pulse.clone();
            let bump = move || {
                let n = pulse.get();
                pulse.set(n.wrapping_add(1));
            };
            let on_focus = {
                let bump = bump.clone();
                handle.focused_signal().observe(move |_| bump())
            };
            let on_move = handle.cursor_position_signal().observe(move |_| bump());
            self.watched
                .borrow_mut()
                .insert(row.item, vec![on_move, on_focus]);
        }
    }
}

impl Widget for LaneHost {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        // `try_settings`, not `settings`: the latter panics, and the widget tests
        // build these panes with no application around them — the same reason every
        // other door into a pane (`comments`, `footnotes`, `images`) is an `Option`.
        // No store means no preference to read, and a lane whose switches cannot be
        // consulted must not assume they are on.
        let Some(store) = ctx.try_settings().cloned() else {
            self.child = None;
            return Vec::new();
        };
        let store = &store;
        let self_id = ctx.self_id();
        let registry = ctx.binding_registry();

        // Every switch that decides whether this column exists is bound at
        // `Rebuild`, so flipping the View menu's toggle — or a provider's row on the
        // settings page — puts the lane on screen or takes it off, rather than
        // waiting for the tab to be rebuilt for some unrelated reason.
        let enabled = store.signal(
            crate::MARGIN_LANE_ENABLED_KEY,
            crate::MARGIN_LANE_ENABLED_DEFAULT,
        );
        let on_surface = store.signal(
            &crate::margin_lane_surface_key(self.inputs.surface),
            crate::margin_lane_surface_default(self.inputs.surface),
        );
        let texture = store.signal(
            crate::MARGIN_LANE_TEXTURE_KEY,
            crate::MARGIN_LANE_TEXTURE_DEFAULT,
        );
        enabled.bind_to(self_id, registry, BindingLevel::Rebuild);
        on_surface.bind_to(self_id, registry, BindingLevel::Rebuild);
        texture.bind_to(self_id, registry, BindingLevel::Rebuild);
        for spec in super::registered_for(self.inputs.surface) {
            store.signal(&spec.settings_key(), spec.default_on).bind_to(
                self_id,
                registry,
                BindingLevel::Rebuild,
            );
            // **A provider's own recompute trigger**, at `Relayout`: its marks are
            // resolved in this widget's layout pass, so a counter that dirties
            // nothing changes nothing. The community edition's four providers all
            // declare `Manual` and are covered by the fingerprint's own terms
            // (the query's generation, the comment model's, the spell session's,
            // the document revision) -- which is exactly how this went unnoticed:
            // a field every built-in opted out of, that nothing read.
            //
            // An extension's provider is backed by an extension's model, and had
            // no route at all. Binding a beat put a mark on the strip that
            // appeared at the writer's next keystroke, and looked like a lane
            // that had not noticed.
            if let super::LaneRefresh::OnSignal(signal) = &spec.refresh {
                signal.bind_to(self_id, registry, BindingLevel::Relayout);
            }
        }

        // **What makes the strip re-derive.** Three bindings above `RepaintOnly`, and
        // each covers a case the others miss.
        //
        // Getting this wrong is not a stale mark, it is a permanently empty lane:
        // the marks are resolved in this widget's own layout pass, and a widget
        // nothing dirties is never laid out again. On the first frame the editors
        // have no text geometry yet and every mark resolves to nothing, so a lane
        // that is never asked a second time shows nothing for the life of the tab.
        //
        // The scroll range moves whenever the mapped content's height does, which
        // includes the first frame the text is laid out at all.
        self.max_scroll
            .bind_to(self_id, registry, BindingLevel::Relayout);

        // …but not when an edit leaves the height alone, which is most edits and
        // exactly the ones that shift the offsets a mark is anchored to. The
        // document's own version counter is what carries those. Read through the
        // registry, which the editors have already written to by the time a sibling
        // lane builds.
        for row in self.inputs.rows.placed_rows() {
            if let Some(handle) = self.handle_for(row.item) {
                handle
                    .document_version()
                    .bind_to(self_id, registry, BindingLevel::Relayout);
            }
        }

        // **A stream's row extents, at `Relayout`.** The third, and it needs its
        // reason recorded separately.
        //
        // This used to say that a parent places its children before their own
        // subtrees are laid out, so the extents read here are last frame's. That is
        // not what `layout_widget_recursive` does: it fills a parent's placements,
        // then walks each child's *whole* subtree in order before moving to the
        // next sibling — and the lane is declared after the scroll area it maps, so
        // on any pass where the rows are placed at all, they are placed first and
        // this host reads what they reported this frame.
        //
        // The binding is still needed, and for a plainer reason: a row is not
        // placed on every pass. The `Repeater` builds a row when it is scrolled
        // into view, and `RowExtent`'s `Drop` forgets one that has been unbuilt —
        // both change the mapped set from *outside* this widget's own layout, and
        // neither dirties it. Without something to hear about that, a lane goes on
        // dividing the strip among the rows it last saw.
        //
        // It terminates because [`RowExtents::report`] is guarded: the extra pass
        // re-places the rows, they report what they already reported, the generation
        // does not move, and nothing asks for a third. The fixed point is the guard,
        // not the binding level, which is why removing the guard would turn this
        // into a live loop rather than merely a waste.
        self.inputs
            .rows
            .extents()
            .generation()
            .bind_to(self_id, registry, BindingLevel::Relayout);

        // **The caret's own wake-up.** Bound here rather than on each row's cursor
        // signal, for two reasons. It exists before any row does, so it works on
        // the first build, when `placed_rows` is still empty because layout has not
        // run; and it is a plain counter the watches can move from inside an
        // editor's mutation, where reading that editor would panic. See
        // [`LaneHost::watch_carets`].
        self.caret_pulse
            .bind_to(self_id, registry, BindingLevel::Relayout);

        // The signal, not `ctx.theme().colors` — see the field's own note for the
        // light-to-dark bug that made the difference.
        self.theme.replace(Some(ctx.theme_signal()));
        self.texture_on.set(texture.get());
        self.store.replace(Some(store.clone()));

        if !(enabled.get() && on_surface.get()) {
            self.child = None;
            return Vec::new();
        }

        let mut lane = MarginLane::new(
            self.marks.clone(),
            self.viewport_top.clone(),
            self.viewport_span.clone(),
        )
        .caret(self.caret.clone())
        .access_label(super::default_lane_label())
        .context_menu({
            // On the widget, not around it: `ShowContextMenu` is advertised on
            // the node that owns the factory, and the node a screen reader
            // lands on is the one the lane emits. A factory on a wrapper opens
            // for a pointer and is invisible to everyone else.
            //
            // Built at click time from the live registry rather than captured
            // at mount, so a provider registered after this surface was built
            // still appears in it.
            let surface = self.inputs.surface;
            move |_pos, ctx: &mut teksilo::core::widget::EventContext| {
                Some(Box::new(lane_menu(ctx.settings(), surface)) as Box<dyn Widget>)
            }
        })
        .on_jump({
            // Through the same mapping, in reverse. Multiplying the fraction by
            // `max_scroll` would land at that fraction of the *pixels*, which is a
            // different place in the book from the mark the writer clicked on --
            // by a whole chapter where the scenes are unevenly dense.
            //
            // The fraction is where the viewport's TOP should go, not where the
            // pointer was: the lane owns the box and has already decided what a
            // click or a drag of it means. All that is owed here is the mapping,
            // which is the one thing the lane cannot do.
            let scroll = self.scroll.clone();
            let max_scroll = self.max_scroll.clone();
            let map = self.map.clone();
            move |fraction| {
                let rows = map.borrow();
                let at = if rows.is_empty() {
                    // Nothing mapped yet: the proportional answer is the only one
                    // available, and it is what a uniform scroll area would give.
                    fraction * max_scroll.get()
                } else {
                    pixel_at_fraction(&rows, fraction)
                };
                scroll.set(at.clamp(0.0, max_scroll.get()));
            }
        });
        if self.texture_on.get() {
            // `texture` is the switch: it takes the column's default width with it.
            lane = lane.texture(self.bars.clone());
        }

        // A rebuild resolves against a fresh editor and a fresh set of switches, so
        // the guards must not remember the previous one's answers.
        self.last_inputs.set(0);
        self.last_output.set(0);

        let id = ctx.add(lane);
        self.child = Some(id);
        vec![id]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.child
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
            child.origin = bounds.origin();
            child.size = teksilo::canvas::Size::new(bounds.width, bounds.height);
        }
        self.recompute(bounds);
    }

    fn paint(&self, _bounds: Rect, _canvas: &mut teksilo::canvas::Canvas, _ctx: &PaintContext) {}
}

/// The live anchors, flattened to what a provider is allowed to see.
///
/// The **live** ones, not the comment rows': a row's stored `range_start` is only
/// rewritten when some editor's comment margin rebuilds, so a mark using it would
/// drift a paragraph at a time while the writer typed above it.
fn comment_anchors(
    binding: Option<&crate::comments::binding::CommentBinding>,
) -> Vec<CommentAnchor> {
    let Some(binding) = binding else {
        return Vec::new();
    };
    if !binding.view_model().is_visible() {
        return Vec::new();
    }
    let rows = binding
        .view_model()
        .model()
        .rows_for_content(binding.content_id());
    binding
        .live()
        .into_iter()
        .filter(|a| !a.resolved && a.end > a.start)
        .filter_map(|a| {
            // The same predicate the margin uses: an anchor the session still lists
            // but the model no longer backs mounts no card, and must mark nothing.
            let row = rows.iter().find(|r| r.id == a.comment_id)?;
            Some(CommentAnchor {
                id: a.comment_id,
                start: a.start,
                end: a.end,
                label: crate::comments::dock::comment_snippet(row),
            })
        })
        .collect()
}

/// Whether `TEKSILO_LANE_DEBUG` asked for a line per recompute, in a build with
/// the `debug-traces` feature. Cached: this is read from `place_children`, which
/// runs on every dirty frame.
///
/// Behind a feature as well as a variable, and the traces themselves are `#[cfg]`
/// out rather than merely switched off: a runtime `false` still leaves every
/// format string in the binary, which is measurable -- the literal was still
/// there when this was tried the other way. Off, none of this exists: not the
/// lookup, not the `Instant::now` on a path that runs every dirty frame, and not
/// the text.
#[cfg(feature = "debug-traces")]
fn lane_debug() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("TEKSILO_LANE_DEBUG").is_some())
}

fn output_fingerprint(marks: &[LaneMark], bars: &[LaneBar]) -> u64 {
    let mut h = Fnv::new();
    for m in marks {
        h.add(m.id);
        h.add(u64::from(m.group));
        h.add(m.span.start.to_bits() as u64);
        h.add(m.span.end.to_bits() as u64);
        h.add(m.column as u64);
        h.add(m.shape as u64);
        // **The colour too.** Everything else here answers "is this mark in the same
        // place"; a theme switch moves nothing and repaints everything, so without
        // this the recompute a theme change now triggers would resolve fresh colours
        // and then be turned away on its way out.
        for channel in [m.color.r(), m.color.g(), m.color.b(), m.color.a()] {
            h.add(channel.to_bits() as u64);
        }
    }
    for b in bars {
        h.add(b.span.start.to_bits() as u64);
        h.add(b.span.end.to_bits() as u64);
        h.add(b.extent.to_bits() as u64);
        h.add(b.filled.to_bits() as u64);
    }
    h.finish()
}

/// FNV-1a over `u64`s. Named and stable, rather than `DefaultHasher`, whose output
/// std explicitly does not promise across releases — and a fingerprint that changed
/// meaning between builds would silently stop guarding.
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
    fn add(&mut self, v: u64) {
        for byte in v.to_le_bytes() {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn finish(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {

    /// **A writing page is not only its manuscript.** A Scene carries an epigraph
    /// and a synopsis above the prose; both scroll with it and both are inside the
    /// row. The marks belong to the text, so the strip has to open a gap for them.
    ///
    /// The numbers are a page 1000px tall whose prose starts 200px down and runs
    /// 800px: the marks may occupy the bottom four fifths of the slice and not one
    /// pixel above it.
    #[test]
    fn furniture_above_the_prose_leaves_a_gap_on_the_strip() {
        let text = narrow(LaneExtent::WHOLE, 1000.0, 200.0, 800.0);
        assert!((text.offset - 0.2).abs() < 1e-5, "offset {}", text.offset);
        assert!((text.scale - 0.8).abs() < 1e-5, "scale {}", text.scale);
        // The first paragraph of the prose, which used to draw at the very top.
        assert!((text.place(0.0) - 0.2).abs() < 1e-5);
        assert!((text.place(1.0) - 1.0).abs() < 1e-5);
    }

    /// The narrowing composes with the row's own slice, which is what lets a stream
    /// row keep its heading out of its neighbour's ground.
    #[test]
    fn the_gap_is_taken_out_of_the_rows_own_slice() {
        let row = LaneExtent {
            offset: 0.5,
            scale: 0.25,
        };
        let text = narrow(row, 400.0, 100.0, 300.0);
        assert!(
            (text.offset - 0.5625).abs() < 1e-5,
            "offset {}",
            text.offset
        );
        assert!((text.scale - 0.1875).abs() < 1e-5, "scale {}", text.scale);
        assert!(
            text.offset >= row.offset && text.offset + text.scale <= row.offset + row.scale + 1e-6,
            "the text stayed inside its row"
        );
    }

    /// A row whose text is reported taller than the row itself has not settled.
    /// Claiming more of the strip than the row owns would put its marks over its
    /// neighbour's, so the narrowing clamps instead.
    #[test]
    fn an_unsettled_row_cannot_claim_more_than_it_owns() {
        let row = LaneExtent {
            offset: 0.25,
            scale: 0.5,
        };
        let text = narrow(row, 100.0, 80.0, 900.0);
        assert!(text.scale <= row.scale + 1e-6);
        assert!(text.offset >= row.offset - 1e-6);
        assert!(text.offset + text.scale <= row.offset + row.scale + 1e-6);
    }

    use super::*;

    /// The two spaces, as a lane sees them: three rows of equal *content* whose
    /// rendered heights are wildly unequal, which is what a book of one dense scene
    /// between two airy ones looks like.
    fn uneven() -> Vec<RowSpan> {
        vec![
            RowSpan {
                pixels: (0.0, 600.0),
                extent: LaneExtent {
                    offset: 0.0,
                    scale: 1.0 / 3.0,
                },
            },
            RowSpan {
                pixels: (600.0, 200.0),
                extent: LaneExtent {
                    offset: 1.0 / 3.0,
                    scale: 1.0 / 3.0,
                },
            },
            RowSpan {
                pixels: (800.0, 600.0),
                extent: LaneExtent {
                    offset: 2.0 / 3.0,
                    scale: 1.0 / 3.0,
                },
            },
        ]
    }

    /// **A pixel position maps through the row it is in, not through the total.**
    ///
    /// The naive conversion — `at / content_height` — is what the viewport box used
    /// to do, and on this shape it is wrong by a sixth of the whole strip. Halfway
    /// down the *pixels* (700 of 1400) is the middle row, which is halfway through
    /// the *book*; the naive answer agrees here by luck. A quarter of the way down
    /// the pixels (350) is inside the first row, only 58% of the way through it, so
    /// it is 19% of the book — not 25%.
    #[test]
    fn a_pixel_position_maps_through_its_own_row() {
        let rows = uneven();
        assert!((map_fraction_at(&rows, 700.0) - 0.5).abs() < 1e-5);

        let quarter = map_fraction_at(&rows, 350.0);
        assert!(
            (quarter - 350.0 / 600.0 / 3.0).abs() < 1e-5,
            "inside the first row, at its own local fraction: {quarter}"
        );
        assert!(
            (quarter - 0.25).abs() > 0.05,
            "and that is materially not the naive pixel fraction"
        );
    }

    /// Above the first row and below the last, the ends clamp. There is no content
    /// out there to be a fraction of, and extrapolating would put a viewport box
    /// off the end of the strip.
    #[test]
    fn positions_outside_the_rows_clamp_to_the_ends() {
        let rows = uneven();
        assert!((map_fraction_at(&rows, -500.0) - 0.0).abs() < 1e-6);
        assert!((map_fraction_at(&rows, 0.0) - 0.0).abs() < 1e-6);
        assert!((map_fraction_at(&rows, 99_999.0) - 1.0).abs() < 1e-6);
        assert_eq!(
            map_fraction_at(&[], 42.0),
            0.0,
            "nothing mapped, no opinion"
        );
    }

    /// **A click on the lane lands where the writer aimed.** The inverse has to
    /// agree with the forward conversion, or jumping to a mark scrolls to somewhere
    /// near it and the writer has to hunt.
    #[test]
    fn a_jump_is_the_inverse_of_the_viewport_mapping() {
        let rows = uneven();
        for at in [0.0, 120.0, 599.0, 600.0, 700.0, 800.0, 1399.0] {
            let round_tripped = pixel_at_fraction(&rows, map_fraction_at(&rows, at));
            assert!(
                (round_tripped - at).abs() < 0.5,
                "{at}px mapped to the lane and back gave {round_tripped}px"
            );
        }
    }

    /// The jump clamps at both ends too, and says nothing when nothing is mapped.
    #[test]
    fn a_jump_outside_the_map_clamps() {
        let rows = uneven();
        assert!((pixel_at_fraction(&rows, -1.0) - 0.0).abs() < 1e-6);
        assert!((pixel_at_fraction(&rows, 2.0) - 1400.0).abs() < 1e-6);
        assert_eq!(pixel_at_fraction(&[], 0.5), 0.0);
    }

    /// **The map does not move when the pixels do**, which is the whole reason the
    /// row slices are made of characters. Every row's rendered height changes here —
    /// the first triples, the last halves, as estimates are replaced by real
    /// layouts — and not one mark may shift.
    #[test]
    fn revised_heights_move_the_viewport_and_not_the_map() {
        let before = uneven();
        let after: Vec<RowSpan> = vec![(0.0, 1800.0), (1800.0, 200.0), (2000.0, 300.0)]
            .into_iter()
            .zip(before.iter())
            .map(|(pixels, row)| RowSpan {
                pixels,
                extent: row.extent,
            })
            .collect();

        for (a, b) in before.iter().zip(&after) {
            assert_eq!(
                (a.extent.offset, a.extent.scale),
                (b.extent.offset, b.extent.scale),
                "a revised height changed a row's slice of the map"
            );
        }

        // The viewport box, by contrast, *must* move: the same scroll offset now
        // shows a different part of the book, and a box that stayed put would be
        // lying about what the writer can see.
        assert!(
            (map_fraction_at(&before, 700.0) - map_fraction_at(&after, 700.0)).abs() > 0.1,
            "the viewport box has to follow the pixels it is reporting on"
        );
    }

    /// A row with no prose still holds a hairline of the strip, so a comment on an
    /// empty scene has somewhere to land. Without the floor its weight is zero, its
    /// slice is `None`, and the mark vanishes.
    #[test]
    fn an_empty_row_still_has_somewhere_to_put_a_mark() {
        assert_eq!(row_weight_from_chars(0), 1.0);
        assert_eq!(row_weight_from_chars(4_000), 4_000.0);
    }

    // ── resolve(), through the real function ─────────────────────────────────
    //
    // Everything above tests the conversions `resolve` composes. These test
    // `resolve` itself, which is where the module's one claim actually lives, and
    // which nothing reached before: it is private, so the out-of-crate seam test
    // cannot call it, and the fixtures above build their `RowSpan`s by hand --
    // holding the extents constant *by construction*, which assumes exactly what
    // needs proving.

    /// The inputs a lane reads, over `rows` -- each `(item, prose, top, height)`.
    fn inputs_over(rows: &[(EntityId, &str, f32, f32)]) -> LaneInputs {
        let extents = crate::margin_lane::RowExtents::new();
        let mut docs: HashMap<EntityId, teksilo::text_document::TextDocument> = HashMap::new();
        for (item, prose, top, height) in rows {
            let doc = teksilo::text_document::TextDocument::new();
            doc.set_plain_text(prose).expect("set_plain_text");
            assert_eq!(
                doc.character_count(),
                prose.chars().count(),
                "the fixture must be settled before it is measured"
            );
            docs.insert(*item, doc);
            extents.report(*item, *top, *height);
        }
        let lookup = Rc::new(move |item: EntityId| {
            docs.get(&item).map(|doc| LaneRow {
                item,
                doc: doc.clone(),
                comments: None,
                spell: None,
                markers: DialogueMarkers::none(),
            })
        });
        LaneInputs {
            app_ctx: Rc::new(frontend::AppContext::new()),
            ids: crate::app_ids::AppIds::new(),
            surface: LaneSurface::Editor,
            kind: EditorKind::Prose,
            scope: crate::margin_lane::LaneScope::fresh(),
            // Detached: no editor is registered, so `handle_for_item` answers
            // `None` and `text_extent` returns the slice unnarrowed. That is the
            // pre-layout fallback, and it is what isolates `resolve`'s own
            // arithmetic from the editor geometry composed onto it.
            format: crate::format::FormatViewModel::detached(),
            rows: LaneRows::Placed {
                extents,
                row: lookup,
            },
        }
    }

    /// **The lane announces that it has a menu.**
    ///
    /// A factory reaches a pointer wherever it is attached, because the search
    /// walks up the parent chain. An assistive technology offers only what the
    /// node it is on advertises, and `ShowContextMenu` is advertised on the node
    /// that owns the factory. Attaching it to a wrapper around the lane -- which
    /// is what this did first -- left the announced node without it, so the menu
    /// worked for a mouse and did not exist for anyone else. The live tree said
    /// so plainly: the lane's node listed no actions at all.
    #[test]
    fn the_lane_advertises_its_menu_on_the_node_that_carries_its_name() {
        use teksilo::core::accesskit;
        let app_ctx = Rc::new(frontend::AppContext::new());
        let mut tree = crate::test_support::tree_with_settings(&app_ctx);
        let id = tree.add(lane_for(
            &ScrollArea::new(),
            inputs_over(&[(1, "prose", 0.0, 100.0)]),
        ));
        tree.layout(teksilo::canvas::SizeProposal::exact(40.0, 400.0));

        // The node an assistive technology lands on: the one with the lane's own
        // role and name, not the host that mounted it.
        let update = tree.sync_accessibility();
        let named = update
            .nodes
            .iter()
            .find(|(_, n)| n.role() == accesskit::Role::Group && n.label().is_some())
            .map(|(_, n)| n)
            .expect("the lane emits a named node");
        assert!(
            named.supports_action(accesskit::Action::ShowContextMenu),
            "the node carrying the lane's name must advertise its menu; \
             a factory on a wrapper is a menu only a mouse can find"
        );
        let _ = id;
    }

    /// **Right-clicking the lane opens its menu.**
    ///
    /// The wiring, which no amount of reading settles: the factory is attached to
    /// the host, the pointer lands on the `MarginLane` inside it, and whether the
    /// walk up finds the factory is a fact about the arena rather than about
    /// either file.
    #[test]
    fn right_clicking_the_lane_opens_its_menu() {
        let app_ctx = Rc::new(frontend::AppContext::new());
        let mut tree = crate::test_support::tree_with_settings(&app_ctx);
        let area = ScrollArea::new();
        let id = tree.add(lane_for(&area, inputs_over(&[(1, "prose", 0.0, 100.0)])));
        tree.layout(teksilo::canvas::SizeProposal::exact(40.0, 400.0));
        tree.render();

        assert!(
            tree.active_overlays().is_empty(),
            "nothing is open before the click"
        );
        let b = tree.bounds(id);
        tree.dispatch_event(teksilo::core::event::WidgetEvent::pointer_down(
            teksilo::canvas::Point::new(b.x + b.width / 2.0, b.y + b.height / 2.0),
            teksilo::core::event::PointerButton::Secondary,
            teksilo::core::event::Modifiers::NONE,
        ));
        assert_eq!(
            tree.active_overlays().len(),
            1,
            "a secondary press on the lane must open the lane's own menu"
        );

        // And it survives the release. A right-click is a press AND a release,
        // and the release lands on the lane -- which is outside the menu that
        // just opened over it. A menu dismissed by the second half of the click
        // that opened it never appears at all.
        tree.dispatch_event(teksilo::core::event::WidgetEvent::pointer_up(
            teksilo::canvas::Point::new(b.x + b.width / 2.0, b.y + b.height / 2.0),
            teksilo::core::event::PointerButton::Secondary,
            teksilo::core::event::Modifiers::NONE,
        ));
        assert_eq!(
            tree.active_overlays().len(),
            1,
            "the release that completes the right-click must not dismiss the menu"
        );
    }

    /// A lane over `rows`, each `(item, prose, top, height)`.
    ///
    /// The pixel tops and heights are supplied independently of the prose, because
    /// the whole point is that they are independent: a row's slice of the map comes
    /// from its characters and its placement comes from layout, and a test that fed
    /// one from the other could not tell the two apart.
    fn host_over(rows: &[(EntityId, &str, f32, f32)]) -> LaneHost {
        let extents = crate::margin_lane::RowExtents::new();
        let mut docs: HashMap<EntityId, teksilo::text_document::TextDocument> = HashMap::new();
        for (item, prose, top, height) in rows {
            let doc = teksilo::text_document::TextDocument::new();
            // `set_plain_text`, not `set_djot`: the latter is a *long operation*
            // whose import lands later, so `character_count` right after it is
            // whatever happened to have finished. Under a light test filter all
            // three documents made it; under the full suite one did not, and the
            // slices came out as if that scene were empty. The weight is a
            // character count, so plain text is the honest input anyway.
            doc.set_plain_text(prose).expect("set_plain_text");
            assert_eq!(
                doc.character_count(),
                prose.chars().count(),
                "the fixture must be settled before it is measured"
            );
            docs.insert(*item, doc);
            extents.report(*item, *top, *height);
        }
        let lookup = Rc::new(move |item: EntityId| {
            docs.get(&item).map(|doc| LaneRow {
                item,
                doc: doc.clone(),
                comments: None,
                spell: None,
                markers: DialogueMarkers::none(),
            })
        });
        LaneHost {
            scroll: Signal::new(0.0),
            max_scroll: Signal::new(1000.0),
            viewport_top: Signal::new(0.0),
            viewport_span: Signal::new(1.0),
            map: Rc::new(RefCell::new(Vec::new())),
            weights: RefCell::new(HashMap::new()),
            row_units: RefCell::new(HashMap::new()),
            caret_pulse: Signal::new(0),
            watched: RefCell::new(HashMap::new()),
            child: None,
            marks: Signal::new(Vec::new()),
            bars: Signal::new(Vec::new()),
            caret: Signal::new(None),
            texture_on: Cell::new(false),
            store: RefCell::new(None),
            theme: RefCell::new(None),
            inputs: LaneInputs {
                app_ctx: Rc::new(frontend::AppContext::new()),
                ids: crate::app_ids::AppIds::new(),
                surface: LaneSurface::Editor,
                kind: EditorKind::Prose,
                scope: crate::margin_lane::LaneScope::fresh(),
                // Detached: no editor is registered, so `handle_for_item` answers
                // `None` and `text_extent` returns the slice unnarrowed. That is
                // the pre-layout fallback, and it is what isolates `resolve`'s own
                // arithmetic from the editor geometry composed onto it.
                format: crate::format::FormatViewModel::detached(),
                rows: LaneRows::Placed {
                    extents: extents.clone(),
                    row: lookup,
                },
            },
            last_inputs: Cell::new(0),
            last_output: Cell::new(0),
            texture_scale: Cell::new(0),
        }
    }

    /// **The text's origin is not its first line.** The two differ by the first
    /// block's own top spacing (`Settings ▸ Editor ▸ Typography ▸ Paragraph spacing
    /// before`, a live 0–40 px slider), and `text_extent` used to take the first
    /// line's window rect for the origin — counting that spacing once there and
    /// again in the paragraph's own local fraction, which `locate_span` measures
    /// from the origin and which therefore already includes it.
    ///
    /// Every bar and every mark on the strip then sat `spacing / row_height` too
    /// low, and past about 32 px the clamp in `narrow` began to bite, which made the
    /// error a function of the page's total height — so the gap above the first
    /// paragraph moved as the writer typed.
    ///
    /// Asserted as an invariant rather than against a literal: the origin must hold
    /// still while the spacing changes, because the text begins where it begins.
    #[test]
    fn the_texts_origin_does_not_move_when_its_first_paragraph_gains_top_spacing() {
        use teksilo::canvas::SizeProposal;
        use teksilo::text_document::TextDocument;
        use teksilo::widgets::rich_text::RichTextEditor;

        const PROSE: &str = "A first paragraph long enough to wrap on a narrow column, \
so the geometry is not degenerate.\n\nAnd a second one.";

        let measure = |spacing: f32| {
            let doc = TextDocument::new();
            doc.set_plain_text(PROSE).expect("plain text");
            let editor = RichTextEditor::editor(doc);
            let handle = editor.handle();
            handle.set_typography_defaults(teksilo::text::EditorTypographyDefaults {
                font_family: None,
                line_height: 1.6,
                first_line_indent: 24.0,
                paragraph_spacing_before: spacing,
                paragraph_spacing_after: 0.0,
            });
            let mut tree = teksilo::core::widget_tree::WidgetTree::new();
            let _ = tree.add(editor);
            // Twice: the engine lays out in `paint`, so the first render is what
            // gives the second pass real geometry to report.
            for _ in 0..2 {
                tree.layout(SizeProposal::exact(320.0, 600.0));
                let _ = tree.render();
            }
            let first = handle.range_rect(0, 0).expect("laid out");
            let local = handle.range_content_rect(0, 0).expect("laid out");
            (content_origin(first.y, local.y), first.y)
        };

        let (origin_flush, line_flush) = measure(0.0);
        let (origin_spaced, line_spaced) = measure(12.0);

        assert!(
            (line_spaced - line_flush - 12.0).abs() < 0.5,
            "the fixture must actually move the first line: {line_flush} -> {line_spaced}"
        );
        assert!(
            (origin_spaced - origin_flush).abs() < 0.5,
            "the text still begins where it began, but the origin moved from \
             {origin_flush} to {origin_spaced} — that difference is the paragraph \
             spacing, and it is already inside every local fraction the texture uses"
        );
    }

    /// **A theme switch has to reach the marks, and two guards stood in its way.**
    ///
    /// `WidgetTree::set_theme` marks the tree dirty for relayout and repaint but
    /// does **not** rebuild, so a palette cloned in `build` was the previous theme's
    /// for the life of the tab — and light-to-dark left every mark in the light
    /// theme's colours, which is the one failure the host takes the colour back from
    /// providers to prevent. The recompute guard is the first half of the fix.
    #[test]
    fn the_recompute_guard_hears_a_theme_switch() {
        let host = host_over(&[(1, &prose(100), 0.0, 500.0)]);
        let theme = Signal::new(teksilo::presets::intui::light());
        host.theme.replace(Some(theme.clone()));

        let rows = host.resolve(0.0);
        let before = host.input_fingerprint(&rows, 500.0);
        assert_eq!(
            host.input_fingerprint(&rows, 500.0),
            before,
            "nothing moved, so the guard must still turn the pass away"
        );

        theme.set(teksilo::presets::intui::dark());
        assert_ne!(
            host.input_fingerprint(&rows, 500.0),
            before,
            "but a theme switch must get past it — the marks' colours are resolved here"
        );
    }

    /// The second half: a recompute that resolves fresh colours must also get *out*.
    /// Every other term of the publication fingerprint answers "is this mark in the
    /// same place", and a theme switch moves nothing.
    #[test]
    fn the_publication_guard_hears_a_recoloured_mark() {
        let mark = |color| LaneMark {
            id: 1,
            span: LaneSpan::at(0.5),
            column: crate::widgets::LaneColumn::Left,
            shape: crate::widgets::LaneShape::Dot,
            color,
            label: teksilo::prelude::lit!("mark"),
            group: 3,
        };
        let light = teksilo::presets::intui::light().colors.accent;
        let dark = teksilo::presets::intui::dark().colors.accent;
        assert_ne!(light, dark, "the fixture must actually change the colour");
        assert_ne!(
            output_fingerprint(&[mark(light)], &[]),
            output_fingerprint(&[mark(dark)], &[]),
            "a mark that changed only its colour must still be published"
        );
    }

    /// **Every per-row cache is swept on the same rule.** `weights` and `watched`
    /// always were; `row_units` never was, and it is much the larger of the three —
    /// one `Vec<Paragraph>` per scene ever scrolled past, against one `f32`. A Full
    /// Book read end to end kept every scene's measured paragraphs alive for the
    /// life of the tab.
    #[test]
    fn a_row_that_is_gone_stops_being_remembered() {
        let host = host_over(&[(1, &prose(100), 0.0, 500.0)]);
        host.row_units
            .borrow_mut()
            .insert(1, (UnitsKey::default(), Rc::new(Vec::new())));
        host.row_units
            .borrow_mut()
            .insert(404, (UnitsKey::default(), Rc::new(Vec::new())));

        let _ = host.resolve(0.0);

        let live: Vec<EntityId> = host.row_units.borrow().keys().copied().collect();
        assert_eq!(
            live,
            vec![1],
            "the scene that is still mapped keeps its paragraphs; the one that is \
             gone must not"
        );
    }

    /// An editor over `doc`, laid out and painted at `width`: the engine lays out in
    /// `paint`, so the first render is what gives the second pass real geometry.
    fn laid_out(
        doc: &teksilo::text_document::TextDocument,
    ) -> (
        teksilo::core::widget_tree::WidgetTree,
        teksilo::widgets::rich_text::EditorHandle,
    ) {
        let editor = teksilo::widgets::rich_text::RichTextEditor::editor(doc.clone());
        let handle = editor.handle();
        let mut tree = teksilo::core::widget_tree::WidgetTree::new();
        let _ = tree.add(editor);
        (tree, handle)
    }

    fn lay_out_at(tree: &mut teksilo::core::widget_tree::WidgetTree, width: f32) {
        for _ in 0..2 {
            tree.layout(teksilo::canvas::SizeProposal::exact(width, 200.0));
            let _ = tree.render();
        }
    }

    /// **A row re-wrapped at a new width is measured again, at the same height too.**
    ///
    /// The cache used to be keyed on the text and its laid-out height, the height
    /// standing in for the width. A reflow where one paragraph gains a line as another
    /// loses one keeps the height and moves the bars, and slipped past it. Once rare,
    /// routine since a stream sets each row in by its level.
    ///
    /// The fixture is the clean case of "same height, another width": one short line,
    /// which fits on one line at either width.
    #[test]
    fn a_row_laid_out_at_a_new_width_is_measured_again_even_at_the_same_height() {
        let host = host_over(&[(1, "Short.", 0.0, 40.0)]);
        let row = host
            .inputs
            .rows
            .placed_rows()
            .into_iter()
            .next()
            .expect("the fixture's row");
        let (mut tree, handle) = laid_out(&row.doc);

        lay_out_at(&mut tree, 320.0);
        let height = handle.content_height();
        let width = handle.layout_width();
        assert!(height.is_some() && width.is_some(), "fixture: laid out");
        let first = host.row_units(&row, &handle);
        assert!(
            Rc::ptr_eq(&first, &host.row_units(&row, &handle)),
            "nothing moved, so the cache answers"
        );

        lay_out_at(&mut tree, 300.0);
        assert_eq!(
            handle.content_height(),
            height,
            "fixture: one line either way, so the height did not move"
        );
        assert_ne!(handle.layout_width(), width, "fixture: the width did");
        let second = host.row_units(&row, &handle);
        assert!(
            !Rc::ptr_eq(&first, &second),
            "the paragraphs are measured again against the new layout"
        );
    }

    /// The recompute guard sees the same thing: a new width at an unchanged height is a
    /// different layout, and a row with no layout yet is different from both.
    #[test]
    fn the_recompute_guard_hears_a_new_width_at_the_same_height() {
        let doc = teksilo::text_document::TextDocument::new();
        doc.set_plain_text("Short.").expect("plain text");
        let (mut tree, handle) = laid_out(&doc);
        assert_eq!(
            layout_terms(Some(&handle)),
            [u64::MAX, u64::MAX],
            "not laid out yet"
        );
        lay_out_at(&mut tree, 320.0);
        let wide = layout_terms(Some(&handle));
        lay_out_at(&mut tree, 300.0);
        let narrow = layout_terms(Some(&handle));
        assert_eq!(wide[0], narrow[0], "fixture: the height did not move");
        assert_ne!(wide, narrow, "the width is a term of its own");
        assert_eq!(layout_terms(None), [u64::MAX, u64::MAX], "no editor at all");
    }

    /// `n` characters of prose, as one paragraph.
    fn prose(n: usize) -> String {
        "a".repeat(n)
    }

    /// **A row's slice is its share of the characters**, and emphatically not its
    /// share of the pixels.
    ///
    /// The heights here run the *opposite* way to the prose -- the shortest scene is
    /// laid out tallest -- so a mapping that had quietly gone back to pixels would
    /// give the answers in reverse and could not be mistaken for a rounding
    /// difference.
    #[test]
    fn a_rows_slice_is_its_share_of_the_characters() {
        let host = host_over(&[
            (1, &prose(100), 0.0, 900.0),
            (2, &prose(300), 900.0, 100.0),
            (3, &prose(100), 1000.0, 500.0),
        ]);
        let placed = host.resolve(0.0);
        assert_eq!(placed.len(), 3, "every row is mapped");

        let shares: Vec<(f32, f32)> = placed
            .iter()
            .map(|m| (m.extent.offset, m.extent.scale))
            .collect();
        let want = [(0.0, 0.2), (0.2, 0.6), (0.8, 0.2)];
        for (got, expect) in shares.iter().zip(want) {
            assert!(
                (got.0 - expect.0).abs() < 1e-4 && (got.1 - expect.1).abs() < 1e-4,
                "slices follow the characters: got {shares:?}, want {want:?}"
            );
        }

        // And the slices tile the strip with no gap and no overlap.
        let end = placed.last().unwrap().extent;
        assert!(
            (end.offset + end.scale - 1.0).abs() < 1e-4,
            "the last slice ends at the end of the map"
        );
    }

    /// **A picture takes room on the strip, because it takes room on the page.**
    ///
    /// An image is one `U+FFFC` in the document, so a scene of one line and a
    /// plate weighed twenty-two characters and was handed twenty-two characters'
    /// worth of the lane -- while taking most of a screen to scroll past. Its
    /// marks crowded into a sliver and, in a stream, the scenes around it were
    /// given the room it should have had.
    #[test]
    fn a_scene_that_is_mostly_picture_gets_room_on_the_strip() {
        let prose = teksilo::text_document::TextDocument::new();
        prose.set_djot("A line of prose here.").expect("set_djot");
        let plated = teksilo::text_document::TextDocument::new();
        plated
            // With its display size, which is how this application writes an
            // image reference -- and the whole of what the weight reads.
            .set_djot("A line of prose here.\n\n![a plate](plate.png){width=600 height=900}\n")
            .expect("set_djot");
        // `set_djot` is a long operation, so the fixture is settled before it is
        // measured -- the same trap the resolve fixtures record.
        for _ in 0..50 {
            if plated.block_count() > 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(plated.block_count() > 1, "the plate never arrived");

        let bare = row_weight(&prose);
        let with_plate = row_weight(&plated);
        assert!(
            with_plate > bare * 2.0,
            "the plate has to be worth more than the one character it occupies: \
             {bare} vs {with_plate}"
        );
    }

    /// And not unboundedly. A very tall plate -- a map, a family tree -- would
    /// otherwise take more of the lane than a chapter, and a strip that is mostly
    /// one picture has stopped mapping the book.
    #[test]
    fn a_very_tall_picture_is_still_bounded() {
        assert!(
            (image_chars(100, 100_000) - MAX_IMAGE_CHARS).abs() < 1.0,
            "a tower of an image is capped"
        );
        assert!(
            image_chars(1000, 100) < image_chars(100, 1000),
            "a wide plate is worth less than a tall one"
        );
        assert_eq!(image_chars(0, 500), 0.0, "a width of zero says nothing");
    }

    /// **The map does not move when the pixel heights are revised.**
    ///
    /// The claim the whole module exists to make, tested through `resolve` rather
    /// than around it. A stream reports estimated heights for rows nobody has looked
    /// at and revises them as the reader arrives -- measured on a real Book the
    /// content height fell from 358 774 px to 190 534 px in the first seconds. Every
    /// mark is placed as a fraction of the map, so if the map were pixels every mark
    /// in the book would move, including in chapters nothing had touched.
    ///
    /// So: resolve, revise every height by a different factor, resolve again, and
    /// the slices must be identical to the bit. The pixels must *not* be, or the
    /// test is passing because nothing happened.
    #[test]
    fn the_map_does_not_move_when_pixel_heights_are_revised() {
        let host = host_over(&[
            (1, &prose(200), 0.0, 400.0),
            (2, &prose(500), 400.0, 1000.0),
            (3, &prose(300), 1400.0, 600.0),
        ]);
        let before = host.resolve(0.0);
        let map_before: Vec<(f32, f32)> = before
            .iter()
            .map(|m| (m.extent.offset, m.extent.scale))
            .collect();
        let px_before: Vec<(f32, f32)> = before.iter().map(|m| m.pixels).collect();

        // What a stream does as the reader scrolls into it: every estimate replaced
        // by a real measurement, none of them by the same factor.
        let extents = host.inputs.rows.extents();
        extents.report(1, 0.0, 120.0);
        extents.report(2, 120.0, 2400.0);
        extents.report(3, 2520.0, 90.0);

        let after = host.resolve(0.0);
        let map_after: Vec<(f32, f32)> = after
            .iter()
            .map(|m| (m.extent.offset, m.extent.scale))
            .collect();
        let px_after: Vec<(f32, f32)> = after.iter().map(|m| m.pixels).collect();

        assert_eq!(
            map_before, map_after,
            "a revised height moved the map: the marks would have moved with it"
        );
        assert_ne!(
            px_before, px_after,
            "the heights did not actually change, so this proved nothing"
        );
    }

    /// **An empty scene keeps its hairline of the strip.**
    ///
    /// `row_weight_from_chars` floors at one character, and the floor is the rule
    /// rather than a guard against division by zero: a scene with no prose has no
    /// reading length and deserves none, but it can carry a comment, and a mark with
    /// nowhere to land is worse than a mark a pixel out of place.
    ///
    /// End to end, because the floor is applied in `weight_of` and only `resolve`
    /// turns it into a slice: without it `LaneExtent::slice` refuses a zero height
    /// and the row vanishes from the map entirely, taking its marks with it.
    #[test]
    fn an_empty_scene_still_holds_a_hairline_of_the_strip() {
        let host = host_over(&[
            (1, &prose(500), 0.0, 500.0),
            (2, "", 500.0, 30.0),
            (3, &prose(500), 530.0, 500.0),
        ]);
        let placed = host.resolve(0.0);

        assert_eq!(
            placed.len(),
            3,
            "the empty scene must still be mapped, or its comments have nowhere to go"
        );
        let empty = placed.iter().find(|m| m.row.item == 2).expect("row 2");
        assert!(
            empty.extent.scale > 0.0,
            "an empty scene's slice must be positive, got {}",
            empty.extent.scale
        );
        // A hairline, not a share: one character against a thousand.
        assert!(
            empty.extent.scale < 0.01,
            "and it must stay a hairline, got {}",
            empty.extent.scale
        );
        // The rows around it still tile the whole strip.
        let last = placed.last().unwrap().extent;
        assert!(
            (last.offset + last.scale - 1.0).abs() < 1e-4,
            "the map still ends at 1.0"
        );
        assert!(
            placed[0].extent.offset.abs() < 1e-6,
            "and still starts at 0.0"
        );
    }

    // ── the lane's own context menu ──────────────────────────────────────────

    /// A settings store of its own, on a temp file it does not share.
    fn temp_store() -> teksilo::settings::SettingsStore {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "skribisto_lane_menu_{}_{n}.toml",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        teksilo::settings::SettingsStore::open(path).expect("open temp settings store")
    }

    fn probe_spec() -> crate::margin_lane::LaneProviderSpec {
        crate::margin_lane::LaneProviderSpec {
            id: "menu-probe".to_string(),
            label: Rc::new(|| lit!("Probe")),
            hint: Rc::new(|| lit!("Probe")),
            column: crate::widgets::LaneColumn::Left,
            shape: crate::widgets::LaneShape::Dot,
            palette_slot: 1,
            surfaces: &[LaneSurface::Editor],
            default_on: true,
            refresh: crate::margin_lane::LaneRefresh::Manual,
            marks: Rc::new(|_| Vec::new()),
        }
    }

    /// **The menu writes the flag the settings page writes.**
    ///
    /// The one claim that makes offering these switches in two places safe, and
    /// the one that would fail in silence: a key fetched a second time that came
    /// back as a *fresh* signal would leave the menu ticking a box nothing reads,
    /// with the lane and the settings page both still on the old value and no
    /// error anywhere. Neither surface's own code shows it.
    ///
    /// So this flips it through the menu's handle and reads it back through the
    /// key, which is what the settings page's `Toggle` and the per-provider gate
    /// in `resolve` each do independently.
    #[test]
    fn the_menu_and_the_settings_page_hold_one_flag_between_them() {
        let store = temp_store();
        let _h = crate::margin_lane::register_lane_provider("test.menu.shared", probe_spec())
            .expect("register");
        let key = probe_spec().settings_key();

        let switches = lane_switches(&store, LaneSurface::Editor);
        let probe = switches
            .iter()
            .find(|s| s.label.resolve_now() == "Probe")
            .expect("the registered provider is offered");
        assert!(probe.flag.get(), "it starts on, as the spec says");

        probe.flag.set(false);

        assert!(
            !store.signal(&key, true).get(),
            "the menu's flag is a different signal from the one everything else reads"
        );
    }

    /// The menu offers this surface's providers, then the two switches that turn
    /// off what draws them -- the lane's own last, because activating it makes
    /// the thing that was right-clicked disappear and it must not sit on the way
    /// to a mark.
    #[test]
    fn the_menu_lists_this_surfaces_providers_then_the_two_switches() {
        let store = temp_store();
        let _h = crate::margin_lane::register_lane_provider("test.menu.order", probe_spec())
            .expect("register");

        let editor = lane_switches(&store, LaneSurface::Editor);
        assert_eq!(
            editor.len(),
            crate::margin_lane::registered_for(LaneSurface::Editor).len() + 2,
            "every provider on this surface, plus the texture and the lane itself"
        );

        // Identified by flipping rather than by label: what matters is which
        // switch it is, not what it is called.
        editor.last().expect("a switch").flag.set(false);
        assert!(
            !store
                .signal(
                    crate::MARGIN_LANE_ENABLED_KEY,
                    crate::MARGIN_LANE_ENABLED_DEFAULT,
                )
                .get(),
            "the last item must be the lane's own switch"
        );
        editor[editor.len() - 2].flag.set(false);
        assert!(
            !store
                .signal(
                    crate::MARGIN_LANE_TEXTURE_KEY,
                    crate::MARGIN_LANE_TEXTURE_DEFAULT,
                )
                .get(),
            "and the one before it the texture"
        );

        // A surface the provider does not list gets a shorter menu, rather than
        // one filtered when it is drawn.
        assert_eq!(
            lane_switches(&store, LaneSurface::SearchPreview).len(),
            crate::margin_lane::registered_for(LaneSurface::SearchPreview).len() + 2
        );
    }

    // ── a provider's own recompute trigger ───────────────────────────────────

    /// **A counter a provider named must reach the guard.**
    ///
    /// [`LaneRefresh`](crate::margin_lane::LaneRefresh) was declared, stored and
    /// printed, and read by nothing. Every provider this crate ships says
    /// `Manual` and is covered by the fingerprint's own terms -- the query's
    /// generation, the comment model's, the spell session's, the document
    /// revision -- so the field being dead cost the community edition nothing
    /// and showed up nowhere.
    ///
    /// It costs an extension everything. A provider backed by a model of its
    /// own has no other route: its data changes, no document does, and the
    /// guard reads the same fingerprint and returns. The marks appear on the
    /// writer's next keystroke, which looks like a lane that has not noticed
    /// rather than like a bug.
    #[test]
    fn a_provider_that_named_a_counter_moves_the_fingerprint_when_it_ticks() {
        let host = host_over(&[(1, &prose(200), 0.0, 200.0)]);
        let rows = host.resolve(0.0);

        let tick = Signal::new(7u64);
        let mut spec = probe_spec();
        spec.id = "refresh-probe".to_string();
        spec.refresh = crate::margin_lane::LaneRefresh::OnSignal(tick.clone());
        let _h = crate::margin_lane::register_lane_provider("test.refresh.signal", spec)
            .expect("register");

        let before = host.input_fingerprint(&rows, 400.0);
        assert_eq!(
            host.input_fingerprint(&rows, 400.0),
            before,
            "nothing moved, so the guard must still hold"
        );

        tick.set(8);
        assert_ne!(
            host.input_fingerprint(&rows, 400.0),
            before,
            "the provider's counter ticked and the guard did not notice: its \
             marks would appear at the writer's next keystroke"
        );
    }

    /// **The other half: a tick dirties the tree at all.**
    ///
    /// The fingerprint decides whether a pass that *runs* does any work. It is
    /// consulted from `place_children`, so on its own it settles nothing: a
    /// widget nothing dirties is never laid out again, and the guard is never
    /// reached to be asked. Binding the provider's counter at `Relayout` in
    /// `build` is what makes the pass happen, and the two commits together are
    /// the fix; either alone is silent, in the same way and with the same
    /// symptom.
    ///
    /// ⚠ The binding is taken from a snapshot of the registry at `build` time, so
    /// a provider registered **after** a lane was built is not bound to that
    /// lane. That is the seam's existing rule rather than a new hole -- `ext`
    /// requires every registration before `run()`, on the main thread -- and this
    /// test registers before building for exactly that reason.
    #[test]
    fn a_counter_ticking_is_enough_to_get_the_lane_laid_out_again() {
        let tick = Signal::new(1u64);
        let mut spec = probe_spec();
        spec.id = "relayout-probe".to_string();
        spec.refresh = crate::margin_lane::LaneRefresh::OnSignal(tick.clone());
        // Before the build, which is where the binding is taken.
        let _h = crate::margin_lane::register_lane_provider("test.refresh.relayout", spec)
            .expect("register");

        let app_ctx = Rc::new(frontend::AppContext::new());
        let mut tree = crate::test_support::tree_with_settings(&app_ctx);
        tree.add(lane_for(
            &ScrollArea::new(),
            inputs_over(&[(1, "prose", 0.0, 100.0)]),
        ));
        // Settle: `layout` is what walks a pending signal change into the arena
        // and closes the gate, so lay out until it stops re-opening. The
        // assertion below is then about the tick and not about the first frame.
        for _ in 0..6 {
            tree.layout(teksilo::canvas::SizeProposal::exact(40.0, 400.0));
        }
        assert!(
            !tree.needs_reconcile(),
            "the fixture must be settled before it is measured, or the tick \
             proves nothing"
        );

        tick.set(2);
        assert!(
            tree.needs_reconcile(),
            "the provider's counter ticked and nothing dirtied the lane; its \
             marks would wait for whatever the writer did next"
        );
    }

    /// And a provider that named no counter must not move it, or the guard is
    /// not a guard: every pass would resolve every mark again.
    #[test]
    fn a_manual_provider_does_not_move_the_fingerprint_on_its_own() {
        let host = host_over(&[(1, &prose(200), 0.0, 200.0)]);
        let rows = host.resolve(0.0);
        let mut spec = probe_spec();
        spec.id = "manual-probe".to_string();
        let _h = crate::margin_lane::register_lane_provider("test.refresh.manual", spec)
            .expect("register");

        let a = host.input_fingerprint(&rows, 400.0);
        let b = host.input_fingerprint(&rows, 400.0);
        assert_eq!(a, b, "a Manual provider contributes nothing that moves");
    }
}
