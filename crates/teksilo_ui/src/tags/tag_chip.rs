// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Tags as a row of coloured dots, for the surfaces where a full chip would be too loud.
//!
//! The Inspector shows tags as named [`Pill`](crate::widgets::Pill)s because that is where
//! you go to *edit* them. Everywhere else the job is **passive awareness** — noticing that a
//! scene is still a draft without having asked. A row of dots costs almost no width, and the
//! name arrives on hover, per dot.
//!
//! Attached to the stream row header, the corkboard card and the editor subtitle.
//! Deliberately **not** the binder tree: that is the densest, most-read surface in the app
//! and already carries an icon, a title and a subtitle.
//!
//! ## Hover is per dot, click is per row
//!
//! Each dot owns a composite tooltip (its name, and its description when it has one), so
//! hovering inspects *one* tag. Clicking anywhere on the row — including on a dot — opens the
//! picker, so acting applies to *all* of them.
//!
//! That split is why the dots carry **no tap handler of their own**. `ensure_gesture_arena`
//! only installs an arena for a node that registered a gesture handler, and a descendant
//! `on_tap` *captures the pointer on PointerDown* (`teksilo-core`'s own
//! `ancestor_drag_starts_through_descendant_tap_capture` pins this: "a click on the child
//! fires the descendant tap", "a click must not start the ancestor drag"). Give the dots
//! handlers and they would swallow the row's tap, leaving the popover reachable only through
//! the slivers between them. Handler-free, the press bubbles — through several levels, per
//! `ancestor_drag_starts_through_deeply_nested_tap_capture` — to the `Popover` trigger.
//!
//! Tooltips are unaffected either way: they hang off `PointerMove` hit-testing
//! (`tooltip_pointer_enter` on the raw target), not off the gesture arena.

use std::collections::HashMap;
use teksilo::core::BindingLevel;
use teksilo::core::accesskit::Role;
use teksilo::core::overlay::TooltipPlacement;

use teksilo::canvas::Point;
use teksilo::core::widget::WidgetPlacement;
use teksilo::prelude::*;
use teksilo::tokens::{BorderRole, CornerRadius};
use teksilo::widgets::{
    Center, HStack, IconWidget, MinSize, OverlayTrigger, PopoverWidget, RectWidget, TextWidget,
    ZStack,
};

use crate::models::TagRow;
use crate::tags::contrast;
use crate::tags::tag_pill_field::{SetTags, TagPicker};
use crate::tags::tag_tooltip::tag_tooltip_body;
use crate::widgets::attach_labelled_composite_tooltip;

/// Painted diameter of one dot.
///
/// Smaller than the 10 dp swatch the picker rows and tooltips use, because those sit beside
/// a name and these do not: three of them pack into a stream row's header without competing
/// with the title. Not so small that the discoverable ring around it stops reading.
const DOT: f32 = 8.0;

/// Clear space kept around a row that stays a Tab stop on an empty page, so its focus ring is
/// whole. The ring is drawn outside the control, and `tabs::shared::centered` holds the row in a
/// `MaxSize`, which clips to the row's own height: without this only the right edge showed.
const RING_ROOM: f32 = 4.0;

/// Hit area per dot. The dots tile the row at this pitch with no spacing between them, so
/// every pixel of the row belongs to some dot and there is nothing to "miss" — the whole row
/// is one target for the tap, subdivided only for hover.
///
/// 18 dp is below the 24 dp comfortable minimum on purpose: this is a *hover* subdivision on
/// a dense row, and the tap it sits inside is the full row, which is far larger.
const HIT: f32 = 18.0;

/// Gap between the fill and the discoverable ring, and the ring's own width.
const RING_GAP: f32 = 2.0;
const RING_WIDTH: f32 = 1.0;

/// Tags shown before the rest collapse into a "+N".
///
/// Per-surface because the widths differ by an order of magnitude: a corkboard card is a few
/// hundred dp, an editor subtitle spans the column.
pub const MAX_VISIBLE_STREAM: usize = 5;
pub const MAX_VISIBLE_CORKBOARD: usize = 4;
pub const MAX_VISIBLE_EDITOR: usize = 8;
/// The Overview's table cell is the tightest of the four surfaces — a fixed-width column
/// competing with five others in a pane that may be half a split window — so it shows the
/// fewest dots before collapsing to the overflow count.
pub const MAX_VISIBLE_OVERVIEW: usize = 3;

/// The dots themselves, from resolved rows — no view-model, no popover.
///
/// Split from [`TagDotsRow`] so the geometry and the accessibility tree can be tested without
/// an `AppContext`: this crate has no way to hand a `TagsViewModel` to a headless
/// `WidgetTree`, and everything worth pinning here (tiling, hit size, the ring, the overflow
/// cell, the row's label) is a pure function of the rows.
pub struct TagChipRow {
    tags: Vec<TagRow>,
    max_visible: usize,
    /// The colour of the "+N" overflow cell.
    caption: TextRole,
    root_child: Option<WidgetId>,
}

impl TagChipRow {
    pub fn new(tags: Vec<TagRow>, max_visible: usize) -> Self {
        Self {
            tags,
            max_visible: max_visible.max(1),
            caption: TextRole::Secondary,
            root_child: None,
        }
    }

    /// Set the "+N" overflow cell in the page's quieter line rather than the
    /// interface's secondary text, for a row written straight on the manuscript's
    /// page. See `shared::page`.
    pub fn on_page(mut self) -> Self {
        self.caption = crate::shared::page::PAGE_CAPTION;
        self
    }

    /// What a screen reader hears for the whole row. The dots are decoration; this is the
    /// one place the tag names exist as text.
    fn row_label(&self) -> String {
        self.tags
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// How many dots are drawn, and which tags the "+N" cell is hiding.
    ///
    /// Split out of `build` so the claim can be tested: the overflow cell names what it is
    /// hiding (the whole reason it carries a tooltip), and an off-by-one here would silently
    /// produce a "+2" that names three tags, or names the wrong two.
    fn split_at_cap(&self) -> (usize, Vec<String>) {
        let shown = self.tags.len().min(self.max_visible);
        let hidden = self.tags[shown..].iter().map(|t| t.name.clone()).collect();
        (shown, hidden)
    }
}

impl std::fmt::Debug for TagChipRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TagChipRow")
            .field("tags", &self.tags.len())
            .finish()
    }
}

impl Widget for TagChipRow {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        // Zero spacing: the hit cells must abut, or the gaps between them would be dead
        // zones for hover (the tap still works there, since it belongs to the row).
        let mut row = HStack::new().spacing(0.0);

        let (shown, rest) = self.split_at_cap();
        for tag in self.tags.iter().take(shown) {
            let cell = ctx.add(dot_cell(tag));
            // Per dot, so hovering one never shows another's. `tag_tooltip_body` omits the
            // description line when the tag has none, so a bare tag gets a one-line tip
            // rather than one with a hole in it.
            attach_labelled_composite_tooltip(
                ctx,
                cell,
                Box::new(tag_tooltip_body(tag)),
                lit!(tag.name.clone()),
                TooltipPlacement::Below,
            );
            row = row.child(cell);
        }

        let hidden = rest.len();
        if hidden > 0 {
            let label = tr!(tags_chip_more(n = hidden as i64));
            let cell = ctx.add(
                MinSize::new(HIT, HIT).child(
                    Center::new().child(
                        TextWidget::new(lit!(format!("+{hidden}")))
                            .style(TextStyleRole::Tiny)
                            .color(self.caption),
                    ),
                ),
            );
            // The overflow cell names what it is hiding, so the count is not a dead end.
            attach_labelled_composite_tooltip(
                ctx,
                cell,
                Box::new(
                    TextWidget::new(lit!(rest.join(", ")))
                        .style(TextStyleRole::Tiny)
                        .color(TextRole::TooltipText),
                ),
                label,
                TooltipPlacement::Below,
            );
            row = row.child(cell);
        }

        let id = ctx.add(row);
        self.root_child = Some(id);
        vec![id]
    }

    /// The row is the meaningful unit, not the dots: one node naming every tag. The dots
    /// themselves add no nodes — a screen reader walking eight anonymous graphics would be
    /// worse than one label that reads them out.
    ///
    /// A **`Label`, not a `Button`**, even though the row is clickable. The `Popover` wraps
    /// its trigger in an `OverlayTrigger`, which already contributes `Role::Button` with
    /// `has_popup` and the live `expanded` state — better button semantics than this widget
    /// could supply. Claiming `Role::Button` here too put two buttons at identical bounds,
    /// so the control was announced twice. This node's job is only to say *which tags*,
    /// inside the button the framework provides.
    fn accessibility(&self, builder: &mut teksilo::core::accessibility::AccessNodeBuilder) {
        builder.set_role(Role::Label);
        builder.set_name(self.row_label());
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root_child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }

    fn children(&self) -> Vec<WidgetId> {
        self.root_child.into_iter().collect()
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
            child.size = bounds.size();
        }
    }
}

/// One dot in its hit cell: the fill with its derived hairline, plus a concentric ring when
/// the tag is story-bible material.
fn dot_cell(tag: &TagRow) -> impl Widget {
    let fill = contrast::parse(&tag.color);
    // The hairline is derived from the fill rather than taken from a border token, because
    // no token clears SC 1.4.11's 3:1 against an arbitrary user-chosen colour — see
    // `contrast::outline_on`. Without it a near-white tag is an invisible dot.
    let core = RectWidget::new()
        .background(fill)
        .corner_radius(CornerRadius::uniform(9999.0))
        .border_color(contrast::outline_on(fill))
        .border_width(1.0);

    let dot: Box<dyn Widget> = if tag.discoverable {
        // A second, larger, concentric ring — a separate rect because one rect draws one
        // border, and the inner hairline must not be spent on this (it is doing the
        // accessibility work). Chrome-coloured, not the tag's colour: "this tag is in the
        // story bible" must read identically for every tag, or it is not a signal.
        Box::new(
            ZStack::new()
                .child(
                    RectWidget::new()
                        .corner_radius(CornerRadius::uniform(9999.0))
                        .border_color(BorderRole::Strong)
                        .border_width(RING_WIDTH),
                )
                .child(Center::new().child(MinSize::new(DOT, DOT).child(core))),
        )
    } else {
        Box::new(MinSize::new(DOT, DOT).child(core))
    };

    let painted = if tag.discoverable {
        DOT + 2.0 * (RING_GAP + RING_WIDTH)
    } else {
        DOT
    };

    MinSize::new(HIT, HIT).child(Center::new().child(FixedDot {
        size: painted,
        child: Some(dot),
        child_id: None,
    }))
}

/// The tag's own colour as a filled disc, for an **icon slot** — a menu row's icon
/// column, a filter chip's leading slot.
///
/// The writer picked these colours and reads their palette by them everywhere else in the
/// app: the binder's dots, the corkboard's, the editor's subtitle row. A surface that
/// named a tag without them would be the one place a tag is named and not recognised, and
/// both call sites are exactly where a writer is choosing between four tags at speed.
///
/// ⚠ **The host must be told to keep the colour** — `MenuItem::icon_keeps_color` /
/// `Button::icon_keeps_color`. Without it the host tints every icon to its own
/// foreground, which is right for a glyph that repeats the label and destroys one whose
/// colour *is* the label.
///
/// **No hairline**, unlike [`TagDotsRow`]'s dot, and the difference is what the dot is
/// doing. There it is alone and carries the whole identity, so a near-white tag has to be
/// outlined or it is an invisible mark; here the tag's name is right beside it and the
/// disc is recognition, not identification. An `IconWidget` fills one path in one colour
/// anyway, so a ring is not on offer without a second widget in a slot that takes an icon.
pub fn swatch(color: &str) -> IconWidget {
    // Inset by half a pixel so the disc does not graze the slot's edge at the sizes a
    // menu row and a chip actually draw at.
    const SWATCH: f32 = 10.0;
    let centre = teksilo::canvas::Point::new(SWATCH / 2.0, SWATCH / 2.0);
    let path = teksilo::canvas::Path::circle(centre, SWATCH / 2.0 - 0.5);
    IconWidget::from_path(path, SWATCH).color(crate::tags::contrast::parse(color))
}

/// Pins a dot to an exact square. `MinSize` only floors a size, so inside a row it would
/// stretch to the row height and paint an oval — the bug the settings pane's swatch already
/// hit once.
struct FixedDot {
    size: f32,
    child: Option<Box<dyn Widget>>,
    child_id: Option<WidgetId>,
}

impl std::fmt::Debug for FixedDot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FixedDot")
            .field("size", &self.size)
            .finish()
    }
}

impl Widget for FixedDot {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let id = match self.child.take() {
            Some(w) => ctx.add_boxed(w),
            None => return Vec::new(),
        };
        self.child_id = Some(id);
        vec![id]
    }

    fn layout_response(&self, _proposal: SizeProposal, _ctx: &LayoutContext) -> LayoutResponse {
        // Unconditionally the pinned square — never `proposal.resolve`, which
        // defers to any specified axis. `Center` used to measure with an
        // unspecified proposal (so `resolve` happened to fall back to the
        // square), but it now offers its bounds so adaptive children can cap
        // themselves — and under that bounded proposal `resolve` handed back
        // the whole 18×row-height cell: the exact bar this widget exists to
        // prevent.
        Size::new(self.size, self.size).into()
    }

    fn children(&self) -> Vec<WidgetId> {
        self.child_id.into_iter().collect()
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
            child.size = Size::new(self.size, self.size);
        }
    }
}

/// The mounted unit: resolves ids against the palette and puts the picker behind a tap.
///
/// Renders nothing at all when the item has no tags — an empty row would otherwise reserve
/// 18 dp of height on every untagged item in the binder, which is most of them, and offer a
/// popover with no visible affordance.
///
/// It reads `TagsViewModel` from `app_state` itself unless the caller hands it one
/// ([`TagDotsRow::with_palette`]), which every caller with a palette to hand should: see that
/// method for what `app_state` answers on a launch that starts at the Launcher.
///
/// ## What the keyboard meets on a row with no tags
///
/// An untagged row draws nothing, and something that draws nothing must not be a Tab stop: a
/// writer tabbing lands on a place they cannot see, and a screen reader announces a button
/// with no rectangle. So there are three behaviours, and the caller picks one:
///
/// * **Default**: the row is dormant while it has nothing to show, out of the Tab order and
///   out of what a screen reader reads. The Inspector's tag field is the way to a first tag.
///   This is the one for a list of rows, where one stop per untagged row is a long walk.
/// * [`reachable_when_empty`](TagDotsRow::reachable_when_empty): it stays a Tab stop and
///   draws its "+" as focus arrives. For one item's own page.
/// * [`offering_when_empty`](TagDotsRow::offering_when_empty): the "+" is always there.
pub struct TagDotsRow {
    value: Signal<Vec<u64>>,
    set: SetTags,
    max_visible: usize,
    offer_when_empty: bool,
    reachable_when_empty: bool,
    /// The palette to resolve ids against, when the caller has one to give.
    /// `None` falls back to `app_state` — see [`TagDotsRow::with_palette`].
    palette: Option<crate::tags::TagsViewModel>,
    /// Whether the row is written straight on the manuscript's page.
    on_page: bool,
    root_child: Option<WidgetId>,
}

impl TagDotsRow {
    pub fn new(value: Signal<Vec<u64>>, set: SetTags, max_visible: usize) -> Self {
        Self {
            value,
            set,
            max_visible,
            offer_when_empty: false,
            reachable_when_empty: false,
            palette: None,
            on_page: false,
            root_child: None,
        }
    }

    /// Resolve tag ids against **this** palette instead of the one in
    /// `app_state`.
    ///
    /// `app_state` is what is left for a call site with no palette to hand
    /// (today the corkboard card). It is wrong wherever the caller *does* have
    /// one, as the Overview, the stream row and the editor subtitle do.
    /// `app_state` resolves to whichever window's session
    /// registered one last, which on the ordinary launcher-first startup path
    /// is `startup.rs`'s throwaway `WorkSession` on a never-seeded `AppIds` —
    /// and it cannot be re-registered afterwards. Its `WorkTagsListModel` is
    /// scoped to a `work_id` of `None`, so every id resolves to nothing and
    /// every cell draws no dots however many tags the row carries. The tag
    /// *filter* row above the table carries the same note, for the same bug.
    pub fn with_palette(mut self, palette: crate::tags::TagsViewModel) -> Self {
        self.palette = Some(palette);
        self
    }

    /// Draw a muted placeholder — and so keep the picker reachable — on an item
    /// with **no tags yet**.
    ///
    /// Off by default, because on the three dense surfaces (binder stream,
    /// corkboard card, editor subtitle) most items are untagged and a
    /// permanent 18 dp affordance on each of them is chrome for a question
    /// nobody asked.
    ///
    /// The Overview's Tags column turns it on, because there the cell *is* the
    /// picker and there is no other route: an untagged row rendered nothing at
    /// all, so a first tag could never be added from the table — the one
    /// surface built for going through every row and filling things in.
    ///
    /// Same concession, for the same reason, as the Status column's faint
    /// dashed ring on an unset row (`statuses::picker::trigger_icon`): a
    /// target the writer cannot aim at is not a target, and the muted tint is
    /// what keeps a column of untagged rows still reading as empty.
    pub fn offering_when_empty(mut self) -> Self {
        self.offer_when_empty = true;
        self
    }

    /// Keep the picker a Tab stop on an item with **no tags yet**, drawing the
    /// placeholder only while focus is on it (or its picker is open).
    ///
    /// For an item's own page, the editor subtitle: nothing stands there for a
    /// sighted writer who is not asking, and a keyboard writer tabbing past the
    /// title finds a visible control they can open with Space, without a detour
    /// through the Inspector. The row grows by one hit cell while focused, which
    /// is the price of not reserving that height on every untagged page.
    pub fn reachable_when_empty(mut self) -> Self {
        self.reachable_when_empty = true;
        self
    }

    /// For a row written straight on the manuscript's page (a stream row, an item's own
    /// page): its "+N" overflow cell takes the page's quieter line, as
    /// [`TagChipRow::on_page`] says.
    pub fn on_page(mut self) -> Self {
        self.on_page = true;
        self
    }

    /// What this row keeps clear around the control: see [`RING_ROOM`].
    fn ring_room(&self) -> f32 {
        if self.reachable_when_empty {
            RING_ROOM
        } else {
            0.0
        }
    }
}

/// Whether a row with these assigned ids has anything to resolve against this palette.
///
/// Ids with no palette row do not count: that happens mid-delete, and [`ChipDots`] draws
/// nothing for them.
fn has_dots(assigned: &[u64], palette: &HashMap<u64, TagRow>) -> bool {
    assigned.iter().any(|id| palette.contains_key(id))
}

impl std::fmt::Debug for TagDotsRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TagDotsRow").finish()
    }
}

impl Widget for TagDotsRow {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let vm = match self.palette.clone() {
            Some(vm) => vm,
            None => {
                let Some(vm) = ctx.app_state::<crate::tags::TagsViewModel>().cloned() else {
                    // No work open: nothing to resolve ids against.
                    self.root_child = None;
                    return Vec::new();
                };
                vm
            }
        };

        // Whether the keyboard is on this row: focus on the trigger, or in the picker it
        // opened, which is an overlay and so no descendant of it. Either way the writer is
        // using a control that must be there to be used.
        let focused = ctx.signal(false);
        let open = ctx.signal(false);
        let in_use = focused.zip(&open).map(|(focused, open)| *focused || *open);

        // Deliberately binds NOTHING. This widget owns the `Popover`, and a rebuild here
        // replaces that popover with a fresh one — tearing down the open overlay on every tag
        // toggle. The reactive part lives one level down in [`ChipDots`], so the dots repaint
        // while the popover above them stays open.
        let chips = ChipDots {
            value: self.value.clone(),
            vm: vm.clone(),
            max_visible: self.max_visible,
            offer_when_empty: self.offer_when_empty,
            in_use: in_use.clone(),
            on_page: self.on_page,
            root_child: None,
        };
        let palette = vm.lookup_signal();
        let picker = TagPicker::new(self.value.clone(), self.set.clone(), vm);
        // The dot row itself is the trigger, so it goes through `OverlayTrigger`
        // — the framework's adapter for a popover trigger that is not a button.
        // (It was the standalone `Popover` widget, which existed only to accept
        // a non-button trigger and has been folded into `PopoverWidget`.)
        let id = ctx.add(
            PopoverWidget::new(
                OverlayTrigger::around(chips).named(tr!(tags_pill_list()).resolve_now()),
            )
            .content(picker)
            .on_open({
                let open = open.clone();
                move || open.set(true)
            })
            .on_close(move || open.set(false))
            .focus_within(focused),
        );
        // With nothing to draw and no promise to keep, the row is dormant rather than a
        // zero-sized button: dormancy is what takes it out of the Tab order and out of the
        // accessibility tree at once. `in_use` holds it up while the writer is on it, so
        // removing the last tag from the picker does not pull the control from under them;
        // it goes when they move on.
        let keeps_its_stop = self.offer_when_empty || self.reachable_when_empty;
        ctx.visible_when(
            id,
            self.value
                .zip3(&palette, &in_use)
                .map(move |(assigned, palette, in_use)| {
                    keeps_its_stop || *in_use || has_dots(assigned, palette)
                }),
        );
        self.root_child = Some(id);
        vec![id]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        let room = self.ring_room() * 2.0;
        let inside = SizeProposal {
            width: proposal.width.map(|width| (width - room).max(0.0)),
            height: proposal.height.map(|height| (height - room).max(0.0)),
        };
        let drawn = self
            .root_child
            .and_then(|id| ctx.child_size(id, inside))
            .filter(|size| size.width > 0.0 && size.height > 0.0);
        match drawn {
            Some(size) => Size::new(size.width + room, size.height + room).into(),
            // No tags: take no space at all.
            None => proposal.resolve(0.0, 0.0).into(),
        }
    }

    fn children(&self) -> Vec<WidgetId> {
        self.root_child.into_iter().collect()
    }

    fn place_children(
        &self,
        bounds: Rect,
        _proposal: SizeProposal,
        children: &mut [WidgetPlacement],
        _ctx: &LayoutContext,
    ) {
        let room = self.ring_room();
        for child in children.iter_mut() {
            child.origin = Point::new(bounds.x + room, bounds.y + room);
            child.size = Size::new(
                (bounds.width - room * 2.0).max(0.0),
                (bounds.height - room * 2.0).max(0.0),
            );
        }
    }
}

/// The reactive half of [`TagDotsRow`]: resolves ids to palette rows and rebuilds when
/// either changes.
///
/// Separate from `TagDotsRow` purely for lifetime reasons — it is the `Popover`'s trigger,
/// so it may rebuild freely, whereas rebuilding its parent would close the popover.
struct ChipDots {
    value: Signal<Vec<u64>>,
    vm: crate::tags::TagsViewModel,
    max_visible: usize,
    offer_when_empty: bool,
    /// Focus is on the trigger, or its picker is open: see [`TagDotsRow::build`].
    in_use: Signal<bool>,
    /// See [`TagDotsRow::on_page`].
    on_page: bool,
    root_child: Option<WidgetId>,
}

impl std::fmt::Debug for ChipDots {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChipDots").finish()
    }
}

impl Widget for ChipDots {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        // The item's own tags, and the palette behind them — a rename or recolour in
        // Settings must repaint every dot on screen.
        self.value
            .bind_to(ctx.self_id(), ctx.binding_registry(), BindingLevel::Rebuild);
        self.vm.changed_signal().bind_to(
            ctx.self_id(),
            ctx.binding_registry(),
            BindingLevel::Rebuild,
        );
        self.in_use
            .bind_to(ctx.self_id(), ctx.binding_registry(), BindingLevel::Rebuild);

        let assigned = self.value.get();
        // Resolve through the id → row map (`WorkTagsListModel::lookup_signal`), not by
        // scanning the palette: `rows()` clones every row's three Strings, and doing that per
        // chip per rebuild on every row of a stream is an O(rows × tags) scan with a full
        // clone on top.
        //
        // Ids with no palette row are skipped rather than drawn as a placeholder: that only
        // happens mid-delete, and a phantom dot would outlive the tag.
        let lookup = self.vm.lookup_signal().get();
        let mut rows: Vec<TagRow> = assigned
            .iter()
            .filter_map(|id| lookup.get(id).cloned())
            .collect();
        // Palette order (alphabetical), not assignment order, so the same set of tags always
        // looks the same wherever it is shown. A HashMap has no order, so this has to be
        // restored explicitly — through the model's own comparator, since the ordering is
        // load-bearing (it is what makes `status/…` cluster) and a second spelling of it
        // would be a second ordering.
        crate::models::sort_rows(&mut rows);
        if rows.is_empty() {
            if !self.offer_when_empty && !self.in_use.get() {
                self.root_child = None;
                return Vec::new();
            }
            // A target to aim the picker at. `MinSize(HIT, HIT)` so it matches
            // one dot's hit cell exactly — the popover then opens from the same
            // place whether the row has tags or not.
            //
            // **`Secondary`, not `Disabled`** — the tint has to recede without
            // lying. This is a live control: `TextRole::Disabled` is the role
            // whose contrast WCAG 1.4.3 exempts *because* it marks something
            // you cannot use, and painting an interactive target in it both
            // fails 1.4.11 for a real UI component and tells the reader the
            // opposite of the truth. `Secondary` is the muted-but-legible role
            // the rest of this table's soft text uses.
            //
            // The a11y node mirrors [`TagChipRow::accessibility`] exactly — a
            // `Label` naming what the row holds, inside the button the
            // `OverlayTrigger` above contributes — so an untagged cell
            // announces "No tags" rather than the empty name a missing branch
            // would leave. The glyph itself is hidden from the tree: a screen
            // reader reading "plus" adds nothing the button's own name and
            // this label do not already say.
            let id = ctx.add(
                MinSize::new(HIT, HIT)
                    .child(
                        Center::new().child(
                            TextWidget::new(lit!("+".to_string()))
                                .style(TextStyleRole::Tiny)
                                .color(TextRole::Secondary)
                                .access_hidden(true),
                        ),
                    )
                    .access_role(Role::Label)
                    .access_label(tr!(tags_none_yet()).resolve_now()),
            );
            self.root_child = Some(id);
            return vec![id];
        }

        let chips = TagChipRow::new(rows, self.max_visible);
        let id = ctx.add(if self.on_page { chips.on_page() } else { chips });
        self.root_child = Some(id);
        vec![id]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        match self.root_child {
            Some(id) => ctx
                .child_size(id, proposal)
                .map(LayoutResponse::from)
                .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into()),
            // No tags: take no space at all, so an untagged item is unchanged.
            None => proposal.resolve(0.0, 0.0).into(),
        }
    }

    fn children(&self) -> Vec<WidgetId> {
        self.root_child.into_iter().collect()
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
            child.size = bounds.size();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use teksilo::core::widget_tree::WidgetTree;

    fn tag(id: u64, name: &str, color: &str, discoverable: bool) -> TagRow {
        TagRow {
            id,
            uid: uuid::Uuid::nil(),
            name: name.to_string(),
            color: color.to_string(),
            details: String::new(),
            discoverable,
            write_in_italics: false,
            creates_in: None,
            note_template: None,
        }
    }

    fn three() -> Vec<TagRow> {
        vec![
            tag(1, "status/draft", "#2e7d32", false),
            tag(2, "character", "#1565c0", true),
            tag(3, "needs research", "#ffffff", false),
        ]
    }

    /// The cells the row actually placed (the `HStack`'s children).
    fn cells(tree: &WidgetTree, root: WidgetId) -> Vec<WidgetId> {
        let row = tree.children(root)[0];
        tree.children(row)
    }

    #[test]
    fn one_cell_per_tag() {
        let mut tree = WidgetTree::new();
        let id = tree.add_boxed(Box::new(TagChipRow::new(three(), 10)));
        tree.layout(SizeProposal::exact(400.0, 40.0));
        assert_eq!(cells(&tree, id).len(), 3);
    }

    /// Hover subdivides the row, so a gap between cells would be a spot where hovering shows
    /// nothing while the pixels either side name a tag.
    #[test]
    fn hit_cells_tile_the_row_without_gaps() {
        let mut tree = WidgetTree::new();
        let id = tree.add_boxed(Box::new(TagChipRow::new(three(), 10)));
        tree.layout(SizeProposal::exact(400.0, 40.0));
        let cs = cells(&tree, id);
        for pair in cs.windows(2) {
            let left = tree.bounds(pair[0]);
            let right = tree.bounds(pair[1]);
            let gap = right.origin().x - (left.origin().x + left.width);
            assert!(
                gap.abs() < 0.51,
                "cells must abut, found a {gap} dp gap between them"
            );
        }
    }

    #[test]
    fn every_hit_cell_is_at_least_the_hit_size() {
        let mut tree = WidgetTree::new();
        let id = tree.add_boxed(Box::new(TagChipRow::new(three(), 10)));
        tree.layout(SizeProposal::exact(400.0, 40.0));
        for c in cells(&tree, id) {
            let b = tree.bounds(c);
            assert!(
                b.width >= HIT - 0.51 && b.height >= HIT - 0.51,
                "hit cell {}x{} is under {HIT} dp",
                b.width,
                b.height
            );
        }
    }

    /// The dot must stay round. `MinSize` alone would let it stretch to the row height,
    /// which is exactly how the settings pane's swatch once became a bar.
    #[test]
    fn a_dot_stays_square_in_a_tall_row() {
        let mut tree = WidgetTree::new();
        let id = tree.add_boxed(Box::new(TagChipRow::new(
            vec![tag(1, "a", "#2e7d32", false)],
            10,
        )));
        tree.layout(SizeProposal::exact(400.0, 200.0));
        let cell = cells(&tree, id)[0];
        // cell -> Center -> FixedDot
        let centre = tree.children(cell)[0];
        let fixed = tree.children(centre)[0];
        let b = tree.bounds(fixed);
        assert!(
            (b.width - b.height).abs() < 0.51,
            "dot is {}x{}, not square",
            b.width,
            b.height
        );
        assert!(
            (b.width - DOT).abs() < 0.51,
            "dot should be {DOT} dp, got {}",
            b.width
        );
    }

    #[test]
    fn a_discoverable_tag_paints_a_ring_around_a_same_sized_fill() {
        let mut tree = WidgetTree::new();
        let id = tree.add_boxed(Box::new(TagChipRow::new(
            vec![
                tag(1, "plain", "#2e7d32", false),
                tag(2, "bible", "#2e7d32", true),
            ],
            10,
        )));
        tree.layout(SizeProposal::exact(400.0, 40.0));
        let cs = cells(&tree, id);
        let painted = |cell: WidgetId| {
            let centre = tree.children(cell)[0];
            let fixed = tree.children(centre)[0];
            tree.bounds(fixed).width
        };
        let plain = painted(cs[0]);
        let bible = painted(cs[1]);
        assert!(
            bible > plain,
            "a discoverable dot ({bible}) should be wider than a plain one ({plain})"
        );
        assert!(
            (bible - (DOT + 2.0 * (RING_GAP + RING_WIDTH))).abs() < 0.51,
            "discoverable dot should be fill + ring, got {bible}"
        );
    }

    #[test]
    fn a_row_within_the_cap_has_no_overflow_cell() {
        let mut tree = WidgetTree::new();
        let id = tree.add_boxed(Box::new(TagChipRow::new(three(), 5)));
        tree.layout(SizeProposal::exact(400.0, 40.0));
        assert_eq!(cells(&tree, id).len(), 3);
    }

    /// Over the cap the row must not simply grow: a corkboard card would be pushed apart by
    /// an item carrying a dozen tags.
    #[test]
    fn a_row_over_the_cap_collapses_the_rest_into_one_cell() {
        let tags: Vec<TagRow> = (1..=7)
            .map(|i| tag(i, &format!("t{i}"), "#2e7d32", false))
            .collect();
        let mut tree = WidgetTree::new();
        let id = tree.add_boxed(Box::new(TagChipRow::new(tags, 4)));
        tree.layout(SizeProposal::exact(400.0, 40.0));
        let cs = cells(&tree, id);
        assert_eq!(cs.len(), 5, "4 dots + one overflow cell");
        let b = tree.bounds(cs[4]);
        assert!(
            b.width >= HIT - 0.51,
            "the overflow cell is a hit target too, got {}",
            b.width
        );
    }

    /// The "+N" cell names **exactly** the tags it is hiding — no more, no fewer, in order.
    ///
    /// This is what stops the count being a dead end, and it is the one part of the overflow
    /// that a live probe cannot easily reach (it needs a real tooltip on a real hover, on an
    /// item carrying more tags than any surface's cap). An off-by-one here yields a "+2" that
    /// lists three names, or lists the wrong two, and the cell that exists to explain itself
    /// quietly misleads instead.
    #[test]
    fn the_overflow_cell_names_exactly_the_hidden_tags() {
        let tags: Vec<TagRow> = (1..=6)
            .map(|i| tag(i, &format!("t{i}"), "#2e7d32", false))
            .collect();

        // The corkboard's cap: 4 shown, 2 hidden.
        let (shown, hidden) = TagChipRow::new(tags.clone(), MAX_VISIBLE_CORKBOARD).split_at_cap();
        assert_eq!(shown, 4);
        assert_eq!(
            hidden,
            vec!["t5".to_string(), "t6".to_string()],
            "the hidden list is the tail, in palette order — not the head, and not resorted"
        );

        // The stream's cap on the same tags: one fewer hidden. Proves the split follows the
        // cap it is given rather than a constant.
        let (shown, hidden) = TagChipRow::new(tags.clone(), MAX_VISIBLE_STREAM).split_at_cap();
        assert_eq!(shown, 5);
        assert_eq!(hidden, vec!["t6".to_string()]);

        // Under the editor's cap nothing is hidden, so no cell and nothing to name.
        let (shown, hidden) = TagChipRow::new(tags, MAX_VISIBLE_EDITOR).split_at_cap();
        assert_eq!(shown, 6);
        assert!(
            hidden.is_empty(),
            "with room for every tag there is no overflow cell to explain"
        );
    }

    /// The dots carry no text, so if the row does not name them the tags are invisible to a
    /// screen reader entirely.
    #[test]
    fn the_row_announces_every_tag_name() {
        let row = TagChipRow::new(three(), 10);
        let label = row.row_label();
        for name in ["status/draft", "character", "needs research"] {
            assert!(label.contains(name), "{label:?} should mention {name}");
        }
    }

    /// The row names the tags but must NOT also claim to be a button.
    ///
    /// In the app it is the trigger of a `Popover`, whose `OverlayTrigger` already emits
    /// `Role::Button` with `has_popup` and `expanded` at the very same bounds. Claiming the
    /// role here too announced the control twice — caught by reading the live AT tree, not
    /// by any test, which is why this one exists.
    #[test]
    fn the_row_is_not_a_second_button() {
        use teksilo::core::accessibility::widget_id_to_node_id;

        let mut tree = WidgetTree::new().with_theme(teksilo::presets::intui::light());
        let id = tree.add_boxed(Box::new(TagChipRow::new(three(), 10)));
        tree.layout(SizeProposal::exact(400.0, 40.0));
        let _ = tree.render();
        let update = tree.sync_accessibility();

        let (_, node) = update
            .nodes
            .iter()
            .find(|(nid, _)| *nid == widget_id_to_node_id(id))
            .expect("the row emits an AT node");
        assert_eq!(
            node.role(),
            Role::Label,
            "the surrounding OverlayTrigger owns the button role"
        );
        // A `Label`-role node carries its text in `value`, not `label` — the same shape
        // the running app reports for every GroupHeader.
        let name = node
            .value()
            .map(str::to_string)
            .or_else(|| node.label().map(str::to_string))
            .unwrap_or_default();
        for tag in ["status/draft", "character", "needs research"] {
            assert!(name.contains(tag), "{name:?} should name {tag}");
        }
        assert!(
            !update.nodes.iter().any(|(_, n)| n.role() == Role::Button),
            "no button node: the popover trigger supplies it, and two would be announced twice"
        );
    }

    /// The dots come out in palette order whatever order the ids were assigned in — resolved
    /// through the id → row `HashMap`, which has no order of its own, so the ordering has to
    /// be restored explicitly. Without this test the regression shows up only as dots that
    /// shuffle between two rows carrying the same tags.
    #[test]
    fn dots_follow_palette_order_not_assignment_order() {
        let mut rows = vec![
            tag(3, "status/draft", "#00f", false),
            tag(1, "character", "#f00", true),
            tag(2, "place", "#0f0", true),
        ];
        crate::models::sort_rows(&mut rows);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["character", "place", "status/draft"],
            "the shared comparator sorts case-insensitively by name"
        );

        // And the row announces them in that order — the row label is the one place the
        // names exist as text, so it is where the order is observable.
        assert_eq!(
            TagChipRow::new(rows, 8).row_label(),
            "character, place, status/draft",
        );
    }

    #[test]
    fn a_zero_cap_still_shows_one_dot() {
        let mut tree = WidgetTree::new();
        let id = tree.add_boxed(Box::new(TagChipRow::new(three(), 0)));
        tree.layout(SizeProposal::exact(400.0, 40.0));
        let cs = cells(&tree, id);
        assert_eq!(cs.len(), 2, "one dot plus the overflow cell");
    }

    // ── What the keyboard meets on a row with no tags ─────────────────────────────

    /// A palette holding one tag, its id, and whatever must outlive the test for the palette
    /// to keep answering.
    #[cfg(not(feature = "mocks"))]
    fn palette_with_a_tag() -> (crate::tags::TagsViewModel, u64, impl Sized) {
        let project = crate::test_support::RealProject::empty_novel();
        let vm = crate::tags::TagsViewModel::detached(project.app_ctx.clone(), project.ids.clone());
        let id = vm
            .create(
                "character",
                "#2980b9",
                "",
                crate::models::TagFlags::default(),
            )
            .expect("the novel takes a tag");
        vm.refresh();
        (vm, id, project)
    }

    #[cfg(feature = "mocks")]
    fn palette_with_a_tag() -> (crate::tags::TagsViewModel, u64, impl Sized) {
        let vm = crate::tags::TagsViewModel::detached(
            std::rc::Rc::new(frontend::AppContext::new()),
            crate::app_ids::AppIds::new(),
        );
        let id = vm.rows().first().expect("the mock palette has tags").id;
        (vm, id, ())
    }

    fn row_on(
        tree: &mut WidgetTree,
        value: &Signal<Vec<u64>>,
        vm: &crate::tags::TagsViewModel,
        keep: impl FnOnce(TagDotsRow) -> TagDotsRow,
    ) -> WidgetId {
        let row = TagDotsRow::new(
            value.clone(),
            std::rc::Rc::new(|_, _| {}),
            MAX_VISIBLE_EDITOR,
        )
        .with_palette(vm.clone());
        let root = tree.add_boxed(Box::new(keep(row)));
        tree.layout(SizeProposal::unspecified());
        root
    }

    fn stop_and_area(tree: &WidgetTree, root: WidgetId) -> (bool, bool) {
        match tree.focusables_in_tab_order(root).first() {
            Some(stop) => {
                let bounds = tree.bounds(*stop);
                (true, bounds.width > 0.0 && bounds.height > 0.0)
            }
            None => (false, false),
        }
    }

    /// The row in a list. Nothing drawn, nothing to land on, nothing for a screen reader;
    /// and it has to come back when there is something to show, which a widget gone
    /// dormant would not do unless the gate is reactive.
    #[test]
    fn an_untagged_row_is_no_stop_until_it_has_a_tag() {
        let (vm, tag, _keep) = palette_with_a_tag();
        let value = Signal::new(Vec::new());
        let mut tree = WidgetTree::new();
        let root = row_on(&mut tree, &value, &vm, |row| row);
        assert_eq!(stop_and_area(&tree, root), (false, false));

        value.set(vec![tag]);
        tree.layout(SizeProposal::unspecified());
        assert_eq!(
            stop_and_area(&tree, root),
            (true, true),
            "tagged: reachable"
        );

        value.set(Vec::new());
        tree.layout(SizeProposal::unspecified());
        assert_eq!(stop_and_area(&tree, root), (false, false), "and gone again");
    }

    /// An id with no palette row draws nothing, so it must not keep a stop either. That is
    /// what makes this a question for the palette and not for `value.is_empty()`.
    #[test]
    fn a_tag_the_palette_does_not_know_keeps_no_stop() {
        let (vm, tag, _keep) = palette_with_a_tag();
        let value = Signal::new(vec![tag + 1_000]);
        let mut tree = WidgetTree::new();
        let root = row_on(&mut tree, &value, &vm, |row| row);
        assert_eq!(stop_and_area(&tree, root), (false, false));
    }

    /// Removing the last tag with focus on the row must not pull the control from under the
    /// writer. It draws its placeholder while they are there, and goes when they leave.
    #[test]
    fn losing_the_last_tag_under_the_keyboard_keeps_the_control_until_it_moves_on() {
        let (vm, tag, _keep) = palette_with_a_tag();
        let value = Signal::new(vec![tag]);
        let mut tree = WidgetTree::new();
        let root = row_on(&mut tree, &value, &vm, |row| row);
        let stop = tree.focusables_in_tab_order(root)[0];
        tree.focus(stop);
        tree.layout(SizeProposal::unspecified());

        value.set(Vec::new());
        tree.layout(SizeProposal::unspecified());
        assert_eq!(tree.focused(), Some(stop), "focus stays where it was");
        assert_eq!(stop_and_area(&tree, root), (true, true));

        tree.clear_focus();
        tree.layout(SizeProposal::unspecified());
        assert_eq!(stop_and_area(&tree, root), (false, false));
    }

    /// The row on an item's own page: always a stop, and seen exactly while it holds focus.
    #[test]
    fn a_row_reachable_when_empty_draws_itself_as_focus_arrives() {
        let (vm, _tag, _keep) = palette_with_a_tag();
        let value = Signal::new(Vec::new());
        let mut tree = WidgetTree::new();
        let root = row_on(&mut tree, &value, &vm, TagDotsRow::reachable_when_empty);
        assert_eq!(
            stop_and_area(&tree, root),
            (true, false),
            "unfocused: no area"
        );

        let stop = tree.focusables_in_tab_order(root)[0];
        tree.focus(stop);
        tree.layout(SizeProposal::unspecified());
        assert_eq!(stop_and_area(&tree, root), (true, true), "focused: drawn");

        tree.clear_focus();
        tree.layout(SizeProposal::unspecified());
        assert_eq!(
            stop_and_area(&tree, root),
            (true, false),
            "left: folded away"
        );
    }

    /// The ring is drawn outside the control, and the row's own parent clips to the row: the
    /// row has to hold it, or the writer sees one edge of a ring.
    #[test]
    fn a_row_reachable_when_empty_has_room_for_its_focus_ring() {
        let (vm, _tag, _keep) = palette_with_a_tag();
        let value = Signal::new(Vec::new());
        let mut tree = WidgetTree::new();
        let root = row_on(&mut tree, &value, &vm, TagDotsRow::reachable_when_empty);
        let stop = tree.focusables_in_tab_order(root)[0];
        tree.focus(stop);
        tree.layout(SizeProposal::unspecified());
        let (row, control) = (tree.bounds(root), tree.bounds(stop));
        let ring = tree.theme().shape.focus_ring_stroke_distance()
            + tree.theme().shape.focus_ring_width / 2.0;
        assert!(control.x - row.x >= ring, "{row:?} {control:?} {ring}");
        assert!(control.y - row.y >= ring, "{row:?} {control:?} {ring}");
        assert!(
            row.x + row.width - (control.x + control.width) >= ring,
            "{row:?} {control:?} {ring}"
        );
        assert!(
            row.y + row.height - (control.y + control.height) >= ring,
            "{row:?} {control:?} {ring}"
        );
    }

    /// A picker is an overlay, so focus inside it is not focus on the row. If the row folded
    /// away with the picker open, the picker would lose what it is anchored to.
    #[test]
    fn the_control_stands_while_its_picker_is_open() {
        let (vm, _tag, _keep) = palette_with_a_tag();
        let value = Signal::new(Vec::new());
        let mut tree = crate::test_support::tree_with_events(&vm.app_ctx());
        tree.set_theme(teksilo::presets::intui::light());
        let root = row_on(&mut tree, &value, &vm, TagDotsRow::reachable_when_empty);
        let stop = tree.focusables_in_tab_order(root)[0];
        crate::test_support::click(&mut tree, stop);
        tree.layout(SizeProposal::unspecified());
        assert!(
            tree.focused().is_some_and(|focused| focused != stop),
            "opening moved focus into the picker, so only its being open can hold the row up"
        );
        assert_eq!(stop_and_area(&tree, root), (true, true));
    }

    /// The Overview's cell: there whatever the keyboard is doing.
    #[test]
    fn a_row_offering_when_empty_is_always_there() {
        let (vm, _tag, _keep) = palette_with_a_tag();
        let value = Signal::new(Vec::new());
        let mut tree = WidgetTree::new();
        let root = row_on(&mut tree, &value, &vm, TagDotsRow::offering_when_empty);
        assert_eq!(stop_and_area(&tree, root), (true, true));
    }
}
