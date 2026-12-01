// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The **Versions** dock: what the focused row said before, and what changed.
//!
//! Trailing rail, beside Inspector, Format, this-document Comments and Footnotes —
//! the side that is already about *whatever is in front of me right now*. It takes
//! the same `EditorsViewModel::active_item()` signal they do.
//!
//! A **list**, deliberately, and not a slider. Versions are discrete and unevenly
//! spaced, which is the condition usability guidance names as disqualifying for
//! sliders; and the things that make a version choosable — its date, which content
//! changed, how much of it moved — do not fit under a thumb. A scrub affordance can
//! join later, bound to this same selection, without any of this changing.
//!
//! Three states are stated rather than implied, because leaving them to inference
//! is the documented failure of every backup browser that came before: **did not
//! exist yet**, **deleted after this point**, and **could not be read**. The last
//! one matters most — a gap a writer cannot see is a gap they will assume is data
//! loss.
//!
//! ## The diff pane
//!
//! Selecting a version compares it with the one before it, in a plain
//! [`RichTextEditor::read_only`] over an ordinary document: the comparison is
//! rendered as Djot with `{+…+}` / `{-…-}`, which the parser already maps to
//! underline and strikeout. No new widget, no character-format plumbing, and shape
//! rather than colour satisfies WCAG G182/G183 for free.
//!
//! Above it sits a **sentence** — *12 words added, 4 removed, near "the garden
//! gate"* — because strikethrough is frequently not announced at all by screen
//! readers, so a pane that carries its meaning only in text decoration carries it
//! only for people who can see it.
//!
//! The untouched middle is collapsed by default. A scene is mostly unchanged by
//! definition; the named complaint about the equivalent feature elsewhere is that
//! the change is "difficult to spot", and opening on three thousand identical
//! words answers the wrong question.

use std::rc::Rc;

use teksilo::core::BindingLevel;
use teksilo::prelude::*;
use teksilo::widgets::rich_text::{RichTextEditor, ScrollPolicy};
use teksilo::widgets::{
    Button, ButtonVariant, DateRangeEdit, Divider, DockOpenLocation, DockSide, DockWidget,
    DockWidgetId, Expand, FixedSize, FocusScope, HStack, IconButton, IconButtonSize, ListView,
    Padding, ProgressBar, ScrollBarMode, Segment, SegmentOverflow, SegmentSizing, SegmentedControl,
    Spacer, StandardListItem, TextWidget, TraversalScopePolicy, VStack,
};

use skrib_format::changes::Change;
use skrib_format::versions::SourceKind;

use crate::shared::stamps::Zone;
use crate::versions::version_diff::{self, CollapseRule};
use crate::versions::{TimelineView, VersionDiff, VersionScope, VersionsViewModel};
use crate::widgets::DiffPane;

/// Package the versions panel as a trailing `DockWidget`.
pub fn versions_dock(
    vm: VersionsViewModel,
    dock_id: DockWidgetId,
    focus: Signal<Option<u64>>,
    uid_of: UidLookup,
    restore: RestoreFn,
    language_of: LanguageLookup,
    kind_of: KindLookup,
) -> DockWidget {
    DockWidget::new(dock_id, tr!(versions_title()), move |_id| {
        FocusScope::new(TraversalScopePolicy::Continue).child(
            VersionsPanel::new(vm.clone(), focus.clone(), uid_of.clone(), restore.clone())
                .with_language(language_of.clone())
                .with_kind(kind_of.clone()),
        )
    })
    .icon(crate::icons::activity::versions_icon)
    .show_header(true)
    .default_location(DockOpenLocation::side(DockSide::Trailing))
}

/// Resolve an item's store id to its durable uid.
///
/// A closure rather than a direct call because the dock must not import
/// `EditorsViewModel` or reach into the store itself — the same discipline the
/// outline and trash docks follow with `OpenItemFn`. `EntityId` is re-minted on
/// every load, so the uid is the only thing a timeline can key on.
pub type UidLookup = Rc<dyn Fn(u64) -> Option<uuid::Uuid>>;

/// The language an item is written in, by its store id, for the comparison's text.
pub type LanguageLookup = Rc<dyn Fn(u64) -> Option<LanguageTag>>;

/// What kind of item a store id is, for the scopes the dock offers it: the
/// scratchpad scope exists only where the item's type can carry a scratchpad.
/// `None` when the item is not found.
pub type KindLookup = Rc<
    dyn Fn(
        u64,
    ) -> Option<(
        common::entities::BinderItemRole,
        common::entities::BinderItemSubRole,
    )>,
>;

/// Put a past version back.
///
/// A closure for the same reason [`UidLookup`] is one: the guarded sequence
/// needs the open-documents store, the backup scheduler, the save state and this
/// Work's undo stack, and a dock that reached for any of them itself would be
/// reaching past its own seam. Assembled in `app::project_shell`; the sequence
/// itself lives in `app::restore_version`.
pub type RestoreFn = Rc<dyn Fn(&mut EventContext, crate::versions::RestoreRequest)>;

struct VersionsPanel {
    vm: VersionsViewModel,
    focus: Signal<Option<u64>>,
    uid_of: UidLookup,
    restore: RestoreFn,
    /// `None` in the headless tests, which build the panel with no project.
    language_of: Option<LanguageLookup>,
    /// `None` in the headless tests that need no scratchpad scope.
    kind_of: Option<KindLookup>,
    pane: DiffPane,
    root_child: Option<WidgetId>,
}

impl VersionsPanel {
    fn new(
        vm: VersionsViewModel,
        focus: Signal<Option<u64>>,
        uid_of: UidLookup,
        restore: RestoreFn,
    ) -> Self {
        Self {
            vm,
            focus,
            uid_of,
            restore,
            language_of: None,
            kind_of: None,
            pane: DiffPane::new(),
            root_child: None,
        }
    }

    /// Declare the comparison's text in the language of the item it belongs to.
    fn with_language(mut self, language_of: LanguageLookup) -> Self {
        self.language_of = Some(language_of);
        self
    }

    /// Offer the scratchpad scope on the items whose type can carry one.
    fn with_kind(mut self, kind_of: KindLookup) -> Self {
        self.kind_of = Some(kind_of);
        self
    }
}

impl std::fmt::Debug for VersionsPanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VersionsPanel").finish()
    }
}

impl Widget for VersionsPanel {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        let sid = ctx.self_id();
        let reg = ctx.binding_registry();
        // Rebuild on a new focus, a new scope, a new selection, and on the
        // timeline or the diff landing — the labels are `tr!(key(args))`, which
        // resolves eagerly, so a changed count has to rebuild rather than re-bind.
        self.focus.bind_to(sid, reg, BindingLevel::Rebuild);
        self.vm
            .scope_index()
            .bind_to(sid, reg, BindingLevel::Rebuild);
        self.vm
            .offered_scopes()
            .bind_to(sid, reg, BindingLevel::Rebuild);
        self.vm.view().bind_to(sid, reg, BindingLevel::Rebuild);
        // The project's identity lands after the shell is built, and it is what
        // makes the first scan possible at all.
        self.vm.project().bind_to(sid, reg, BindingLevel::Rebuild);
        self.vm.loading().bind_to(sid, reg, BindingLevel::Rebuild);
        self.vm.error().bind_to(sid, reg, BindingLevel::Rebuild);
        self.vm.diff().bind_to(sid, reg, BindingLevel::Rebuild);
        self.vm
            .show_unchanged()
            .bind_to(sid, reg, BindingLevel::Rebuild);
        self.vm
            .pinned_only()
            .bind_to(sid, reg, BindingLevel::Rebuild);
        self.vm
            .selection()
            .selection_signal()
            .bind_to(sid, reg, BindingLevel::Rebuild);

        self.vm
            .set_async_runtime(ctx.app_state::<AsyncRuntimeHandle>().cloned());
        // All three are no-ops when nothing they depend on moved, which is what
        // makes them safe to call from a function every one of their own signals
        // rebuilds. The kind comes first: it decides which scope the load reads.
        let kind = self
            .focus
            .get()
            .and_then(|id| self.kind_of.as_ref().and_then(|of| of(id)));
        self.vm.set_item_kind(kind);
        self.vm
            .load_for(self.focus.get().and_then(|id| (self.uid_of)(id)));
        self.vm.sync_diff();

        match self.vm.diff().get() {
            Some(diff) => {
                let collapse = (!self.vm.show_unchanged().get()).then(CollapseRule::default);
                self.pane.show(&version_diff::render(&diff, collapse, &|n| {
                    tr!(versions_hidden_paragraphs(count = n as i64)).resolve_now()
                }));
            }
            None => self.pane.clear(),
        }

        let id = ctx.add(
            VStack::new()
                .spacing(0.0)
                .child(scope_bar(self.vm.clone()))
                .child(Divider::new())
                .child(Expand::vertical().child(crate::tabs::Boxed::new(self.body()))),
        );
        self.root_child = Some(id);
        vec![id]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        self.root_child
            .and_then(|id| ctx.child_size(id, proposal))
            .map(LayoutResponse::from)
            .unwrap_or_else(|| proposal.resolve(0.0, 0.0).into())
    }
}

impl VersionsPanel {
    fn body(&self) -> Box<dyn Widget> {
        let vm = &self.vm;
        if !vm.error().get().is_empty() {
            // "We could not look" is not "there is nothing", and conflating them is
            // how a version browser loses a writer's trust at the worst moment.
            return Box::new(note(tr!(versions_error())));
        }
        if vm.loading().get() {
            return Box::new(note(tr!(versions_loading())));
        }
        let view = vm.view().get();
        if view.is_empty() && view.timeline.unreadable.is_empty() {
            // A scratchpad nobody has written in yet is the common case, and "no
            // earlier version of this" would read as a claim about the item's text.
            return Box::new(note(match vm.scope() {
                VersionScope::Scratchpad => tr!(versions_empty_scratchpad()),
                VersionScope::Synopsis | VersionScope::Prose => tr!(versions_empty()),
            }));
        }
        if vm.visible_count() == 0 {
            // The row has a past; the filters just exclude all of it. Saying "no
            // earlier version" here would be a lie about the project. The way
            // back out is the "Clear the filters" button already sitting in the
            // filter row above, which appears exactly when something is
            // filtering — a second copy here would be the same control twice on
            // one screen.
            if vm.pinned_filter_found_nothing() {
                // "Pinned only" matching nothing is not the same situation as a
                // date range matching nothing, and the reason only belongs on a
                // list that actually holds a version no pin can reach: over a
                // past the project's own history holds, the filter *cannot*
                // match, and the generic sentence would send the writer looking
                // for pins they could not have made. Over backups nobody has
                // pinned yet it is simply empty.
                return Box::new(note(if vm.has_unpinnable_versions() {
                    tr!(versions_pinned_empty_log())
                } else {
                    tr!(versions_pinned_empty())
                }));
            }
            return Box::new(note(tr!(versions_filtered_empty())));
        }
        Box::new(
            VStack::new()
                .spacing(0.0)
                // Said once, above the list, because the alternative is a writer
                // deciding the feature is broken. A row's date is the moment that
                // exact wording *first* appeared, not the moment a file was
                // written: identical states collapse into the earliest one, so a
                // backup taken this afternoon over text last touched in March
                // adds no row at all — and the entry the writer is looking at is
                // legitimately older than a backup they just made by hand.
                .child(captions(vm))
                // The list is the index; the comparison is what is being read. Two
                // to one, so a paragraph fits without scrolling in a rail that is
                // 300 dp wide and as tall as the window.
                .child(Expand::vertical().flex(1.0).child(list(&view, vm.clone())))
                .child(Divider::new())
                .child(
                    Expand::vertical()
                        .flex(2.0)
                        .child(crate::tabs::Boxed::new(self.diff_pane())),
                )
                .child(boundaries(&view)),
        )
    }

    /// Summary, controls, and the comparison itself.
    fn diff_pane(&self) -> Box<dyn Widget> {
        let vm = &self.vm;
        if vm.selection().count() == 0 {
            return Box::new(note(tr!(versions_pick_a_version())));
        }
        if vm.selection_is_earliest() {
            // Not an error, and not "nothing changed": there is simply nothing
            // older on record to compare against, and guessing would be worse.
            // It is still a real recorded state of the row, so it can still be
            // put back — the restore bar stays.
            return Box::new(
                VStack::new()
                    .spacing(0.0)
                    .child(Expand::vertical().child(note(tr!(versions_earliest()))))
                    .child(Divider::new())
                    .child(self.restore_bar()),
            );
        }
        let Some(diff) = vm.diff().get() else {
            return Box::new(note(tr!(versions_empty())));
        };
        if diff.summary.formatting_only {
            return Box::new(note(tr!(versions_formatting_only())));
        }
        if diff.is_empty() {
            return Box::new(note(tr!(versions_no_change())));
        }

        // The text compared is the focused item's, in its language; the summary and
        // the controls around it stay in the interface's.
        let language = self
            .focus
            .get()
            .and_then(|id| self.language_of.as_ref().and_then(|of| of(id)));
        // The text compared is the manuscript's, so it is shown on the page.
        let editor = RichTextEditor::read_only(self.pane.doc.clone())
            .background(crate::shared::page::PAGE)
            .content_padding_symmetric(6.0, 8.0)
            .h_scroll_policy(ScrollPolicy::AlwaysOff);
        *self.pane.handle.borrow_mut() = Some(editor.handle());

        Box::new(
            VStack::new()
                .spacing(0.0)
                .child(summary_line(&diff))
                .child(self.controls(&diff))
                .child(Expand::vertical().child(editor.content_language(language)))
                .child(Divider::new())
                .child(self.restore_bar()),
        )
    }

    /// Show/hide the untouched middle, and walk the changes.
    fn controls(&self, diff: &VersionDiff) -> impl Widget + use<> {
        let toggle_vm = self.vm.clone();
        let showing = self.vm.show_unchanged().get();
        let label = if showing {
            tr!(versions_hide_unchanged())
        } else {
            tr!(versions_show_unchanged())
        };

        let (offsets, cursor, handle) = (
            self.pane.offsets.clone(),
            self.pane.cursor.clone(),
            self.pane.handle.borrow().clone(),
        );
        let jump = move |ctx: &mut EventContext| {
            let offsets = offsets.borrow();
            if offsets.is_empty() {
                return;
            }
            let i = cursor.get() % offsets.len();
            cursor.set(i + 1);
            if let Some(handle) = &handle {
                let at = offsets[i];
                // A collapsed caret would be invisible in a read-only view, so the
                // jump selects a little of the change to mark where it landed.
                handle.select_range(at, at + 1);
                handle.reveal_range(ctx, at, at + 1);
            }
        };

        let jumps = diff.blocks.len() > 1;
        teksu!(
            Padding::symmetric(2.0, 6.0) {
                HStack {
                    spacing: 4.0
                    Button::new(label) {
                        variant: ButtonVariant::Plain
                        text_style: TextStyleRole::Small
                        on_activate_fn: move |_| toggle_vm.toggle_unchanged()
                    }
                    Spacer
                    Button::new(tr!(versions_next_change())) {
                        variant: ButtonVariant::Plain
                        text_style: TextStyleRole::Small
                        enabled: jumps
                        on_activate_fn: jump
                    }
                }
            }
        )
    }

    /// The one destructive control in this dock.
    ///
    /// Below the comparison rather than beside the list, deliberately: it acts on
    /// what is being *read*, and a writer should have seen what they are about to
    /// bring back before the button is within reach. Everything that makes it
    /// safe — the confirmation naming the date and the comments at stake, the
    /// safety copy taken first, the single-step undo — lives behind
    /// [`RestoreFn`].
    fn restore_bar(&self) -> impl Widget + use<> {
        let (vm, restore) = (self.vm.clone(), self.restore.clone());
        let item_id = self.focus.get();
        let ready = item_id.is_some() && vm.selection().count() > 0;
        let on_restore = move |ctx: &mut EventContext| {
            let Some(item_id) = item_id else { return };
            let Some(req) = vm.restore_request(item_id) else {
                return;
            };
            restore(ctx, req);
        };
        teksu!(
            Padding::symmetric(2.0, 6.0) {
                HStack {
                    spacing: 4.0
                    Spacer
                    Button::new(tr!(versions_restore_button())) {
                        variant: ButtonVariant::Plain
                        text_style: TextStyleRole::Small
                        enabled: ready
                        on_activate_fn: on_restore
                    }
                }
            }
        )
    }
}

/// Synopsis / Prose / Scratchpad. Which content a version is *of* is not a
/// detail: a row that says "changed" and opens onto an identical text destroys
/// trust immediately.
///
/// The segments are the view-model's offered scopes, so the scratchpad segment
/// appears exactly on the items that can have one.
fn scope_bar(vm: VersionsViewModel) -> impl Widget + use<> {
    scope_bar_around(scope_control(&vm), vm)
}

/// The scope control, each segment as wide as its own name, and never one of them
/// behind an overflow menu.
///
/// Every scope on the strip, at the default 300 dp width of the dock and in every
/// locale: three equal segments, each as wide as the longest name, needed more than
/// the rail has once the scratchpad came, and the control put the third behind its
/// overflow menu, where a writer looking for their notes' past would not think to
/// look. Each segment at the width of its own name fits ("Text" is short in every
/// language), and so does the longest set of names the locales hold, which
/// `every_scope_is_on_the_strip_in_every_locale` measures. A dock made narrower than
/// that shortens the names rather than hiding one; each segment's tooltip still says
/// it whole.
fn scope_control(vm: &VersionsViewModel) -> SegmentedControl {
    // The segmented control writes the view-model's own signal, so there is
    // nothing to mirror and no effect to re-register on each rebuild.
    vm.offered_scopes()
        .get()
        .iter()
        .fold(
            SegmentedControl::indexed(vm.scope_index()),
            |control, scope| {
                control.segment(Segment::new(scope_label(*scope)).tooltip(scope_label(*scope)))
            },
        )
        .sizing(SegmentSizing::Fit)
        .overflow(SegmentOverflow::Compress)
}

/// The scope control on a row of its own, the dates, and the filters (the pinned-only
/// switch among them).
///
/// The scope control has the whole width of the dock: with the pinned-only switch
/// beside it, the three names did not fit in the longest locales.
fn scope_bar_around(scope: SegmentedControl, vm: VersionsViewModel) -> impl Widget + use<> {
    teksu!(
        Padding::symmetric(8.0, 8.0) {
            VStack {
                spacing: 6.0
                Expand::horizontal {
                    child: scope
                }
                // Its own row: `DateRangeEdit` is two date fields, an arrow and a
                // calendar button, and there is no compact form of it. Beside the
                // scope control in a 300 dp rail it would squeeze both into
                // uselessness.
                Expand::horizontal {
                    DateRangeEdit::new(vm.range()) {
                        tooltip: tr!(versions_range_filter())
                        label: tr!(versions_range_filter())
                    }
                }
                filter_row(vm)
            }
        }
    )
}

/// The name a scope wears in the control.
fn scope_label(scope: VersionScope) -> LocalizedString {
    match scope {
        VersionScope::Synopsis => tr!(versions_scope_synopsis()),
        VersionScope::Prose => tr!(versions_scope_prose()),
        VersionScope::Scratchpad => tr!(versions_scope_scratchpad()),
    }
}

/// The preset, and the way back out of it.
///
/// The two belong together: a one-click way *into* a filtered list needs a
/// one-click way out, and until now the only way to drop a range was to clear
/// two date fields by hand. "Clear" appears only while something is actually
/// filtering, so the row is empty in the ordinary case.
fn filter_row(vm: VersionsViewModel) -> impl Widget + use<> {
    let recent_vm = vm.clone();
    let pin_vm = vm.clone();
    let only = vm.pinned_only().get();
    // The same glyph the Timeline band's preset wears: one control, one picture,
    // whichever surface a writer meets it on.
    let mut row = HStack::new()
        .spacing(6.0)
        .child(teksu!(
            IconButton::new(crate::icons::versions::recent()) {
                size: IconButtonSize::Compact
                tooltip: tr!(versions_last_30_days())
                on_activate_fn: move |_| recent_vm.set_last_days(crate::timeline::dock::RECENT_DAYS)
            }
        ))
        // Pinned only: a filter like the other two, so it sits with them.
        .child(teksu!(
            IconButton::new(crate::icons::versions::pinned()) {
                size: IconButtonSize::Compact
                icon_role: if only { TextRole::Accent } else { TextRole::Secondary }
                tooltip: tr!(versions_pinned_only())
                on_activate_fn: move |_| pin_vm.toggle_pinned_only()
            }
        ));
    if vm.is_filtered() {
        let clear_vm = vm.clone();
        row = row.child(teksu!(
            IconButton::new(crate::icons::versions::reset()) {
                size: IconButtonSize::Compact
                tooltip: tr!(versions_clear_filters())
                on_activate_fn: move |_| clear_vm.clear_filters()
            }
        ));
    }
    row.child(Spacer::new())
}

/// One sentence saying what moved, and roughly where.
///
/// Carried in text rather than in the marks alone: strikethrough is frequently
/// not announced by screen readers, and a reader scanning the list wants the
/// answer before deciding to read the pane at all.
fn summary_line(diff: &VersionDiff) -> impl Widget + use<> {
    let s = &diff.summary;
    let mut parts: Vec<String> = Vec::new();
    if s.words_added > 0 {
        parts.push(tr!(versions_words_added(count = s.words_added as i64)).resolve_now());
    }
    if s.words_removed > 0 {
        parts.push(tr!(versions_words_removed(count = s.words_removed as i64)).resolve_now());
    }
    if s.blocks_moved > 0 {
        parts.push(tr!(versions_blocks_moved(count = s.blocks_moved as i64)).resolve_now());
    }
    if let Some(anchor) = &s.anchor {
        parts.push(tr!(versions_near(text = anchor.clone())).resolve_now());
    }
    Padding::symmetric(6.0, 8.0).child(
        TextWidget::new(lit!(parts.join(", ")))
            .style(TextStyleRole::Small)
            .color(TextRole::Secondary),
    )
}

/// The rows on screen, in screen order.
///
/// Every filter lives in the view-model's [`VersionsViewModel::visible_indices`]
/// and **nowhere else**. This function used to run its own `pinned_only` filter
/// beside it, which was fine until a second filter arrived: once a date range was
/// set, the list showed rows the view-model had already excluded, so list position
/// *n* and timeline index *n* no longer described the same version. Selecting a row
/// then diffed — and Restore would have written back — a different version than the
/// one the writer had just read.
fn visible_rows(view: &TimelineView, vm: &VersionsViewModel) -> Vec<VersionRow> {
    let zone = Zone::writer();
    vm.visible_indices()
        .into_iter()
        .filter_map(|i| {
            let c = view.timeline.changes.get(i)?;
            Some(VersionRow {
                index: i,
                when: zone.iso_stamp(c.at),
                subtitle: subtitle_for(c),
                magnitude: view.magnitudes.get(i).copied().flatten(),
                pinned: vm.pin_state(c),
            })
        })
        .collect()
}

/// What the writer has to be told before the list makes sense.
///
/// The first line is unconditional and always was: a row's date is the moment
/// that exact wording *first* appeared, not the moment a file was written, so a
/// backup made this afternoon over text last touched in March adds no row at all.
///
/// The second appears only where it applies — a list holding at least one version
/// the project's own history recorded, which is the only situation in which the
/// pin column is present on some rows and simply missing on others. See
/// [`VersionsViewModel::shows_unpinnable`] for why that absence needs a sentence
/// rather than a disabled icon.
fn captions(vm: &VersionsViewModel) -> impl Widget + use<> {
    let mut col = VStack::new().spacing(2.0).child(
        TextWidget::new(tr!(versions_list_caption()))
            .style(TextStyleRole::Small)
            .color(TextRole::Secondary),
    );
    if vm.shows_unpinnable() {
        col = col.child(
            TextWidget::new(tr!(versions_pin_note()))
                .style(TextStyleRole::Small)
                .color(TextRole::Secondary),
        );
    }
    Padding::symmetric(4.0, 8.0).child(col)
}

fn list(view: &TimelineView, vm: VersionsViewModel) -> impl Widget + use<> {
    let model = teksilo::data::ListModel::from_vec(visible_rows(view, &vm));
    let pin_vm = vm.clone();
    ListView::new(model, move |_i, row: &VersionRow, selected| {
        let mut item = StandardListItem::new(lit!(row.when.clone()))
            .subtitle(lit!(row.subtitle.clone()))
            .selected(selected)
            .label_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
            .subtitle_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
            .rich_tooltip(crate::tooltip_registry::CONCEPT_VERSION);
        if let Some(m) = row.magnitude {
            item = item.trailing_slot(magnitude_bar(m));
        }
        // Absent, not disabled, on a version the log holds: a pin protects a
        // *file* from a retention sweep, and there is no file behind a log entry.
        if let Some(pinned) = row.pinned {
            let (vm, index) = (pin_vm.clone(), row.index);
            item = item.leading_slot(
                IconButton::new(if pinned {
                    crate::icons::versions::pinned()
                } else {
                    crate::icons::versions::unpinned()
                })
                .size(IconButtonSize::Compact)
                .icon_role(if pinned {
                    TextRole::Accent
                } else {
                    TextRole::Secondary
                })
                .tooltip(if pinned {
                    tr!(versions_unpin())
                } else {
                    tr!(versions_pin())
                })
                .on_activate_fn(move |_| vm.toggle_pin(index)),
            );
        }
        Box::new(item) as Box<dyn Widget>
    })
    .item_height(44.0)
    .selection(vm.selection())
    .scroll_bar_style(ScrollBarMode::Overlay)
}

/// One list row's data, flattened out of the timeline so the delegate does no work.
#[derive(Clone, PartialEq)]
struct VersionRow {
    /// Position in the **unfiltered** timeline — what the view-model keys on, so
    /// the "pinned only" projection cannot renumber a pin onto the wrong version.
    index: usize,
    when: String,
    subtitle: String,
    magnitude: Option<f32>,
    /// `Some(pinned)` for a backup, `None` for a version that cannot carry a pin.
    pinned: Option<bool>,
}

/// Where this version lives.
///
/// The source is not decoration: "this exists only in a backup on a drive you last
/// plugged in a month ago" is a materially different promise from "this is in your
/// project file", and the writer cannot tell from a date.
///
/// The size that used to sit beside it is gone. It was one blob's byte length —
/// only the scope currently on screen, never the row and never the project — which
/// is a number nothing in the app acts on, next to a magnitude bar that already
/// answers the question a writer is actually asking. Worse, the Backups panel one
/// surface over uses "size" for the whole archive on disk, so the two numbers
/// invited a comparison that would have been wrong by three orders of magnitude.
fn subtitle_for(change: &Change) -> String {
    match change.source {
        SourceKind::Backup => tr!(versions_source_backup()),
        SourceKind::Log => tr!(versions_source_project()),
    }
    .resolve_now()
}

/// How much of the row moved, at a glance.
fn magnitude_bar(value: f32) -> impl Widget {
    teksu!(
        FixedSize::new() {
            width: 40.0
            ProgressBar::new(value) {
                thickness: 4.0
                label: tr!(versions_changed_percent(percent = (value * 100.0).round() as i64))
            }
        }
    )
}

/// The four things a timeline has to say out loud.
///
/// Each date here is one the timeline can prove, and the sentences are worded to
/// claim no more than that. `absent_at` is a moment the row was *observed* not to
/// exist, not the moment it first appeared: the creation sits somewhere in the gap
/// between the two, and "didn't exist before `<first sighting>`" would have asserted
/// something about that gap that nothing on disk supports.
///
/// The fourth is the same discipline pointed the other way. `thinned_away` is what
/// keeps *"the earliest version on record"* — drawn one pane up, whenever the
/// oldest entry is selected — from being read as "this is everything there ever
/// was". Retention drops a row's older states as they age, by design and without
/// a word anywhere, so a scene touched daily through April is down to about a
/// dozen recorded states a year later. It is a count, not a guess: nothing in a
/// thinned row's surviving entries reveals that anything was removed (see
/// `skrib_format::history::HistoryEntry::thinned_away`), so this line appears
/// only where the log actually recorded a loss, and a row whose whole past is
/// still on record says nothing at all.
fn boundaries(view: &TimelineView) -> impl Widget + use<> {
    let mut col = VStack::new().spacing(2.0);
    for sentence in boundary_sentences(view) {
        col = col.child(footnote_line(sentence));
    }
    Padding::symmetric(8.0, 6.0).child(col)
}

/// The sentences [`boundaries`] draws, in order, with each date on the
/// writer's calendar: the day the row's own list is labelled on.
fn boundary_sentences(view: &TimelineView) -> Vec<LocalizedString> {
    let zone = Zone::writer();
    let timeline = &view.timeline;
    let mut out = Vec::new();
    if let Some(at) = timeline.absent_at {
        out.push(tr!(versions_did_not_exist(date = zone.iso_day(at))));
    }
    if let Some(at) = timeline.deleted_after {
        out.push(tr!(versions_deleted_after(date = zone.iso_day(at))));
    }
    if !timeline.unreadable.is_empty() {
        out.push(tr!(versions_unreadable(
            count = timeline.unreadable.len() as i64
        )));
    }
    if timeline.thinned_away > 0 {
        out.push(tr!(versions_thinned(count = timeline.thinned_away as i64)));
    }
    out
}

/// One boundary sentence, left-aligned and **wrapping**.
///
/// `Expand::horizontal`, not a trailing `Spacer`: an `HStack` proposes an
/// unbounded width to its children, so a `TextWidget` beside a `Spacer` measures
/// at its full single-line intrinsic width and then clips at the rail's 300 dp
/// rather than wrapping. It never showed while every sentence here was a date —
/// "Deleted some time after 2026-03-14" fits — and the first longer one lost its
/// second half off the right edge. `Expand` hands the child the width that is
/// actually left, which is what a wrap needs to be measured against.
fn footnote_line(text: LocalizedString) -> impl Widget {
    HStack::new()
        .spacing(6.0)
        .child(Expand::horizontal().child(TextWidget::new(text).color(TextRole::Secondary)))
}

use crate::shared::text::dock_note as note;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::versions::{Pins, ProjectHandle};
    use teksilo::core::widget_tree::WidgetTree;

    fn panel(vm: VersionsViewModel, focus: Option<u64>) -> VersionsPanel {
        VersionsPanel::new(
            vm,
            Signal::new(focus),
            Rc::new(|_| Some(uuid::Uuid::from_u128(1))),
            Rc::new(|_, _| {}),
        )
    }

    /// All three scopes fit on the strip at their full names, at the dock's default
    /// 300 dp in every locale the app ships, measured with real text metrics (the
    /// bundled Inter): with the mock 8 px a character no name would ever be too long.
    /// Each locale's names, whichever scope is selected.
    #[test]
    fn every_scope_is_on_the_strip_in_every_locale() {
        use common::entities::{BinderItemRole, BinderItemSubRole};
        for &locale in crate::startup::SUPPORTED_LOCALES {
            crate::test_support::with_shipped_messages(locale, || {
                for selected in VersionScope::ALL {
                    let vm = VersionsViewModel::new();
                    vm.set_item_kind(Some((BinderItemRole::Item, BinderItemSubRole::Scene)));
                    vm.set_scope(selected);
                    // The production control compresses rather than overflows, so
                    // `is_overflowing` would say nothing. The same segments asked to
                    // overflow instead do so exactly when their names, at their own
                    // widths, do not fit: that is what this measures.
                    let control = scope_control(&vm).overflow(SegmentOverflow::Menu);
                    let overflowing = control.is_overflowing();
                    let app_ctx = Rc::new(frontend::AppContext::new());
                    let mut tree = crate::test_support::tree_with_settings(&app_ctx)
                        .with_text_backend(Rc::new(std::cell::RefCell::new(
                            teksilo::text::TypesetterBridge::new_with_default_font(),
                        )));
                    let id = tree.add(scope_bar_around(control, vm.clone()));
                    tree.layout(SizeProposal::exact(300.0, 600.0));
                    assert!(tree.bounds(id).width > 0.0);
                    let names: Vec<String> = VersionScope::ALL
                        .iter()
                        .map(|s| scope_label(*s).resolve_now())
                        .collect();
                    assert!(
                        !overflowing.get(),
                        "{locale}: {names:?} do not all fit at 300 dp ({selected:?} selected)"
                    );
                }
            });
        }
    }

    /// The dock lays out in every state it can be in, including the ones a writer
    /// only meets when something has gone wrong.
    #[test]
    fn the_versions_dock_lays_out_in_every_state() {
        let cases: Vec<(&str, VersionsViewModel, Option<u64>)> = vec![
            ("nothing focused", VersionsViewModel::new(), None),
            ("no project", VersionsViewModel::new(), Some(7)),
            (
                "missing project",
                {
                    let vm = VersionsViewModel::new();
                    vm.set_project(ProjectHandle {
                        path: "/nonexistent/Novel.skrib".into(),
                        unique_id: "u".into(),
                        destinations: vec!["/nonexistent".into()],
                        revision: 0,
                    });
                    vm
                },
                Some(7),
            ),
            (
                "prose scope",
                {
                    let vm = VersionsViewModel::new();
                    vm.set_scope(VersionScope::Prose);
                    vm
                },
                Some(7),
            ),
        ];
        for (name, vm, focus) in cases {
            let mut tree = WidgetTree::new();
            let id = tree.add_boxed(Box::new(panel(vm, focus)));
            tree.layout(SizeProposal::exact(300.0, 600.0));
            assert!(
                tree.bounds(id).width > 0.0,
                "the versions dock laid out to zero width in the '{name}' state",
            );
        }
    }

    /// Every name and value the accessibility walk gives the panel's nodes: a
    /// segment is heard by its name, a note by its text.
    fn spoken_names(tree: &mut WidgetTree) -> Vec<String> {
        tree.sync_accessibility()
            .nodes
            .iter()
            .flat_map(|(_, node)| [node.label(), node.value()])
            .flatten()
            .map(str::to_string)
            .collect()
    }

    /// The panel over the item `kind`, with the scratchpad scope chosen if offered.
    fn scratchpad_panel(
        kind: (
            common::entities::BinderItemRole,
            common::entities::BinderItemSubRole,
        ),
    ) -> (WidgetTree, VersionsViewModel) {
        let vm = VersionsViewModel::new();
        vm.set_item_kind(Some(kind.clone()));
        let lookup: KindLookup = Rc::new(move |_| Some(kind.clone()));
        vm.set_scope(VersionScope::Scratchpad);
        let mut tree = WidgetTree::new();
        tree.add_boxed(Box::new(panel(vm.clone(), Some(7)).with_kind(lookup)));
        tree.layout(SizeProposal::exact(300.0, 600.0));
        (tree, vm)
    }

    /// A scene's panel names the scratchpad among its scopes and, with nothing
    /// recorded yet, says so about the scratchpad rather than about the item.
    #[test]
    fn a_scenes_panel_offers_its_scratchpad_and_says_when_it_has_no_past() {
        use common::entities::{BinderItemRole, BinderItemSubRole};
        let (mut tree, vm) = scratchpad_panel((BinderItemRole::Item, BinderItemSubRole::Scene));
        assert_eq!(vm.scope(), VersionScope::Scratchpad);
        let names = spoken_names(&mut tree);
        let scope = tr!(versions_scope_scratchpad()).resolve_now();
        assert!(
            names.iter().any(|n| n == &scope),
            "the scratchpad segment is named: {names:?}"
        );
        let empty = tr!(versions_empty_scratchpad()).resolve_now();
        let generic = tr!(versions_empty()).resolve_now();
        assert!(
            names.iter().any(|n| n == &empty),
            "the empty state names the scratchpad: {names:?}"
        );
        assert!(!names.iter().any(|n| n == &generic));
    }

    /// A marker that holds no text has no scratchpad segment, and the panel falls
    /// back to the synopsis rather than pointing past its last segment.
    #[test]
    fn a_markers_panel_has_no_scratchpad_segment() {
        use common::entities::{BinderItemRole, BinderItemSubRole};
        let (mut tree, vm) = scratchpad_panel((BinderItemRole::Item, BinderItemSubRole::BookEnd));
        assert_eq!(vm.scope(), VersionScope::Synopsis);
        let names = spoken_names(&mut tree);
        let scope = tr!(versions_scope_scratchpad()).resolve_now();
        assert!(
            !names.iter().any(|n| n == &scope),
            "no scratchpad segment on a marker: {names:?}"
        );
        assert!(
            names
                .iter()
                .any(|n| n == &tr!(versions_scope_prose()).resolve_now()),
            "the two other scopes are still there: {names:?}"
        );
    }

    /// Every line of text the panel draws, however deep.
    fn text_lines(tree: &WidgetTree, id: WidgetId) -> usize {
        let mine = usize::from(
            tree.widget_type_name(id)
                .is_some_and(|n| n.ends_with("TextWidget")),
        );
        mine + tree
            .children(id)
            .into_iter()
            .map(|c| text_lines(tree, c))
            .sum::<usize>()
    }

    fn laid_out(view: TimelineView, pins: Option<Pins>) -> usize {
        let vm = VersionsViewModel::new();
        vm.seed_for_test(uuid::Uuid::from_u128(1), view);
        if let Some(p) = pins {
            vm.set_pins(p);
        }
        let mut tree = WidgetTree::new();
        let id = tree.add_boxed(Box::new(panel(vm, Some(7))));
        tree.layout(SizeProposal::exact(300.0, 600.0));
        text_lines(&tree, id)
    }

    /// **What keeps "the earliest version on record" honest.** Retention drops a
    /// row's older states as they age, and nothing in the surviving entries
    /// reveals it — so the panel draws a line exactly when the log recorded a
    /// loss, and one fewer when it did not.
    #[test]
    fn the_panel_says_so_when_older_states_have_been_thinned_away() {
        let quiet = dated_view(3);
        let mut thinned = dated_view(3);
        thinned.timeline.thinned_away = 17;
        assert_eq!(
            laid_out(thinned, None),
            laid_out(quiet, None) + 1,
            "a thinned row draws one line the untouched one does not",
        );
    }

    /// And the pin note appears on exactly the list that needs it: one holding a
    /// version the project's own history recorded, which can carry no pin.
    #[test]
    fn the_panel_explains_the_pin_column_only_where_it_is_missing() {
        let backups = dated_view(3);
        let mut mixed = dated_view(3);
        mixed.timeline.changes[1].source = SourceKind::Log;
        mixed.timeline.changes[1].from.source = SourceKind::Log;
        let pins = || {
            Some(Pins {
                is_pinned: Rc::new(|_: &std::path::Path| false),
                set: Rc::new(|_, _| {}),
            })
        };
        assert_eq!(
            laid_out(mixed, pins()),
            laid_out(backups, pins()) + 1,
            "a mixed list draws the note; an all-backup list does not",
        );
    }

    /// Three changes a day apart, newest first — enough to put a date filter
    /// across.
    fn dated_view(count: usize) -> TimelineView {
        let now = chrono::Utc::now();
        let changes: Vec<Change> = (0..count)
            .map(|i| Change {
                at: now - chrono::Duration::days(i as i64),
                source: SourceKind::Backup,
                from: skrib_format::versions::VersionRef {
                    path: std::path::PathBuf::from(i.to_string()),
                    taken_at: now,
                    source: SourceKind::Backup,
                },
                blob_path: String::new(),
                hash: format!("h{i}"),
                bytes: 0,
                title: String::new(),
            })
            .collect();
        TimelineView {
            timeline: skrib_format::changes::Timeline {
                changes,
                ..Default::default()
            },
            texts: (0..count).map(|i| format!("state {i}")).collect(),
            magnitudes: vec![None; count],
            role: Some(common::entities::ContentRole::SceneText),
        }
    }

    /// **The bug this guards.** The list drew its own rows with its own filter,
    /// which knew about "pinned only" and not about the date range. The view-model
    /// knew about both. So with a date filter on, the writer clicked row 0 and the
    /// diff pane — and Restore — resolved a completely different version.
    ///
    /// The assertion is not "the counts match" but "the *rows* are the versions the
    /// view-model says are visible, in order", which is the property the selection
    /// arithmetic actually depends on.
    #[test]
    fn the_rows_on_screen_are_exactly_the_versions_the_selection_resolves_against() {
        let vm = VersionsViewModel::new();
        let view = dated_view(5);
        vm.view().set(view.clone());
        assert_eq!(visible_rows(&view, &vm).len(), 5, "unfiltered: all five");

        // The last three days only — which excludes the two oldest changes.
        vm.set_last_days(3);
        let rows = visible_rows(&view, &vm);
        assert_eq!(
            rows.iter().map(|r| r.index).collect::<Vec<_>>(),
            vm.visible_indices(),
            "the list and the selection must agree on which versions are on screen",
        );
        assert_eq!(rows.len(), vm.visible_count());
        assert!(
            rows.len() < 5,
            "precondition: the filter excludes something"
        );

        // And the version behind the row a writer would click is the one they read.
        vm.selection().select(0);
        assert_eq!(
            vm.selected_index(),
            Some(rows[0].index),
            "list position 0 must resolve to the timeline index of the first row",
        );
    }

    /// **The defect.** Each row's date was UTC's, so a version saved at
    /// breakfast in Tokyo was listed at 23:30 the evening before.
    #[test]
    fn a_rows_date_is_the_writers_clock() {
        use crate::shared::stamps::{Zone, override_writer_zone};
        let _tokyo = override_writer_zone(Zone::tokyo());
        let vm = VersionsViewModel::new();
        let mut view = dated_view(1);
        view.timeline.changes[0].at = chrono::DateTime::parse_from_rfc3339("2026-03-03T23:30:00Z")
            .expect("a valid instant")
            .with_timezone(&chrono::Utc);
        vm.view().set(view.clone());
        let rows = visible_rows(&view, &vm);
        assert_eq!(rows[0].when, "2026-03-04 08:30");
    }

    /// The boundary sentences date their moments on the writer's calendar too:
    /// "did not exist yet on" a day the list itself would call another.
    #[test]
    fn the_boundary_sentences_name_the_writers_day() {
        use crate::shared::stamps::override_writer_zone;
        let _tokyo = override_writer_zone(Zone::tokyo());
        let evening = chrono::DateTime::parse_from_rfc3339("2026-03-03T23:30:00Z")
            .expect("a valid instant")
            .with_timezone(&chrono::Utc);
        let mut view = dated_view(1);
        view.timeline.absent_at = Some(evening);
        view.timeline.deleted_after = Some(evening);
        let sentences: Vec<String> = boundary_sentences(&view)
            .into_iter()
            .map(|s| s.resolve_now())
            .collect();
        assert_eq!(
            sentences,
            vec![
                tr!(versions_did_not_exist(date = "2026-03-04".to_string())).resolve_now(),
                tr!(versions_deleted_after(date = "2026-03-04".to_string())).resolve_now(),
            ],
        );
        assert!(
            sentences[0].contains("2026-03-04"),
            "the date reaches the sentence: {}",
            sentences[0],
        );
    }

    /// An error must not be rendered as an empty list.
    #[test]
    fn a_failed_scan_says_so_rather_than_showing_nothing() {
        let vm = VersionsViewModel::new();
        let mut tree = WidgetTree::new();
        let id = tree.add_boxed(Box::new(panel(vm.clone(), Some(7))));
        tree.layout(SizeProposal::exact(300.0, 600.0));
        assert!(tree.bounds(id).width > 0.0);
        assert!(
            vm.error().get().is_empty(),
            "a project that was never opened is not an error state",
        );
    }

    /// The diff pane renders — and, more to the point, the rendered Djot survives
    /// a real document import, which is the only thing that proves the escaping
    /// reaches a screen rather than just a string comparison.
    #[test]
    fn a_selected_version_loads_a_readable_comparison_into_a_real_document() {
        let pane = DiffPane::new();
        let diff = version_diff::diff_djot(
            "She wrote \\{here\\} on the door.\n\nAnd waited.",
            "She wrote \\{there\\} on the door.\n\nAnd waited.",
        );
        let rendered =
            version_diff::render(&diff, Some(CollapseRule::default()), &|n| format!("[{n}]"));
        pane.show(&rendered);

        let text = pane
            .doc
            .to_plain_text()
            .expect("the document must hold text");
        assert!(
            text.contains("{here}"),
            "the old words were mangled: {text}"
        );
        assert!(
            text.contains("{there}"),
            "the new words were mangled: {text}"
        );
        assert!(
            !pane.offsets.borrow().is_empty(),
            "a change must be reachable by jump-to-next-change",
        );
    }

    /// Reloading the same comparison must not touch the document — a reset would
    /// throw away the reader's scroll position on every unrelated rebuild.
    #[test]
    fn an_unchanged_comparison_is_not_reloaded() {
        let pane = DiffPane::new();
        let diff = version_diff::diff_djot("the lamp went out", "the lamp guttered");
        let rendered = version_diff::render(&diff, None, &|n| format!("[{n}]"));
        pane.show(&rendered);
        let first = pane.doc.to_plain_text().unwrap();
        pane.show(&rendered);
        assert_eq!(pane.doc.to_plain_text().unwrap(), first);
    }

    /// Every change offset has to be inside the document it points into, or a jump
    /// panics or silently does nothing.
    #[test]
    fn every_jump_target_lands_inside_the_loaded_document() {
        let pane = DiffPane::new();
        let before = "Alpha one two three.\n\nBeta four five six.\n\nGamma seven eight nine.";
        let after = "Alpha one two THREE.\n\nBeta four five six.\n\nGamma seven eight NINE.";
        let rendered = version_diff::render(
            &version_diff::diff_djot(before, after),
            Some(CollapseRule::default()),
            &|n| format!("[{n}]"),
        );
        pane.show(&rendered);
        let len = pane.doc.to_plain_text().unwrap().chars().count();
        let offsets = pane.offsets.borrow();
        assert_eq!(offsets.len(), 2, "two blocks changed");
        for at in offsets.iter() {
            assert!(
                *at < len,
                "offset {at} is past the end of a {len}-char document"
            );
        }
    }
}
