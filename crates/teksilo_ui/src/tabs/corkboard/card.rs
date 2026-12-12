// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! One card: its tile, and the inline title editor.

#[allow(unused_imports)]
use super::*;

// ── Tile ──────────────────────────────────────────────────────────────────────

/// One card. Owns a [`SingleCorkboardCard`] for the lazy excerpt + word count,
/// wired here so an edit elsewhere refreshes it. Built per **realized** tile.
pub(super) struct CorkboardTile {
    pub(super) vm: CorkboardViewModel,
    pub(super) card: CorkboardCard,
    /// This tile's position in the bound source — the key selection is indexed
    /// by (GridView computes `is_selected` from the same index).
    pub(super) index: usize,
    pub(super) selection: teksilo::data::SelectionModel,
    pub(super) app_ctx: Rc<AppContext>,
    pub(super) method: Signal<skribisto_model::counting::CountingMethodSetting>,
    pub(super) show_wc: Signal<bool>,
    pub(super) show_numbers: Signal<bool>,
    pub(super) root: Option<WidgetId>,
}
impl std::fmt::Debug for CorkboardTile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CorkboardTile").finish()
    }
}
impl Widget for CorkboardTile {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let single =
            SingleCorkboardCard::new(self.app_ctx.clone(), self.method.clone(), self.vm.work_id());
        single.set_card(self.card.item_id);
        single.wire(ctx);

        // Header: type icon, the (inline-editable) title, type badge, and the
        // "More actions" menu. Double-click the title — or F2 / ⋮ Rename — to edit
        // it in place.
        // An untitled chapter is named by its ordinal instead of showing a bare "3.".
        let (title_text, badge) = crate::models::label_and_badge(
            &self.card.title,
            self.card.fallback_label.as_deref(),
            self.card.number,
        );
        let header = HStack::new()
            .spacing(7.0)
            .child(CardNumber {
                // 1-based, and the position in the *bound* source — so a filtered
                // or sorted board numbers what it actually shows, top-left first,
                // rather than leaking the underlying manuscript position.
                number: self.index + 1,
                show: self.show_numbers.clone(),
                root: None,
            })
            .child(
                // Live over the board's own palette, like the tag dots below: turning
                // "find in prose" on for a tag makes its notes entries with no card event.
                crate::binder::icons::LiveItemIcon::new(
                    self.card.role.clone(),
                    self.card.sub_role.clone(),
                    self.card.tags.clone(),
                    self.vm.tags(),
                )
                .icon_size(15.0),
            )
            // The chapter's ordinal in the *book* — a second, distinct badge from
            // `CardNumber` above, which is its position on the *board*. Card #7 is
            // routinely Chapter 3, so fusing them would state a falsehood; they sit on
            // either side of the icon so it is plain they count different things.
            .child(crate::widgets::StructureNumber::new(badge))
            .child(Expand::horizontal().child(InlineTitle {
                vm: self.vm.clone(),
                item_id: self.card.item_id,
                title: title_text,
                stored: self.card.title.clone(),
                generated: self.card.fallback_label.clone(),
                root: None,
            }))
            .child(
                Badge::new(sub_role_badge_label(&self.card.sub_role))
                    .text_role(TextRole::Secondary),
            )
            .child(CardMenu {
                vm: self.vm.clone(),
                card: self.card.clone(),
                root: None,
            });

        // The synopsis: a *live* editor over the item's **shared** `OpenDoc` (the
        // same document an editor tab of this item uses — one source of truth), plus
        // an expand button that opens a roomier editor in a modal. Opened once per
        // container visit and reused across tile rebuilds; the VM flushes + releases
        // it when the board is left.
        //
        // The synopsis is the middle slot of a `CardColumn` (see it) — the header +
        // footer take their intrinsic height and the synopsis fills the exact rest,
        // scrolling its overflow. `CardColumn` measures the header, so the title
        // swapping in its taller edit field just shrinks the synopsis instead of
        // overflowing the card.
        let synopsis = CardSynopsis {
            vm: self.vm.clone(),
            card: self.card.clone(),
            open_doc: self.vm.synopsis_doc_for(self.card.item_id),
            root: None,
            mounted_editor: None,
        };

        // Is this card the one the writer is working on? `hover_within` /
        // `focus_within` report a *strict descendant* only, so the card's own bare
        // surface (its padding, the gap around the footer) needs `on_hover` beside
        // them — otherwise pointing at a card's margin would not count as pointing
        // at the card.
        let hover_self = Signal::new(false);
        let hover_in = Signal::new(false);
        let focus_in = Signal::new(false);
        let engaged = hover_self
            .zip3(&hover_in, &focus_in)
            .map(|(a, b, c)| *a || *b || *c);

        // Footer: an "expand synopsis" button at the bottom-left, then the count
        // pushed to the bottom-right (pinned there by the filling synopsis above).
        let expand = {
            let vm = self.vm.clone();
            let card = self.card.clone();
            IconButton::expand()
                .embedded()
                .tooltip(tr!(corkboard_expand_synopsis()))
                .on_activate_fn(move |ctx| present_synopsis_modal(&vm, &card, ctx))
        };
        // The tag dots live in the footer, beside the expand button — not under the title.
        // The card's middle slot is the synopsis, and anything added above it is taken out of
        // the writer's own words; the footer is already the card's metadata strip (expand,
        // counts), which is what the dots are.
        // Every interactive control on a card is wrapped the same way as the
        // synopsis, and for the same reason: a press that captures the pointer for
        // its own gesture (a button's tap, the picker's) otherwise arms the tile's
        // drag underneath, so a click carrying the few pixels of jitter a real click
        // always has drags the card instead. See `CardSynopsis::build`.
        //
        // The expand button shows only while the card is hovered or holds focus —
        // it is chrome, and on a board of forty cards forty of them shouting the
        // same affordance is noise. The slot is reserved at the button's own
        // `IconButtonSize::Default` footprint (24dp) in *both* states, so revealing
        // it never nudges the tag dots and the count sideways.
        let expand_slot = FixedSize::new().width(24.0).height(24.0).child(
            Switcher::new(engaged.map(|on| usize::from(*on)))
                .child(VStack::new())
                .child(DeadZone::new().child(expand)),
        );
        let mut footer = HStack::new().spacing(8.0).child(expand_slot);
        // The rung, first in the metadata strip. `DeadZone` for the same reason the expand
        // button and the tag dots have one: a press that captures the pointer for its own
        // gesture otherwise arms the tile's drag underneath, so a click carrying the few
        // pixels of jitter a real click always has would drag the card instead of opening
        // the picker.
        {
            let statuses = self.vm.statuses();
            let set: crate::statuses::SetStatus = {
                let statuses = statuses.clone();
                let id = self.card.item_id;
                Rc::new(move |status| statuses.set_item_status(id, status))
            };
            footer = footer.child(DeadZone::new().child(crate::statuses::status_picker(
                &statuses,
                self.card.status,
                set,
            )));
        }
        if !self.card.tags.is_empty() {
            let value = Signal::new(self.card.tags.clone());
            let set: crate::tags::tag_pill_field::SetTags = {
                let vm = self.vm.clone();
                let id = self.card.item_id;
                let mirror = value.clone();
                Rc::new(move |ids: Vec<u64>, _c| {
                    vm.set_card_tags(id, &ids);
                    mirror.set(ids);
                })
            };
            footer = footer.child(
                DeadZone::new().child(
                    crate::tags::TagDotsRow::new(
                        value,
                        set,
                        crate::tags::tag_chip::MAX_VISIBLE_CORKBOARD,
                    )
                    .with_palette(self.vm.tags()),
                ),
            );
        }
        let footer = footer.child(Spacer::new()).child(FooterCount {
            is_container: self.card.is_container,
            child_count: self.card.child_count,
            word_count: single.word_count(),
            show_wc: self.show_wc.clone(),
            root: None,
        });

        // The `top` slot: the header, then the free-text status label directly under
        // the title (when present). `CardColumn` measures this and the footer, so the
        // synopsis in the middle fills exactly the rest.
        let mut top = VStack::new().spacing(6.0).child(header);
        if !self.card.label.is_empty() {
            top = top.child(
                TextWidget::new(lit!(self.card.label.clone()))
                    .style(TextStyleRole::Small)
                    .color(TextRole::Secondary)
                    .single_line(),
            );
        }
        // The card's inner content height (tile height minus its `Padding`), from the
        // size slider — the fixed-height GridView tile only proposes a card its width.
        let total = Signal::new(card_tile_height(self.vm.card_size().get()) - CARD_PADDING);
        {
            let t = total.clone();
            ctx.effect(&self.vm.card_size(), move |w| {
                t.set(card_tile_height(*w) - CARD_PADDING)
            });
        }
        let inner = CardColumn::new(total, 6.0, top, synopsis, footer);

        // The card's controls and the keyboard. `GridView` holds every tile out of the
        // Tab order, because a grid is one Tab stop and only the realized tiles exist,
        // and that is right while the writer is on the grid. Once focus is inside a
        // card, though, the card is a small form: its controls are Tab stops, and `Tab`
        // goes round them until `Escape` comes back, which is `RowKeyboard::Actions` on
        // a list row. Neither half can be left out. The `tab_stop` is what makes the
        // controls stops at all, and with focus on a control that is not one, `Tab`
        // starts over from the window's first control, the title bar's menu button.
        //
        // The stops follow `focus_in`, not a keystroke, so a click into the synopsis or
        // an assistive technology's focus enters the card as well.
        let controls = ctx.add(
            FocusScope::new(TraversalScopePolicy::Cycle).child(Padding::uniform(12.0).child(inner)),
        );
        ctx.set_tab_stop(controls, focus_in.clone());
        {
            let vm = self.vm.clone();
            let index = self.index;
            ctx.effect(&focus_in, move |inside| {
                if *inside {
                    vm.card_took_focus(index);
                }
            });
        }

        // Selection shows as the border accent *only* — no fill, no stripe.
        // Reactive (RepaintOnly, no tile rebuild): a click repaints the border
        // immediately, since GridView never rebuilds a tile on selection. The
        // keyboard focus ring is drawn separately by GridView's own overlay, so
        // both "selected" and "focused" read as an accented border and nothing
        // else. Keyed on this tile's index — exactly how GridView derives
        // `is_selected`.
        //
        // Focus counts as well as selection: clicking into a card's synopsis makes
        // that card the one being written in, and a card that takes the caret while
        // still looking inert leaves the writer guessing which one their keystrokes
        // are going to. `focus_within` covers exactly that — the caret is in a
        // strict descendant.
        let index = self.index;
        let border_role =
            self.selection
                .selection_signal()
                .zip(&focus_in)
                .map(move |(sel, focused)| {
                    if *focused || sel.contains(&index) {
                        BorderRole::Accent
                    } else {
                        BorderRole::Default
                    }
                });

        // Middle-click a leaf card → open it in the *other* editor pane (mirrors
        // the outline's middle-click "open to side"). Consumes only the middle
        // button so primary-click selection / drag / double-click-open are intact.
        let mid_vm = self.vm.clone();
        let mid_card = self.card.clone();
        let key_vm = self.vm.clone();
        let key_item = self.card.item_id;

        // `Padding` insets the content; `CardColumn` inside sizes itself from the
        // slider (the tile forces the Panel to the card height, so no `Expand` needed).
        // An index card is an object of the interface: its title, badge and
        // number are interface text, so it sits on the fields' colour. The
        // synopsis written on it paints its own page inside.
        let card = Panel::new()
            .background(SurfaceRole::Content)
            .corner_radius(10.0)
            .border_color(border_role)
            .border_width(1.0)
            .child(controls)
            .hover_within(hover_in.clone())
            .focus_within(focus_in.clone())
            .on_hover(move |entered, _ctx| hover_self.set(entered))
            .on_pointer_event(move |ev, ctx| {
                if let WidgetEvent::PointerDown {
                    button: PointerButton::Middle,
                    ..
                } = ev
                {
                    mid_vm.open_to_side(ctx, &mid_card);
                    return EventResponse::Handled;
                }
                EventResponse::Ignored
            })
            .on_key(move |ev, ctx| match ev {
                WidgetEvent::KeyDown { key, modifiers, .. } => {
                    key_vm.card_key(ctx, key_item, *key, *modifiers)
                }
                _ => EventResponse::Ignored,
            });

        // A **container** card is also a drop target: dropping cards onto it moves
        // them *inside* it, which is the only way to re-parent without leaving the
        // board for the outline.
        //
        // `GridView` itself can never express this — its drop targeting runs through
        // `flat_insertion_target`, which only ever yields `Before`/`After` (`Into` is
        // documented as trees-only). So the affordance is a `DropTarget` wrapped
        // around the card, and the framework's engage-or-bubble walk does the rest:
        // when `accept_when` says no, this target returns `NoFeedback` and the drag
        // bubbles to the `GridView` behind it, which reorders exactly as before. A
        // leaf card gets no wrapper at all, so it is untouched.
        let id = if self.card.is_container {
            let target_id = self.card.item_id;
            let drop_vm = self.vm.clone();
            let target = DropTarget::new()
                .child(card)
                // The **full** legality check, not just identity: the hover
                // affordance has to mean what the drop will do, or the board
                // promises a re-parent it then refuses. `can_move_into` costs one
                // binder read, and `on_drag_hover` only re-runs its body when the
                // (state, region) pair actually changes — a pointer moving inside
                // one card's zone does not re-query.
                .accept_when({
                    let vm = self.vm.clone();
                    move |p| {
                        p.get_typed::<RowDragData<CorkboardCard>>()
                            .and_then(|rd| rd.items())
                            .is_some_and(|items| {
                                let ids: Vec<u64> = items.iter().map(|c| c.item_id).collect();
                                !ids.is_empty()
                                    && !ids.contains(&target_id)
                                    && vm.can_move_into(&ids, target_id)
                            })
                    }
                })
                .on_drop(move |mut payload, _pos, ctx| {
                    let Some(rd) = payload.take_typed::<RowDragData<CorkboardCard>>() else {
                        return false;
                    };
                    let Some(items) = rd.into_items() else {
                        return false;
                    };
                    let ids: Vec<u64> = items.iter().map(|c| c.item_id).collect();
                    if drop_vm.move_many_into(&ids, target_id) {
                        return true;
                    }
                    // `accept_when` already refused every *illegal* drop (those
                    // never engage, and bubble to the grid's ordinary reorder), so
                    // reaching here means the backend itself declined the move.
                    // Say that, rather than blaming self-containment.
                    ctx.show_toast(
                        Toast::error(tr!(corkboard_move_failed()))
                            .target_work(drop_vm.work_id().get()),
                    );
                    false
                });
            ctx.add(target)
        } else {
            ctx.add(card)
        };
        // The concise per-cell accessible name is set on the GridCell wrapper via
        // `.tile_a11y_label` (see `card_a11y_name`); the card body stays unlabelled
        // so a screen reader reads the tidy name, then the synopsis on demand.
        self.root = Some(id);
        vec![id]
    }
    fn layout_response(&self, p: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root
            .and_then(|id| ctx.child_size(id, p))
            .unwrap_or_else(|| p.resolve(0.0, 0.0))
            .into()
    }
    fn children(&self) -> Vec<WidgetId> {
        self.root.into_iter().collect()
    }
}

/// Return focus to the grid after an inline rename commits/cancels, so a screen
/// reader and keyboard navigation land back on the card — not the window root,
/// where focus would otherwise fall when the editor field is removed.
pub(super) fn refocus_grid(vm: &CorkboardViewModel, ctx: &mut EventContext) {
    vm.return_to_grid(ctx);
}

/// The card's title, editable in place. Normally a one-line label; a single click on
/// it (or F2 / the ⋮ menu on the selection) swaps in a focused text field. Enter or
/// clicking away commits; Esc restores the old name. Only the card whose id matches
/// the view-model's `editing_item` is in edit mode, so exactly one edits at a time.
///
/// The field holds the **stored** title, not the one on the card face: an untitled
/// scene reads "Scene 3" on its card, and seeding the field with that would store the
/// generated name on Enter, freezing it against every later move. The generated name
/// is the field's placeholder instead, and clearing the field leaves the item untitled.
pub(super) struct InlineTitle {
    pub(super) vm: CorkboardViewModel,
    pub(super) item_id: u64,
    /// What the card shows: the stored title, or the generated name of an untitled row.
    pub(super) title: String,
    /// The title as stored, which the field edits.
    pub(super) stored: String,
    /// The generated name ("Scene 3", "Chapter 2") of an untitled row, shown as the
    /// field's placeholder.
    pub(super) generated: Option<String>,
    pub(super) root: Option<WidgetId>,
}
impl std::fmt::Debug for InlineTitle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InlineTitle").finish()
    }
}
impl Widget for InlineTitle {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        self.vm.editing_item().bind_to(
            ctx.self_id(),
            ctx.binding_registry(),
            BindingLevel::Rebuild,
        );
        let editing = self.vm.editing_item().get() == Some(self.item_id);
        let id = if editing {
            // A live buffer seeded with the stored title. Enter, or finishing with the
            // field (`on_commit_fn`), commits it; Esc restores the original so the commit
            // that follows as focus goes back to the grid is a no-op.
            // Whether the pointer is over the field: a right-click on it opens the
            // field's own menu, which must not end the edit (see
            // `crate::binder::inline_rename::left_for_its_own_menu`).
            let hovered = Signal::new(false);
            ctx.apply_self_handlers(
                teksilo::core::widget_builder::HandlerSet::new().hover_within(hovered.clone()),
            );
            let buffer = Signal::new(self.stored.clone());
            let original = self.stored.clone();
            let mut input = TextInput::new(buffer.clone())
                // Accessible name: a screen reader announces "Rename item, edit
                // text, <current title>" instead of a bare "edit text". The
                // visible title is unchanged (this is a11y-only).
                .label(tr!(corkboard_rename_field()));
            if let Some(generated) = self.generated.clone() {
                input = input.placeholder(lit!(generated));
            }
            // The node that holds focus: a `TextInput`'s outer node cannot.
            let focus_slot = input.field_id();
            let field = input
                .on_submit_fn({
                    let vm = self.vm.clone();
                    let buffer = buffer.clone();
                    let item_id = self.item_id;
                    move |ctx| vm.rename(ctx, item_id, &buffer.get())
                })
                .on_commit_fn({
                    let vm = self.vm.clone();
                    let buffer = buffer.clone();
                    let item_id = self.item_id;
                    move |ctx| {
                        if !crate::binder::inline_rename::left_for_its_own_menu(hovered.get(), ctx)
                        {
                            vm.rename(ctx, item_id, &buffer.get());
                        }
                    }
                })
                .on_key({
                    let vm = self.vm.clone();
                    let buffer = buffer.clone();
                    let item_id = self.item_id;
                    move |ev, ctx| {
                        if let WidgetEvent::KeyDown { key, .. } = ev {
                            match key {
                                // Commit here (not just via `on_submit`) and mark
                                // the key Handled — otherwise Enter bubbles up to
                                // the GridView, which activates the focused tile and
                                // opens the item. Committing + consuming keeps Enter
                                // a pure "confirm the rename".
                                Key::Enter => {
                                    vm.rename(ctx, item_id, &buffer.get());
                                    refocus_grid(&vm, ctx);
                                    return EventResponse::Handled;
                                }
                                Key::Escape => {
                                    buffer.set(original.clone());
                                    vm.cancel_rename();
                                    refocus_grid(&vm, ctx);
                                    return EventResponse::Handled;
                                }
                                _ => {}
                            }
                        }
                        EventResponse::Ignored
                    }
                });
            let fid = ctx.add(field);
            // Focus the field so the writer can type immediately. After mount rather
            // than `ctx.focus`, which does not reach the ancestors from a `build`: the
            // card's `focus_within` would stay off, the card's controls would not be Tab
            // stops, and `Tab` from this field would land in the title bar.
            if let Some(focus_target) = focus_slot.get() {
                ctx.run_after_mount(move |ctx| ctx.request_focus(focus_target));
            }
            // A **gesture dead zone**, for the same reason the synopsis, the expand
            // button and the kebab are each one — and this was the last control on a
            // card without it. Selecting inside the field is press-move-release, which
            // is the gesture the `GridView` beneath uses to start a card drag: the
            // field does its selection through `on_pointer_event` and returns
            // `Ignored` on `PointerDown`, which is exactly what `arm_drag_observers`
            // walks past on its way to arming the tile above. Dragging to select a
            // word in the title dragged the card instead. `DeadZone` stops that walk
            // structurally rather than by winning a gesture race, and is
            // layout-transparent. See `CardSynopsis::build`.
            //
            // Wrapped *after* `ctx.focus`, which has to name the field itself — a
            // dead zone is not a focus target.
            ctx.add(DeadZone::new().child(fid))
        } else {
            let vm = self.vm.clone();
            let item_id = self.item_id;
            ctx.add(
                TextWidget::new(lit!(self.title.clone()))
                    .style(TextStyleRole::SmallBold)
                    .single_line()
                    // A text cursor advertises the click-to-edit affordance on hover.
                    .cursor(CursorIcon::Text)
                    // A single primary click enters rename — and is **consumed**, so
                    // it never reaches the GridView. Otherwise the click would select
                    // the tile and a second one would activate it, opening the card in
                    // a tab (the double-click-opens-while-editing bug). F2 and the ⋮
                    // menu's Rename are the other ways in.
                    .on_pointer_event(move |ev, _ctx| {
                        if let WidgetEvent::PointerDown {
                            button: PointerButton::Primary,
                            ..
                        } = ev
                        {
                            vm.begin_rename(item_id);
                            return EventResponse::Handled;
                        }
                        EventResponse::Ignored
                    }),
            )
        };
        self.root = Some(id);
        vec![id]
    }
    fn layout_response(&self, p: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root
            .and_then(|id| ctx.child_size(id, p))
            .unwrap_or_else(|| p.resolve(0.0, 0.0))
            .into()
    }
    fn children(&self) -> Vec<WidgetId> {
        self.root.into_iter().collect()
    }
}

/// A card's ordinal, shown at the head of its title row when the writer has asked
/// for card numbers. Reactive on the setting alone — the number itself is fixed for
/// this tile's build, since `GridView` rebuilds a tile whose index changes.
pub(super) struct CardNumber {
    pub(super) number: usize,
    pub(super) show: Signal<bool>,
    pub(super) root: Option<WidgetId>,
}
impl std::fmt::Debug for CardNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CardNumber").finish()
    }
}
impl Widget for CardNumber {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        self.show
            .bind_to(ctx.self_id(), ctx.binding_registry(), BindingLevel::Rebuild);
        // Nothing at all when the setting is off — not an empty label, which would
        // still take its slot's spacing and shift every card's title.
        let id = if self.show.get() {
            ctx.add(
                TextWidget::new(lit!(self.number.to_string()))
                    .style(TextStyleRole::Small)
                    .color(TextRole::Secondary),
            )
        } else {
            ctx.add(VStack::new())
        };
        self.root = Some(id);
        vec![id]
    }
    fn layout_response(&self, p: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root
            .and_then(|id| ctx.child_size(id, p))
            .unwrap_or_else(|| p.resolve(0.0, 0.0))
            .into()
    }
    fn children(&self) -> Vec<WidgetId> {
        self.root.into_iter().collect()
    }
}
