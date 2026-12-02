// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `OutlineViewModel` — the binder/outline dock: its tree, its selection, and its
//! visibility. Visibility is *delegated* to the `DockingModel` (which is itself a
//! cloneable model handle); the view-model adds no visibility state of its own —
//! it only binds the dock id + side and speaks Skribisto vocabulary.
//!
//! Single-instance live state: owns the `DockingModel` and the tree model.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use teksilo::data::{DropPosition, KeyedSelectionModel, SelectionMode};
use teksilo::prelude::*; // EventContext, Signal, tr!
use teksilo::widgets::{DockOpenLocation, DockSide, DockWidgetId, DockingModel, InputDialog};

use frontend::AppContext;
use frontend::commands::{
    binder_commands, binder_item_commands, binder_item_management_commands,
    trash_management_commands, undo_redo_commands, work_commands,
};
use frontend::common::direct_access::binder::BinderRelationshipField;
use frontend::common::direct_access::work::WorkRelationshipField;
use frontend::common::entities::{BinderItemRole, BinderItemSubRole, ContentRole};
use frontend::direct_access::{CreateBinderDto, CreateBinderItemDto};

use frontend::binder_item_management::{
    ClearTitlesDto, DuplicateDto, MoveDto, MovePlace, SetDescendantsBooksDto,
    SetDescendantsDictLanguageDto, SetDescendantsExportableDto,
};
use frontend::trash_management::TrashSelectionDto;

use skribisto_compiler::headings;
use skribisto_model::{PromoteTarget, Recommendation, Relation, SubRoleExt};

use crate::app_ids::AppIds;
use crate::binder::inline_rename::{self, InlineRename};
use crate::binder::placement;
use crate::models::{BinderBinderItemsTreeModel, BinderTreeKey, CommitMove, TreeFilters};
use crate::shared::binder_ops::{self, update_item_dto};
use crate::singles::{SingleBinder, SingleBinderItem};

#[derive(Clone)]
pub struct OutlineViewModel {
    app_ctx: Rc<AppContext>,
    model: BinderBinderItemsTreeModel,
    selection: KeyedSelectionModel<BinderTreeKey>,
    docking: DockingModel,
    dock_id: DockWidgetId,
    /// The app's id-only global state (root/work/work-info/undo-stack ids).
    /// Binder-tree mutations run on `ids.stack_id` so one Ctrl+Z history reverses
    /// them all; shared by clone with `EditorsViewModel` and the singles.
    ids: AppIds,
    /// Reactive read handles (Layer A) re-pointed to fetch the current state of
    /// the item/binder a mutation is about to update — replacing ad-hoc `get_*`.
    item_probe: SingleBinderItem,
    binder_probe: SingleBinder,
    /// The binder-switcher + search filter signals, shared (by clone) with the
    /// tree model, which observes them and re-sources itself on change.
    filters: TreeFilters,
    /// The row being renamed in place, and what its field holds. See
    /// [`crate::binder::inline_rename`].
    rename: InlineRename,
}

// The visibility / reveal / action methods are the feature's public API
// (callable from menus, shortcuts, other view-models); wired incrementally, so
// not every one has a caller yet.
#[allow(dead_code)]
impl OutlineViewModel {
    pub fn new(
        app_ctx: Rc<AppContext>,
        ids: AppIds,
        model: BinderBinderItemsTreeModel,
        docking: DockingModel,
        dock_id: DockWidgetId,
        filters: TreeFilters,
    ) -> Self {
        let vm = Self {
            item_probe: SingleBinderItem::new(app_ctx.clone()),
            binder_probe: SingleBinder::new(app_ctx.clone()),
            app_ctx,
            model,
            // Multi: Ctrl/Shift-click, Shift+arrow and Ctrl+A extend the set;
            // the batch actions (trash/duplicate/indent) already act on the
            // whole selection and `reload`'s `prune_missing` handles a multi-set.
            selection: KeyedSelectionModel::new(SelectionMode::Multi),
            docking,
            dock_id,
            ids,
            filters,
            rename: InlineRename::new(),
        };
        vm.install_reorder();
        vm
    }

    /// The current `BinderItem` DTO, read through the reactive single (Layer A) —
    /// the source of truth when a tree mutation builds its update.
    fn item_dto(&self, id: u64) -> Option<frontend::direct_access::BinderItemDto> {
        self.item_probe.set_id(Some(id));
        self.item_probe.dto()
    }

    /// The current `Binder` DTO, read through the reactive single (Layer A).
    fn binder_dto(&self, id: u64) -> Option<frontend::direct_access::BinderDto> {
        self.binder_probe.set_id(Some(id));
        self.binder_probe.dto()
    }

    /// Build the outline view-model with its standard leading-dock presentation
    /// (280 px side + 48 px activity rail). The single place that knows the
    /// outline's dock geometry — so `App` and the title-bar menu share one
    /// handle without either re-stating layout constants.
    pub fn new_default(app_ctx: Rc<AppContext>, ids: AppIds) -> Self {
        // The switcher/search filter signals — the single source of truth, shared
        // (by clone) into the tree model and read back by the header widgets.
        let filters = TreeFilters {
            binder: Signal::new(None),
            query: Signal::new(String::new()),
            match_counts: Signal::new((0, 0)),
            all_binders: Signal::new(false),
        };
        let model =
            BinderBinderItemsTreeModel::new(app_ctx.clone(), ids.work_id.clone(), filters.clone());
        let docking = DockingModel::new();
        docking.set_side_size(DockSide::Leading, 280.0);
        // A non-zero rail thickness switches the leading side to Rail
        // presentation (a `DockActivityBar` icon rail); the layout sizes the
        // rail from the `DockRail` config.
        docking.set_side_rail(DockSide::Leading, 48.0);
        // A *stable* id (not `fresh()`) so the per-work dock-layout restore can
        // match this dock across launches — see `crate::docks` module docs.
        Self::new(
            app_ctx,
            ids,
            model,
            docking,
            DockWidgetId::from_raw(crate::docks::OUTLINE_DOCK_ID),
            filters,
        )
    }

    /// Inject the model's drag-reorder closure. **Cycle-safety:** it captures
    /// only `app_ctx` + the `stack_id` signal and calls the free `apply_move`
    /// helper — NOT `self` (capturing the vm would form model → closure → vm →
    /// model, the `Rc` cycle the designer deliberately avoids).
    fn install_reorder(&self) {
        let app_ctx = self.app_ctx.clone();
        let stack_id = self.ids.stack_id.clone();
        // Capture the uid → id **map**, never the model: the slice owns this closure, so
        // capturing the model would capture the slice that owns it and leak the tree.
        let ids_by_uid = self.model.ids_by_uid();
        let commit: CommitMove = Rc::new(move |dragged, target, place| {
            let map = ids_by_uid.borrow();
            let (Some(&item_id), Some(&target_id)) = (map.get(&dragged), map.get(&target)) else {
                return false; // a row that left the tree between drag-start and drop
            };
            let target_is_binder = matches!(target, BinderTreeKey::Binder(_));
            drop(map);
            apply_move(
                &app_ctx,
                stack_id.get(),
                item_id,
                target_id,
                target_is_binder,
                place,
            )
            .is_ok()
        });
        self.model.set_reorder(commit);
    }

    // ── handles for wiring the widgets / layout ──
    /// The `TreeDataSource` to hand to `TreeView::from_source_keyed`.
    pub fn model(&self) -> BinderBinderItemsTreeModel {
        self.model.clone()
    }
    /// The live store id behind an **item** key — `None` for a binder key, or for a row
    /// that has left the tree. Every command site goes through here, because a durable
    /// key names a row rather than an id and the row may be gone.
    pub fn item_id_of(&self, key: BinderTreeKey) -> Option<u64> {
        self.model.item_id_of(&key)
    }

    /// The key addressing a live item id — for callers that arrive holding an id (an
    /// intent payload, a freshly created row) rather than a key.
    pub fn key_for_item(&self, item_id: u64) -> Option<BinderTreeKey> {
        self.model.key_for_item(item_id)
    }

    /// The key addressing a live binder id.
    pub fn key_for_binder(&self, binder_id: u64) -> Option<BinderTreeKey> {
        self.model.key_for_binder(binder_id)
    }

    pub fn selection(&self) -> KeyedSelectionModel<BinderTreeKey> {
        self.selection.clone()
    }
    pub fn selection_signal(&self) -> Signal<HashSet<BinderTreeKey>> {
        self.selection.selection_signal()
    }
    pub fn docking(&self) -> DockingModel {
        self.docking.clone()
    }
    pub fn dock_id(&self) -> DockWidgetId {
        self.dock_id
    }

    // ── binder switcher + search filters (shared with the tree model) ──
    /// Binder display scope — `None` = all binders, `Some(id)` = that binder.
    /// Bind the switcher label to it; the tree model re-sources on change.
    pub fn binder_filter_signal(&self) -> Signal<Option<u64>> {
        self.filters.binder.clone()
    }
    /// The live text-search query — hand a clone to `SearchField::new`.
    pub fn search_query_signal(&self) -> Signal<String> {
        self.filters.query.clone()
    }
    /// Search scope toggle — `false` = current binder, `true` = all binders.
    pub fn search_all_signal(&self) -> Signal<bool> {
        self.filters.all_binders.clone()
    }
    /// Switch the displayed binder (the tree model observes this and re-sources).
    pub fn set_binder_filter(&self, binder: Option<u64>) {
        self.filters.binder.set(binder);
    }
    /// The open Work id — for models that key on it (e.g. the binder list).
    pub fn work_id_signal(&self) -> Signal<Option<u64>> {
        self.ids.work_id.clone()
    }
    /// Clear the text search (e.g. on project load).
    pub fn clear_search(&self) {
        self.filters.query.set(String::new());
    }

    /// `(matched, total)` item rows under the active filter — see
    /// [`TreeFilters::match_counts`]. Bind it to show what the filter is doing.
    pub fn match_counts_signal(&self) -> Signal<(usize, usize)> {
        self.filters.match_counts.clone()
    }

    /// Whether a text filter is currently narrowing the tree.
    ///
    /// The one thing the dock cannot see for itself: the search field lives in a popover,
    /// so once dismissed there is nothing on screen to distinguish "filtered to nothing"
    /// from "this project is empty".
    pub fn is_filtering(&self) -> bool {
        !self.filters.query.get().trim().is_empty()
    }

    /// Resolve a tree key to its `(item_id, title)` (binder rows: `item_id` None).
    pub fn node_item(&self, key: BinderTreeKey) -> Option<(Option<u64>, String)> {
        self.model.node_of(&key)
    }

    /// The first selected **item** row's `(item_id, title)`, if the selection is
    /// an item (not a binder root). Backs the outline's "Open to the Side"
    /// keyboard shortcut.
    ///
    /// `None` while a row is renamed in place: the shortcut is scoped to the binder,
    /// the field is inside it, and Ctrl+Enter typed in the field is not a request to
    /// open the row.
    pub fn selected_item(&self) -> Option<(u64, String)> {
        if self.renaming().is_some() {
            return None;
        }
        let key = self.selection.selected_keys().first().copied()?;
        match self.node_item(key)? {
            (Some(item_id), title) => Some((item_id, title)),
            _ => None,
        }
    }

    // ── visibility: pure delegation to the DockingModel ──
    //
    // The outline lives on a *rail* side, so "visible" means the side panel is
    // shown (the rail itself persists) — i.e. side visibility, the same concept
    // the activity-rail's click-to-hide drives. We toggle/reflect side
    // visibility, NOT dock open/close (which would add/remove the rail icon).

    /// Show the outline panel.
    pub fn show(&self) {
        self.docking.set_side_visible(DockSide::Leading, true);
    }
    /// Hide the outline panel (the rail stays).
    pub fn hide(&self) {
        self.docking.set_side_visible(DockSide::Leading, false);
    }
    /// Flip the outline panel's visibility.
    pub fn toggle(&self) {
        let visible = self.docking.is_side_visible(DockSide::Leading);
        self.docking.set_side_visible(DockSide::Leading, !visible);
    }
    /// Reactive shown/hidden state — bind a menu check or toolbar toggle to this.
    /// Reflects the side's visibility (also flips when the rail hides the side).
    pub fn is_visible(&self) -> Signal<bool> {
        self.docking.side_visible_signal(DockSide::Leading)
    }

    /// Register the outline dock on its side (called once, at layout build).
    pub fn open_in_layout(&self) {
        self.docking
            .open_dock(self.dock_id, DockOpenLocation::side(DockSide::Leading));
    }

    /// Rebuild the tree from the backend (e.g. on project load), pruning a
    /// now-stale selection (a trashed item drops out of the tree).
    pub fn reload(&self) {
        self.model.reload();
        let model = self.model.clone();
        self.selection.prune_missing(move |k| model.contains(k));
    }

    /// Bring the binder forward AND select a row ("reveal in outline").
    ///
    /// The binder itself, not merely the left side: the side holds five panels, and
    /// showing it with Search or the Trash in front selected a row in a panel nobody
    /// could see.
    ///
    /// Expands the row's ancestors first: selecting a row inside a collapsed
    /// parent moves an invisible cursor, which reads to the writer as nothing
    /// having happened at all.
    pub fn reveal_item(&self, key: BinderTreeKey) {
        self.docking.reveal_dock(self.dock_id);
        self.select_in_place(key);
    }

    /// Expand a row's ancestors and select it, **without** bringing the outline
    /// forward — the half of [`Self::reveal_item`] that a create wants.
    ///
    /// Creation is not always an outline gesture: the same `AppIntent::NewItem`
    /// path serves the Corkboard and Overview header buttons, and popping the
    /// outline dock open because the writer added a scene from the corkboard is
    /// an interruption they did not ask for. Expanding and selecting is enough —
    /// if the outline is on screen, the new row is visible in it; if it is not,
    /// nothing forces it into view.
    pub fn select_in_place(&self, key: BinderTreeKey) {
        self.model.expand_ancestors(&key);
        self.selection.select(key);
    }

    // ── undo stack (one per loaded Work) ──

    /// Create the per-`Work` undo stack. Call on `LoadWork`.
    pub fn init_stack(&self) {
        self.ids.open_stack(&self.app_ctx);
    }
    fn stack(&self) -> Option<u64> {
        self.ids.stack_id.get()
    }
    /// The shared undo-stack signal, handed to `EditorsViewModel` so editor
    /// write-back lands on the same Ctrl+Z history as tree edits.
    pub fn stack_id_signal(&self) -> Signal<Option<u64>> {
        self.ids.stack_id.clone()
    }
    /// The app's id-only global state (shared by clone), handed to
    /// `EditorsViewModel` so its tabs (esp. the manuscript streams) can reach
    /// `work_id`/`stack_id`.
    pub fn ids(&self) -> AppIds {
        self.ids.clone()
    }

    /// Subscribe the tree to backend structural events so it re-sources on any
    /// mutation, whoever caused it (a manuscript stream, import, etc.) — not
    /// just the outline's own commands. Call once from `App::build`.
    pub fn wire(&self, ctx: &mut BuildContext) {
        self.model.wire(ctx);
    }

    // ── actions (each: backend command on the undo stack, then reload) ──

    /// The shared create tail: build the DTO and run the undoable create command,
    /// then reload, reveal what was just made, and hand back its store id.
    ///
    /// `title` is passed in already resolved rather than derived from `role` here:
    /// the caller knows the logical `CreateType` (Chapter, Scene, Note…), which
    /// `role` alone cannot recover — `Folder` covers books, parts, chapters and note
    /// folders alike. See [`crate::binder::create_labels::initial_title`], which is
    /// also where a structural row's title comes back **empty** on purpose.
    ///
    /// Revealing is not cosmetic. Creating the *first* child of a container puts the
    /// new row under a parent that, having had no children, has never been expanded —
    /// so without this the write succeeds and the writer sees nothing happen.
    ///
    /// The id is what lets the story-bible entry vocabulary item open a
    /// configuration step on the row it just made; every other caller discards it.
    fn create_item_at_returning_id(
        &self,
        binder: u64,
        index: usize,
        indent: i64,
        role: BinderItemRole,
        sub_role: BinderItemSubRole,
        title: String,
    ) -> Option<u64> {
        let is_note = sub_role == BinderItemSubRole::Note;
        let dto = CreateBinderItemDto {
            status: None,
            title,
            role,
            sub_role,
            activated: true,
            // **A note starts out of the export.** Whichever shape it is, `Folder/Note` or
            // `Item/Note`, a note is the writer's own workings: a character page, a
            // research clipping, a reminder. None of it belongs in the book unless the
            // writer says so, and the switch is one click away in the Inspector for the
            // rare note that is genuinely front or back matter.
            //
            // Everything else keeps the default: a scene, a chapter, a part are the book.
            is_exportable: !is_note,
            indent,
            ..Default::default()
        };
        match binder_item_commands::create_binder_item(
            &self.app_ctx,
            self.stack(),
            &dto,
            binder,
            index as i32,
        ) {
            Ok(created) => {
                // Reload first: the row must exist in the tree before its ancestors can
                // be walked, and `expand_ancestors` resolves the chain through the model.
                //
                // `select_in_place`, not `reveal_item`: a create fired from the
                // Corkboard or Overview must not yank the outline dock open.
                self.reload();
                self.select_in_place(BinderTreeKey::Item(created.uid));
                Some(created.id)
            }
            Err(_) => None,
        }
    }

    // ── context-dependent "create" recommendations ──

    /// The ordered `Recommendation`s for the current selection's first key — what
    /// the header "Create" SplitButton offers (default first). Reads live data,
    /// so it must be recomputed whenever `selection_signal()` changes.
    pub fn recommendations_for_selection(&self) -> Vec<Recommendation> {
        self.recommendations_for_key(self.selection.selected_keys().first().copied())
    }

    /// The ordered `Recommendation`s for a specific anchor row (the per-item
    /// "Add ▸" submenu). A `Binder`/absent/stale anchor falls back to the
    /// top-level set (Book first). Applies the live BookEnd gating.
    pub fn recommendations_for_key(&self, anchor: Option<BinderTreeKey>) -> Vec<Recommendation> {
        match anchor {
            Some(key @ BinderTreeKey::Item(_)) => {
                match self
                    .model
                    .item_id_of(&key)
                    .and_then(|i| Some((i, self.item_dto(i)?)))
                {
                    Some((i, dto)) => {
                        let mut recs = skribisto_model::recommendations(&dto.role, &dto.sub_role);
                        self.gate_book_end(i, &mut recs);
                        recs
                    }
                    None => skribisto_model::recommendations_root(),
                }
            }
            _ => skribisto_model::recommendations_root(),
        }
    }

    /// Create the recommended item, relation-aware. `anchor = None` re-reads the
    /// current selection (header button); `Some(key)` anchors explicitly (context
    /// menu). The logical `CreateType` is resolved to a concrete `(role, sub_role)`
    /// via the project's chapter mode. Guarded by `validate_item`.
    pub fn add_recommended(&self, anchor: Option<BinderTreeKey>, rec: &Recommendation) {
        self.add_recommended_returning_id(anchor, rec);
    }

    /// As [`Self::add_recommended`], for a create made **in the binder** (its ＋ Create
    /// button, a row's Add ▸ menu): a row of a type the writer names (a note, a folder,
    /// a paratext, and a book, part or chapter when the book does not number them; see
    /// [`create_labels::named_on_creation`](crate::binder::create_labels::named_on_creation))
    /// then opens straight into an in-place rename, its placeholder name selected.
    /// Escape keeps that name; Enter or clicking away keeps what was typed.
    ///
    /// Only from the binder, because the field takes the keyboard: a create made from
    /// the Overview or the corkboard must leave it where the writer is, not hand it to a
    /// field in a dock that may not even be on screen.
    pub fn add_recommended_in_binder(&self, anchor: Option<BinderTreeKey>, rec: &Recommendation) {
        let Some(id) = self.add_recommended_returning_id(anchor, rec) else {
            return;
        };
        let numbers_chapters = binder_ops::numbers_chapters(&self.app_ctx, &self.ids);
        if crate::binder::create_labels::named_on_creation(rec.create_type, numbers_chapters)
            && let Some(key) = self.key_for_item(id)
        {
            self.begin_rename(key);
        }
    }

    /// As [`Self::add_recommended`], plus the created row's store id.
    ///
    /// The story-bible entry vocabulary item (`CreateType::StoryBibleEntry`) needs
    /// this: it is created immediately, exactly like every sibling in the ＋ Create
    /// vocabulary (same anchor resolution, same relation, same placement), and the
    /// id it hands back is what lets the caller open the configuration step (name,
    /// tags, aliases, a template) on the row that now exists, rather than deferring
    /// creation behind a modal the way no other vocabulary entry does.
    pub fn add_recommended_returning_id(
        &self,
        anchor: Option<BinderTreeKey>,
        rec: &Recommendation,
    ) -> Option<u64> {
        let anchor = anchor.or_else(|| self.selection.selected_keys().first().copied());
        let (role, sub_role) = rec.create_type.combo(self.chapter_mode());
        if skribisto_model::validate_item(&role, &sub_role, &[]).is_err() {
            return None;
        }
        let (binder, index, indent) = self.insertion_point_for(anchor, rec.relation)?;
        // Resolve the localized default to owned data here — this call is the
        // chrome/data boundary (see `create_labels::default_title`). `initial_title`,
        // not `default_title`: a Book/Part/Chapter is born untitled because a stored
        // structural title is printed into the exported book, placeholder and all.
        let title: String = crate::binder::create_labels::initial_title(rec.create_type);
        self.create_item_at_returning_id(binder, index, indent, role, sub_role, title)
    }

    // ── promote / demote (convert a binder item to its paired type) ──

    /// The paired promote target for a row, if any — `(role, sub_role)` of the
    /// type this item would become (see `skribisto_model::promote_target`).
    /// The backend context — for tests that assert on entities directly.
    #[cfg(test)]
    pub(crate) fn app_ctx(&self) -> &AppContext {
        &self.app_ctx
    }

    /// Every type `key` may be converted to, in menu order. Empty when it has none.
    pub fn promote_targets_of(&self, key: BinderTreeKey) -> Vec<PromoteTarget> {
        let Some(item_id) = self.model.item_id_of(&key) else {
            return Vec::new();
        };
        binder_ops::promote_targets_of(&self.app_ctx, item_id)
    }

    /// Whether `key` takes part in the book's numbering — `None` when the row has no
    /// numbering to speak of (a scene, a note, a binder), which is also the gate for
    /// showing the affordance at all.
    pub fn numbering_state(&self, key: BinderTreeKey) -> Option<bool> {
        let item_id = self.model.item_id_of(&key)?;
        let it = binder_ops::item_dto(&self.app_ctx, item_id)?;
        skribisto_model::numbering::level_of(&it.sub_role)?;
        Some(!it.exclude_from_numbering)
    }

    /// Take `key` in or out of the book's numbering — the prologue lever, reachable from
    /// the row itself rather than only from the Inspector.
    ///
    /// An unnumbered row keeps everything else: its heading, its prose, its word count. It
    /// stops printing a number *and* stops consuming one, so the chapter after a prologue
    /// is chapter one. That is the half writers do not expect and the half that matters —
    /// hence the tooltip on both surfaces.
    pub fn set_numbered(&self, key: BinderTreeKey, on: bool) {
        let Some(item_id) = self.model.item_id_of(&key) else {
            return;
        };
        let probe = SingleBinderItem::new(self.app_ctx.clone());
        probe.set_id(Some(item_id));
        if let Err(e) = probe.set_excluded_from_numbering(!on, self.stack()) {
            eprintln!("outline: set numbered failed for item {item_id}: {e}");
        }
        self.reload();
    }

    /// The content roles whose text `key` would **lose** by becoming `target` (empty
    /// rows never count). Non-empty means the conversion is refused: a chapter holding
    /// prose cannot become a Part, which has nowhere to put it.
    pub fn promote_content_loss(
        &self,
        key: BinderTreeKey,
        target: PromoteTarget,
    ) -> Vec<ContentRole> {
        let Some(item_id) = self.model.item_id_of(&key) else {
            return Vec::new();
        };
        binder_ops::promote_content_loss(&self.app_ctx, item_id, target)
    }

    /// The number of child items that block converting `key` into `target` — non-zero
    /// only when a container would become a leaf (a chapter folder → a flat chapter)
    /// while it still holds items. The caller shows a "move or trash them first" prompt.
    /// Located through the backend (`binder_ops`), **not** through this outline's tree.
    /// The tree only holds what the current binder scope and search leave visible, and an
    /// item it cannot see used to answer `0` — which reads as "nothing blocks this" and
    /// waved through exactly the conversion the guard exists to stop.
    pub fn demote_blocked_children(&self, key: BinderTreeKey, target: PromoteTarget) -> usize {
        let Some(item_id) = self.model.item_id_of(&key) else {
            return 0;
        };
        binder_ops::demote_blocked_children(&self.app_ctx, &self.ids, item_id, target)
    }

    /// Convert a binder item to `target` (undoable). The use case re-validates the
    /// target against the item's current type and refuses a conversion that would drop
    /// text, so this is safe to call even from a stale menu. The demote-empty guard is
    /// the caller's job (`demote_blocked_children`); this trusts it.
    pub fn promote(&self, key: BinderTreeKey, target: PromoteTarget) {
        let Some(item_id) = self.model.item_id_of(&key) else {
            return;
        };
        if binder_ops::promote(&self.app_ctx, &self.ids, item_id, target) {
            self.reload();
        }
    }

    /// The open project's chapter storage mode — how a `CreateType::Chapter` is
    /// encoded — read from the open Work's `chapter_mode` field (defaults to
    /// folder mode when no Work is open).
    fn chapter_mode(&self) -> skribisto_model::ChapterMode {
        binder_ops::chapter_mode(&self.app_ctx, &self.ids)
    }

    /// Begin renaming `key` in place: its row shows a text field holding the stored title,
    /// all of it selected, with the keyboard in it.
    ///
    /// The row is selected and its ancestors expanded first, as a create does, so the
    /// field is never in a row the writer cannot see; a row the binder's search hides
    /// gets no edit at all. A field still open on another row is finished first, the way
    /// clicking away from it would. An untitled chapter or scene opens empty, with the
    /// name it shows ("Chapter 3") as the field's placeholder.
    ///
    /// The rules for what a finished edit writes are in [`Self::commit_rename`].
    pub fn begin_rename(&self, key: BinderTreeKey) {
        if let Some(current) = self.rename.editing() {
            if current == key {
                return;
            }
            self.commit_rename(current);
        }
        let Some(node) = self.model.node(&key) else {
            return;
        };
        self.select_in_place(key);
        let Some(index) = teksilo::data::TreeDataSource::flat_index_of(&self.model, &key) else {
            return;
        };
        self.rename.start(key, node.title, node.fallback_label);
        if let Some(tree) = self.rename.tree() {
            // The cursor too, not only the selection: in a multiple selection the
            // tree's arrows step from the cursor, which a selection written from here
            // leaves where it was.
            tree.set_cursor(Some(index));
            tree.ensure_index_visible(index);
        }
        // The tree builds a row's widgets when its source changes, so this is what
        // puts the field in the row.
        self.reload();
    }

    /// A primary press landed on a row. See [`inline_rename::TitleClicks`].
    pub(crate) fn row_pressed(&self) {
        self.rename.clicks().row_pressed();
    }

    /// A press landed on `key`'s title, at `at` on the input clock. See
    /// [`inline_rename::TitleClicks::title_pressed`].
    pub(crate) fn title_pressed(
        &self,
        key: BinderTreeKey,
        at: teksilo::core::EventTime,
        position: Point,
        button: PointerButton,
        modifiers: Modifiers,
        profile: &teksilo::tokens::GestureProfile,
    ) {
        self.rename
            .clicks()
            .title_pressed(key, at, position, button, modifiers, profile);
    }

    /// The tree activated `key` (a click, Enter): what that activation does.
    ///
    /// The second click of a double-click on the row's title renames the row in place,
    /// as F2 does; anything else opens it, as it always has. The first click of that
    /// double-click has already opened the row, so the rename starts with the row open
    /// beside it, and the field takes the keyboard from the editor the click put it in.
    ///
    /// `true` when the activation started a rename, and so must not also open the row.
    pub(crate) fn activation_renames(&self, key: BinderTreeKey, ctx: &EventContext) -> bool {
        let now = ctx.pointer_position().map(|_| ctx.pointer().time);
        if !self.rename.clicks().take_double_click(key, now) {
            return false;
        }
        self.begin_rename(key);
        true
    }

    /// The row being renamed in place, if any.
    pub fn renaming(&self) -> Option<BinderTreeKey> {
        self.rename.editing()
    }

    /// What the rename field holds, shared by every field built for the edit.
    pub(crate) fn rename_buffer(&self) -> Signal<String> {
        self.rename.buffer()
    }

    /// The generated name of the row being renamed, for the field's placeholder.
    pub(crate) fn rename_placeholder(&self) -> Option<String> {
        self.rename.placeholder()
    }

    /// Finish the rename of `key`, storing what its field holds (Enter, or the field
    /// losing the keyboard).
    ///
    /// **An emptied title is accepted for an item, and rejected for a binder.** They are
    /// not the same kind of name. A chapter clearing its title is naming itself by its
    /// ordinal instead: the state Tidy chapter titles… produces wholesale, and the state
    /// the exporter has always rendered as "Chapter 3". Refusing it would leave the
    /// writer able to reach it in bulk but not one row at a time. A binder has no ordinal
    /// and no generated name to fall back on; an empty one is simply a blank row in the
    /// switcher, so its old name stands. A title left as it was writes nothing, so it
    /// leaves no undo step. See [`inline_rename::title_to_write`].
    ///
    /// Does nothing when `key` is not being renamed, which is what makes the commit the
    /// field sends as it loses focus after Enter or Escape harmless.
    pub fn commit_rename(&self, key: BinderTreeKey) {
        let Some(typed) = self.rename.finish(key) else {
            return;
        };
        let is_binder = matches!(key, BinderTreeKey::Binder(_));
        let write = self
            .model
            .node_of(&key)
            .and_then(|(_, stored)| inline_rename::title_to_write(is_binder, &stored, &typed));
        match write {
            Some(title) => self.rename(key, &title),
            // Nothing to store, but the row still has to give its title back.
            None => self.reload(),
        }
    }

    /// The rename field of `key` lost the keyboard: the edit is finished as by
    /// [`Self::commit_rename`], unless the keyboard went to the field's own context
    /// menu, which gives it back when it closes (see
    /// [`inline_rename::left_for_its_own_menu`]).
    pub(crate) fn rename_field_left(
        &self,
        key: BinderTreeKey,
        pointer_over_field: bool,
        ctx: &EventContext,
    ) {
        if !inline_rename::left_for_its_own_menu(pointer_over_field, ctx) {
            self.commit_rename(key);
        }
    }

    /// Abandon the rename in progress, writing nothing (Escape).
    pub fn cancel_rename(&self) {
        if self.rename.drop_edit() {
            self.reload();
        }
    }

    /// The tree's rows changed under an edit. Ends it, writing nothing, when the row it
    /// was keyed on has gone, is no longer shown, or holds a title other than the one
    /// the field was seeded with: the row was trashed, undone or renamed elsewhere, and
    /// what the field holds is about a row that no longer reads that way.
    ///
    /// A change that leaves the row as it was keeps the edit: the tree reloads on every
    /// store event, the echo of the create that started a rename among them, and the
    /// field is rebuilt with what was typed.
    pub(crate) fn rows_changed(&self) {
        let Some(key) = self.rename.editing() else {
            return;
        };
        let shown = teksilo::data::TreeDataSource::flat_index_of(&self.model, &key).is_some();
        let unchanged = self
            .model
            .node_of(&key)
            .is_some_and(|(_, title)| title == self.rename.original());
        if !(shown && unchanged) {
            self.rename.drop_edit();
        }
    }

    /// Record the mounted tree, which a rename gives the keyboard back to.
    pub(crate) fn attach_tree(&self, id: WidgetId, handle: teksilo::widgets::TreeViewHandle) {
        self.rename.attach_tree(id, handle);
    }

    /// A rename field for `key` has mounted: give it the keyboard, with the text selected
    /// while it is still the stored title, so typing replaces it.
    ///
    /// The first field of an edit always takes the keyboard. A later one, rebuilt with the
    /// row, takes it back only from nobody, the tree, or itself: if the writer has moved
    /// on to something else while the row was rebuilt (scrolled out and back, say), the
    /// edit finishes as if the field had lost focus, rather than snatching the keyboard
    /// from wherever they went.
    pub(crate) fn rename_field_mounted(
        &self,
        key: BinderTreeKey,
        field: WidgetId,
        handle: &teksilo::widgets::primitives::TextFieldHandle,
        ctx: &mut EventContext,
    ) {
        if self.rename.editing() != Some(key) {
            return;
        }
        if !self.rename.note_mounted() {
            let focused = ctx.focused();
            let free =
                focused.is_none() || focused == Some(field) || focused == self.rename.tree_id();
            if !free {
                self.commit_rename(key);
                return;
            }
        }
        ctx.request_focus(field);
        if self.rename.buffer().get() == self.rename.original() {
            handle.select_all();
        }
    }

    /// A key the rename field did not use itself. Escape abandons the edit; the keys
    /// that would act on the tree behind the field stop here (see
    /// [`inline_rename::is_a_tree_key`]); the rest go on to the window.
    pub(crate) fn rename_field_key(
        &self,
        key: BinderTreeKey,
        ev: &WidgetEvent,
        ctx: &mut EventContext,
    ) -> EventResponse {
        let WidgetEvent::KeyDown {
            key: pressed,
            modifiers,
            ..
        } = ev
        else {
            return EventResponse::Ignored;
        };
        match pressed {
            Key::Escape => {
                self.cancel_rename();
                self.return_focus_to_tree(key, ctx);
                EventResponse::Handled
            }
            // The field takes Enter itself; this is for a field that did not.
            Key::Enter => {
                self.commit_rename(key);
                self.return_focus_to_tree(key, ctx);
                EventResponse::Handled
            }
            _ if inline_rename::is_a_tree_key(*pressed, *modifiers) => EventResponse::Handled,
            _ => EventResponse::Ignored,
        }
    }

    /// Give the keyboard back to the tree after a rename, its cursor on the renamed row,
    /// so the arrows carry on from there.
    pub(crate) fn return_focus_to_tree(&self, key: BinderTreeKey, ctx: &mut EventContext) {
        if let (Some(tree), Some(index)) = (
            self.rename.tree(),
            teksilo::data::TreeDataSource::flat_index_of(&self.model, &key),
        ) {
            tree.set_cursor(Some(index));
        }
        if let Some(tree) = self.rename.tree_id() {
            ctx.request_focus(tree);
        }
    }

    /// Apply a rename to a binder (name) or item (title).
    pub fn rename(&self, key: BinderTreeKey, title: &str) {
        let ctx = &*self.app_ctx;
        match key {
            BinderTreeKey::Binder(_) => {
                let Some(b) = self.model.binder_of(&key) else {
                    return;
                };
                if let Some(binder) = self.binder_dto(b) {
                    let mut dto = binder_ops::update_binder_dto(&binder);
                    dto.name = title.to_string();
                    let _ = binder_commands::update_binder(ctx, self.stack(), &dto);
                }
            }
            BinderTreeKey::Item(_) => {
                let Some(i) = self.model.item_id_of(&key) else {
                    return;
                };
                // Through the single, so the title `Content` row follows the entity field.
                // A tree rename that wrote only `BinderItem.title` would leave the
                // manuscript compiling the old chapter title — the mirror image of the
                // editor-rename bug.
                let item = SingleBinderItem::new(self.app_ctx.clone());
                item.set_id(Some(i));
                let _ = item.set_title(title, self.stack());
            }
        }
        self.reload();
    }

    /// Rename the first selected row in place (F2 in the tree).
    pub fn rename_selected(&self) {
        if let Some(key) = self.selection.selected_keys().first().copied() {
            self.begin_rename(key);
        }
    }

    /// Rename the first selected row in place from outside the tree (the
    /// `binder.rename` command, Document ▸ Rename): the binder is brought forward
    /// first, since the field can only be typed in where it can be seen.
    pub fn reveal_and_rename_selected(&self) {
        if let Some(key) = self.selection.selected_keys().first().copied() {
            self.docking.reveal_dock(self.dock_id);
            self.begin_rename(key);
        }
    }

    /// The item ids among `keys` that can carry a label. A binder row has no label, and
    /// a row that has left the tree has nothing to write to; `item_id_of` is `None` for
    /// both.
    fn label_targets(&self, keys: &[BinderTreeKey]) -> Vec<u64> {
        keys.iter()
            .filter_map(|k| self.model.item_id_of(k))
            .collect()
    }

    /// Whether right-clicking `anchor` offers "Set label": only on an item row.
    ///
    /// Not "whenever the batch holds an item". A binder row inside a selection of
    /// labelled scenes would open the dialog seeded from a binder, which has no label,
    /// so the field would show empty and OK would clear every selected scene's label
    /// without ever having shown it.
    pub fn offers_set_label(&self, anchor: BinderTreeKey) -> bool {
        self.model.item_id_of(&anchor).is_some()
    }

    /// Begin "Set label": present a modal `InputDialog`, applying
    /// [`Self::set_label_keys`] to `batch` on OK.
    ///
    /// The field is seeded from `anchor`'s current label, the row the writer
    /// right-clicked: with a selection whose labels differ, that is the only one they
    /// can be said to have picked. An emptied field clears the label, which is the only
    /// way to remove one from here.
    pub fn begin_set_label(
        &self,
        anchor: BinderTreeKey,
        batch: Vec<BinderTreeKey>,
        ctx: &mut EventContext,
    ) {
        let current = self
            .model
            .item_id_of(&anchor)
            .and_then(|id| self.item_dto(id))
            .map(|d| d.label)
            .unwrap_or_default();
        let vm = self.clone();
        InputDialog::new(tr!(dialog_set_label()))
            .default_text(current)
            .on_result(move |result, _ctx| {
                if let Some(label) = result {
                    vm.set_label_keys(&batch, label.trim());
                }
            })
            .present(ctx);
    }

    /// Write `label` to every item among `keys` (binder rows are skipped) through
    /// [`binder_ops::set_labels`]: one undo step, a batch set in one gesture undoing
    /// in one too, and no step at all when nothing changes.
    pub fn set_label_keys(&self, keys: &[BinderTreeKey], label: &str) {
        let ids = self.label_targets(keys);
        if binder_ops::set_labels(&self.app_ctx, self.stack(), &ids, label) > 0 {
            self.reload();
        }
    }

    /// Move the selected items to trash (the `binder.trash_selected` command).
    pub fn trash_selected(&self) {
        let sel = self.selection.selected_keys();
        self.trash_keys(&sel);
    }

    /// Move the given keys to trash (binders and items both supported). Used by
    /// the context menu (operates on the right-clicked row, not the selection).
    ///
    /// The two kinds go down in **one** call. `trash_selection` resolves each item's
    /// origin binder itself and opens its own undo entry, so this no longer groups by
    /// binder or drives a composite — and a selection mixing a whole binder with items
    /// inside it is that use case's problem to reconcile, not the tree's.
    pub fn trash_keys(&self, sel: &[BinderTreeKey]) {
        if sel.is_empty() {
            return;
        }
        let Some(work_id) = self.ids.work_id.get() else {
            return; // no project open
        };
        let binder_ids: Vec<u64> = sel
            .iter()
            .filter(|k| matches!(k, BinderTreeKey::Binder(_)))
            .filter_map(|k| self.model.binder_of(k))
            .collect();
        let binder_item_ids: Vec<u64> = sel
            .iter()
            .filter_map(|k| self.model.item_id_of(k))
            .collect();

        let _ = trash_management_commands::trash_selection(
            &self.app_ctx,
            self.stack(),
            &TrashSelectionDto {
                work_id,
                binder_ids,
                binder_item_ids,
            },
        );
        self.reload();
    }

    /// The item ids strictly *below* `item_id` in the binder tree (its subtree, excluding
    /// itself), in document order. Empty for a leaf — the Inspector uses that to decide
    /// whether to offer "Apply to children".
    pub fn subtree_descendants(&self, item_id: u64) -> Vec<u64> {
        let Some((binder, _, _)) = binder_ops::locate(&self.app_ctx, &self.ids, item_id) else {
            return Vec::new();
        };
        let (order, meta) = self.ordered_meta(binder);
        let Some(pos) = order.iter().position(|&x| x == item_id) else {
            return Vec::new();
        };
        let base = meta.get(&item_id).map(|(_role, i, _sr)| *i).unwrap_or(0);
        let end = placement::subtree_end(&order, &meta, pos, base);
        order[pos + 1..end].to_vec()
    }

    /// Set every descendant's `is_exportable` to `value` in **one** undo step. The item
    /// itself is not touched — the Inspector's own toggle owns that; this is the "apply to
    /// children" affordance beside it.
    ///
    /// One backend call, not a composite of per-item writes: the subtree walk *and* the
    /// undo step both belong to
    /// [`binder_item_management::set_descendants_exportable`](frontend::commands::binder_item_management_commands::set_descendants_exportable),
    /// so a binder screen that is not this outline gets the same gesture without
    /// re-deriving "beneath" from an ordered, indent-annotated view it may not hold.
    pub fn apply_exportable_to_subtree(&self, item_id: u64, value: bool) {
        let _ = binder_item_management_commands::set_descendants_exportable(
            &self.app_ctx,
            self.stack(),
            &SetDescendantsExportableDto {
                item_id,
                exportable: value,
            },
        );
        self.reload();
    }

    /// The chapters and parts whose *title* says nothing but their own number.
    ///
    /// Every project this app has ever created starts out this way: the new-project
    /// template writes "Chapter 1".."Chapter N" into each chapter's title, because until
    /// the ordinal became visible that was the only place a writer could see it. Now that
    /// the binder shows the number itself, those titles read as "3. Chapter 3" — the
    /// duplication has simply moved from the exported file into the outline.
    ///
    /// Detection is [`headings::is_redundant_number_title`], the *same* predicate the
    /// exporter uses to decide whether to append a title to a number, against the row's own
    /// resolved language. So a title this offers to clear is exactly a title the export was
    /// already discarding — clearing it changes what the writer sees, never what the book
    /// says. Roman numerals, spelled-out numbers and a title naming a *different* number
    /// are all deliberately excluded there, and so are excluded here.
    ///
    /// Returns `(item_id, title)` in stream order, for a preview the writer confirms.
    pub fn redundant_number_titles(&self) -> Vec<(u64, String)> {
        let ctx = &*self.app_ctx;
        let Some(work_id) = self.ids.work_id.get() else {
            return Vec::new();
        };
        let Ok(Some(work)) = work_commands::get_work(ctx, &work_id) else {
            return Vec::new();
        };
        // The whole Work, in stream order — the same walk the badge is numbered from.
        let mut items = Vec::new();
        for binder_id in
            work_commands::get_work_relationship(ctx, &work_id, &WorkRelationshipField::Binders)
                .unwrap_or_default()
        {
            let ids = binder_commands::get_binder_relationship(
                ctx,
                &binder_id,
                &BinderRelationshipField::BinderItems,
            )
            .unwrap_or_default();
            let by_id: HashMap<u64, _> = binder_item_commands::get_binder_item_multi(ctx, &ids)
                .unwrap_or_default()
                .into_iter()
                .flatten()
                .map(|it| (it.id, it))
                .collect();
            items.extend(
                ids.into_iter()
                    .filter_map(|id| by_id.get(&id).cloned())
                    .map(|it| (binder_id, it)),
            );
        }
        let numbers = crate::models::numbers_for_items(ctx, work_id, &items);
        let items: Vec<_> = items.into_iter().map(|(_, it)| it).collect();
        let work_langs =
            skribisto_model::language::parse_legacy_list(&work.dict_language.join(" "));
        redundant_of(&items, numbers.structural(), &work_langs)
    }

    /// Clear the titles named by [`Self::redundant_number_titles`], in **one** undo step.
    ///
    /// Clearing rather than rewriting: the number is not the title's to hold any more, and
    /// an empty title is a first-class state everywhere — the binder falls back to the
    /// badge plus the item's type, and the exporter's `NumberAndTitle` already renders an
    /// untitled chapter as its number alone. A writer who wanted "Chapter 3" printed gets
    /// exactly that, from the generator, wherever the export style asks for it.
    ///
    /// Takes explicit ids rather than re-deriving them, so the rows the writer saw in the
    /// preview are the rows that change even if something moved in between.
    ///
    /// The clearing itself is
    /// [`binder_item_management::clear_titles`](frontend::commands::binder_item_management_commands::clear_titles).
    /// A title lives in two places — `BinderItem.title` and the title `Content` row the
    /// constraint matrix gives that combination — and pairing those two writes is exactly
    /// the knowledge a caller should not have to hold. **Deciding** which titles are
    /// redundant stays here in [`Self::redundant_number_titles`]: that is a read-model
    /// question, and the writer confirms its answer before this runs.
    pub fn clear_number_titles(&self, ids: &[u64]) {
        let _ = binder_item_management_commands::clear_titles(
            &self.app_ctx,
            self.stack(),
            &ClearTitlesDto {
                item_ids: ids.to_vec(),
            },
        );
        self.reload();
    }

    /// Write `tags` onto every descendant's `dict_language` in **one** undo step — the
    /// explicit half of the language model.
    ///
    /// Nothing propagates a language implicitly (`skribisto_model::language::tags_in_binder`
    /// resolves an item's own tag, else the Work's — there is no container scope). This is
    /// how a writer says "this whole chapter is in Turkish" and means it: each descendant
    /// ends up carrying a real tag, so what the Inspector shows on an item is what that item
    /// is actually checked against.
    ///
    /// The item itself is not touched — the pill field beside this button owns that — and an
    /// **empty** `tags` is a legitimate value to push: it clears the descendants back to
    /// inheriting the Work's language, which is the only way to undo an over-broad apply
    /// without visiting each child.
    ///
    /// One backend call, not a composite of per-item writes — the same move as
    /// [`Self::apply_exportable_to_subtree`], and for the same reason: the subtree walk
    /// belongs beside the write, not above it.
    pub fn apply_dict_language_to_subtree(&self, item_id: u64, tags: &[String]) {
        let _ = binder_item_management_commands::set_descendants_dict_language(
            &self.app_ctx,
            self.stack(),
            &SetDescendantsDictLanguageDto {
                item_id,
                tags: tags.to_vec(),
            },
        );
        self.reload();
    }

    /// Write `book_ids` onto every descendant's `books` in **one** undo step --
    /// the "apply to children" affordance beside the Inspector's Books section.
    ///
    /// One backend call, not a composite of per-item writes, for the same
    /// reason as [`Self::apply_exportable_to_subtree`]: the subtree walk and
    /// the write both belong to
    /// [`binder_item_management::set_descendants_books`](frontend::commands::binder_item_management_commands::set_descendants_books).
    ///
    /// It **overwrites**: a descendant that already carried its own filing
    /// loses it to `item_id`'s current value, matching
    /// `set_descendants_dict_language`'s own documented behaviour. An empty
    /// `book_ids` is a legitimate instruction -- it clears the subtree back to
    /// "not yet filed" -- never a no-op guard.
    pub fn apply_books_to_subtree(&self, item_id: u64, book_ids: &[u64]) {
        let _ = binder_item_management_commands::set_descendants_books(
            &self.app_ctx,
            self.stack(),
            &SetDescendantsBooksDto {
                item_id,
                book_ids: book_ids.to_vec(),
            },
        );
        self.reload();
    }

    /// Ask for a name, then create the binder. Backs the popover's "New binder…".
    ///
    /// The dialog runs **before** the write. This used to create the binder
    /// outright and then open the *rename* dialog on it, so both of that
    /// dialog's buttons left a new binder behind: Cancel meant "keep the one I
    /// just made, called New Binder", which is not what Cancel says.
    pub fn new_binder(&self, ctx: &mut EventContext) {
        if self.ids.work_id.get().is_none() {
            return; // no project open
        }
        let vm = self.clone();
        InputDialog::new(tr!(dialog_new_binder()))
            .default_text(tr!(binder_default_name()))
            .validate(|name| {
                // Nothing to say: the writer has cleared the field, they have not
                // made a mistake. The greyed OK carries it, as it does for a
                // template name.
                if name.trim().is_empty() {
                    return Err(None);
                }
                Ok(())
            })
            .on_result(move |result, _ctx| {
                // `None` is Cancel: nothing has been written yet, so there is
                // nothing to undo either.
                if let Some(name) = result {
                    vm.create_binder(&name);
                }
            })
            .present(ctx);
    }

    /// Create a binder named `name` at the end of the open Work's ordered binder
    /// list, and switch the switcher to it. Returns its id, or `None` when
    /// nothing was created.
    ///
    /// A blank name is refused, the same guard `commit_rename` applies to a binder:
    /// an unnamed binder is unpickable in the switcher.
    pub fn create_binder(&self, name: &str) -> Option<u64> {
        let work_id = self.ids.work_id.get()?;
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let dto = CreateBinderDto {
            name: name.to_string(),
            activated: true,
            ..Default::default()
        };
        // `-1` appends to the Work's ordered binder list; undoable on the stack.
        let binder =
            binder_commands::create_binder(&self.app_ctx, self.stack(), &dto, work_id, -1).ok()?;
        // Show the new binder. The filter change re-sources the tree, so its row exists.
        self.set_binder_filter(Some(binder.id));
        Some(binder.id)
    }

    /// Trash a whole binder by id — the switcher context-menu action, reached via
    /// `AppIntent::TrashBinder` → the `binder.trash` global action. If it was the
    /// displayed binder, revert to "all binders" so the tree isn't left filtered
    /// to a now-trashed binder.
    pub fn trash_binder(&self, id: u64) {
        if let Some(key) = self.model.key_for_binder(id) {
            self.trash_keys(&[key]);
        }
        if self.filters.binder.get() == Some(id) {
            self.set_binder_filter(None);
        }
    }

    /// Duplicate the selected items (the `binder.duplicate` command).
    ///
    /// Nothing while a row is renamed in place: Ctrl+D is a window-wide shortcut, and
    /// pressed in the field it would copy the row under the edit. The menu's
    /// Duplicate is unaffected, because opening the menu ends the edit first.
    pub fn duplicate_selected(&self) {
        if self.renaming().is_some() {
            return;
        }
        let sel = self.selection.selected_keys();
        self.duplicate_keys(&sel);
    }

    /// Duplicate the given keys' item subtrees (binder keys ignored). Used by the
    /// context menu (operates on the right-clicked row, not the selection).
    pub fn duplicate_keys(&self, keys: &[BinderTreeKey]) {
        // `item_id_of` returns `None` for a binder key and for a row that has left the
        // tree, so the filter covers both without a separate match.
        let item_ids: Vec<u64> = keys
            .iter()
            .filter_map(|k| self.model.item_id_of(k))
            .collect();
        if item_ids.is_empty() {
            return;
        }
        let _ = binder_item_management_commands::duplicate(
            &self.app_ctx,
            self.stack(),
            &DuplicateDto { item_ids },
        );
        self.reload();
    }

    /// Move one dragged item relative to a target (drag-drop and keyboard moves
    /// share the same `apply_move` helper).
    pub fn move_item(&self, dragged: BinderTreeKey, target: BinderTreeKey, place: DropPosition) {
        let Some(item_id) = self.model.item_id_of(&dragged) else {
            return; // only items move, and only ones still in the tree
        };
        let target_is_binder = matches!(target, BinderTreeKey::Binder(_));
        let target_id = if target_is_binder {
            self.model.binder_of(&target)
        } else {
            self.model.item_id_of(&target)
        };
        let Some(target_id) = target_id else {
            return;
        };
        if apply_move(
            &self.app_ctx,
            self.stack(),
            item_id,
            target_id,
            target_is_binder,
            place,
        )
        .is_ok()
        {
            self.reload();
        }
    }

    pub fn indent_selected(&self) {
        self.reindent(1);
    }
    pub fn outdent_selected(&self) {
        self.reindent(-1);
    }

    // ── private helpers ──

    /// `(binder, insert_index, indent)` for a new item, relative to `anchor`.
    fn insertion_point(&self, anchor: Option<BinderTreeKey>) -> Option<(u64, usize, i64)> {
        let ctx = &*self.app_ctx;
        match anchor {
            Some(key @ BinderTreeKey::Binder(_)) => Some((self.model.binder_of(&key)?, 0, 0)),
            Some(key @ BinderTreeKey::Item(_)) => {
                let i = self.model.item_id_of(&key)?;
                let binder = self.model.binder_of(&key)?;
                let order = binder_commands::get_binder_relationship(
                    ctx,
                    &binder,
                    &BinderRelationshipField::BinderItems,
                )
                .ok()?;
                let pos = order.iter().position(|&x| x == i)?;
                let it = self.item_dto(i)?;
                let indent = if it.role == BinderItemRole::Folder {
                    it.indent + 1 // first child of the folder
                } else {
                    it.indent // following sibling
                };
                Some((binder, pos + 1, indent))
            }
            None => Some((self.first_binder()?, 0, 0)),
        }
    }

    /// `(binder, insert_index, indent)` for a new item placed by `relation`
    /// relative to `anchor` — the relation-aware generalisation of
    /// [`insertion_point`](Self::insertion_point) (which it leaves untouched).
    ///
    /// - `Sibling` lands after the anchor's *entire subtree* at the anchor's own
    ///   indent (so a sibling of a populated folder follows its children).
    /// - `Child` appends inside a folder anchor (indent + 1), but before any direct
    ///   child that `closes_book()` (keeps a Book's `BookEnd` last).
    /// - `ParentSibling` walks up to the nearest ancestor that opens a chapter/book
    ///   and behaves as `Sibling` of it.
    fn insertion_point_for(
        &self,
        anchor: Option<BinderTreeKey>,
        relation: Relation,
    ) -> Option<(u64, usize, i64)> {
        match anchor {
            Some(key @ BinderTreeKey::Binder(_)) => {
                let b = self.model.binder_of(&key)?;
                match relation {
                    Relation::Child => Some((b, 0, 0)),
                    _ => Some((b, self.ordered_meta(b).0.len(), 0)),
                }
            }
            Some(key @ BinderTreeKey::Item(_)) => {
                let i = self.model.item_id_of(&key)?;
                let binder = self.model.binder_of(&key)?;
                let (order, meta) = self.ordered_meta(binder);
                let pos = order.iter().position(|&x| x == i)?;
                let (_, anchor_indent, _) = *meta.get(&i)?;
                // Shared with `StreamViewModel` — see `crate::binder::placement`.
                let (index, indent) = placement::insertion_point_for_item(
                    &order,
                    &meta,
                    pos,
                    anchor_indent,
                    relation,
                );
                Some((binder, index, indent))
            }
            None => {
                let b = self.first_binder()?;
                Some((b, self.ordered_meta(b).0.len(), 0))
            }
        }
    }

    /// The binder's ordered item ids plus `{id -> (role, indent, sub_role)}`, in one
    /// batch fetch — the data `insertion_point_for` / `gate_book_end` walk.
    fn ordered_meta(&self, binder: u64) -> (Vec<u64>, placement::ItemMeta) {
        let ctx = &*self.app_ctx;
        let order = binder_commands::get_binder_relationship(
            ctx,
            &binder,
            &BinderRelationshipField::BinderItems,
        )
        .unwrap_or_default();
        let meta = binder_item_commands::get_binder_item_multi(ctx, &order)
            .unwrap_or_default()
            .into_iter()
            .flatten()
            .map(|it| (it.id, (it.role, it.indent, it.sub_role)))
            .collect();
        (order, meta)
    }

    /// `(position, indent)` of the book enclosing `order[pos]` — the anchor itself
    /// if it opens a book, else the nearest book ancestor (walking *past* any
    /// intermediate chapters). `None` if the anchor is not inside a book.
    fn enclosing_book(
        order: &[u64],
        meta: &placement::ItemMeta,
        pos: usize,
    ) -> Option<(usize, i64)> {
        let (_role0, ind0, sr0) = meta.get(&order[pos])?;
        let mut cur_indent = *ind0;
        if sr0.opens_book() {
            return Some((pos, cur_indent));
        }
        let mut cur = pos;
        while cur > 0 {
            cur -= 1;
            let (_role, ind, sr) = meta.get(&order[cur])?;
            if *ind < cur_indent {
                cur_indent = *ind;
                if sr.opens_book() {
                    return Some((cur, *ind));
                }
            }
        }
        None
    }

    /// Drop any `closes_book()` recommendation (End of Book) when the anchor's
    /// enclosing book already contains one — a book has exactly one end. This is
    /// the live-data gating the pure `recommendations()` table can't do itself.
    fn gate_book_end(&self, anchor_item: u64, recs: &mut Vec<Recommendation>) {
        if !recs.iter().any(|r| r.create_type.closes_book()) {
            return;
        }
        let Some((binder, _, _)) = binder_ops::locate(&self.app_ctx, &self.ids, anchor_item) else {
            return;
        };
        let (order, meta) = self.ordered_meta(binder);
        let Some(pos) = order.iter().position(|&x| x == anchor_item) else {
            return;
        };
        let Some((book_pos, book_indent)) = Self::enclosing_book(&order, &meta, pos) else {
            return;
        };
        let end = placement::subtree_end(&order, &meta, book_pos, book_indent);
        let has_end = order[book_pos..end].iter().any(|id| {
            meta.get(id)
                .is_some_and(|(_role, _ind, sr)| sr.closes_book())
        });
        if has_end {
            recs.retain(|r| !r.create_type.closes_book());
        }
    }

    fn first_binder(&self) -> Option<u64> {
        let ctx = &*self.app_ctx;
        // ids-only global state: the open Work's id is known; no `get_all_work`.
        let work_id = self.ids.work_id.get()?;
        work_commands::get_work_relationship(ctx, &work_id, &WorkRelationshipField::Binders)
            .ok()?
            .into_iter()
            .next()
    }

    fn reindent(&self, delta: i64) {
        let ctx = &*self.app_ctx;
        let items: Vec<u64> = self
            .selection
            .selected_keys()
            .iter()
            .filter_map(|k| self.model.item_id_of(k))
            .collect();
        if items.is_empty() {
            return;
        }
        let stack = self.stack();
        let composite = items.len() > 1;
        if composite {
            let _ = undo_redo_commands::begin_composite(ctx, stack);
        }
        for i in items {
            let Some((binder, _, _)) = binder_ops::locate(ctx, &self.ids, i) else {
                continue;
            };
            let Ok(order) = binder_commands::get_binder_relationship(
                ctx,
                &binder,
                &BinderRelationshipField::BinderItems,
            ) else {
                continue;
            };
            let Some(pos) = order.iter().position(|&x| x == i) else {
                continue;
            };
            let Some(it) = self.item_dto(i) else {
                continue;
            };
            let new_indent = if delta > 0 {
                let rows: HashMap<u64, (i64, bool)> =
                    binder_item_commands::get_binder_item_multi(ctx, &order)
                        .unwrap_or_default()
                        .into_iter()
                        .flatten()
                        .map(|r| (r.id, (r.indent, r.activated)))
                        .collect();
                let Some((new_indent, in_front_of)) =
                    indent_target(&order, |id| rows.get(&id).copied(), pos)
                else {
                    continue;
                };
                if let Some(anchor) = in_front_of {
                    self.indent_in_front_of(i, anchor, new_indent, stack);
                    continue;
                }
                new_indent
            } else {
                (it.indent - 1).max(0)
            };
            if new_indent != it.indent {
                let mut dto = update_item_dto(&it);
                dto.indent = new_indent;
                let _ = binder_item_commands::update_binder_item(ctx, stack, &dto);
            }
        }
        if composite {
            undo_redo_commands::end_composite(ctx);
        }
        self.reload();
    }

    /// Indent `item` to `indent` after moving it, with its subtree, in front of the
    /// trashed row `anchor`, as one undo step.
    ///
    /// Indented where it is, the row would land inside the trashed row's subtree: shown
    /// under the live row above, stored under the hidden one, deleted with it when the
    /// trash is emptied, and moved under it if it is restored. In front of it, what is
    /// stored is what the writer sees.
    fn indent_in_front_of(&self, item: u64, anchor: u64, indent: i64, stack: Option<u64>) {
        let ctx = &*self.app_ctx;
        let grouped = undo_redo_commands::begin_composite(ctx, stack).is_ok();
        let moved = binder_item_management_commands::move_items(
            ctx,
            stack,
            &MoveDto {
                item_ids: vec![item],
                target_id: Some(anchor),
                target_is_binder: false,
                move_place: MovePlace::Before,
            },
        );
        match moved {
            Ok(()) => {
                // Re-read: the move rebases the block onto the anchor's indent.
                if let Some(it) = self.item_dto(item)
                    && it.indent != indent
                {
                    let mut dto = update_item_dto(&it);
                    dto.indent = indent;
                    if let Err(e) = binder_item_commands::update_binder_item(ctx, stack, &dto) {
                        eprintln!("skribisto: indent: could not indent row {item}: {e}");
                    }
                }
            }
            // Indenting in place instead would hide the row inside the trash: do nothing.
            Err(e) => eprintln!("skribisto: indent: could not move row {item}: {e}"),
        }
        if grouped {
            undo_redo_commands::end_composite(ctx);
        }
    }
}

/// What Indent does to the row at `order[pos]`: its new indent, and the trashed row it
/// must first move in front of, if any. `None` when Indent changes nothing.
///
/// `row` gives each id's `(indent, live)`. The cap comes from the nearest **live** row
/// above, the one the binder tree shows right above this row: trashed rows in between
/// are hidden, so the writer indents against that live row, never against one of them.
/// A row with no live row above it is the first of its level and cannot be indented.
///
/// Indented in place, the row would sit inside the subtree of any trashed row in
/// between that is shallower than its new indent. The earliest such row is returned:
/// moved in front of it, the row follows only trashed rows at least as deep as itself,
/// so it nests under the live row above, exactly as shown.
fn indent_target(
    order: &[u64],
    row: impl Fn(u64) -> Option<(i64, bool)>,
    pos: usize,
) -> Option<(i64, Option<u64>)> {
    let (own, _) = row(*order.get(pos)?)?;
    // Trashed rows between this row and the live row above, nearest first.
    let mut hidden: Vec<(u64, i64)> = Vec::new();
    let mut live_above = None;
    for &id in order[..pos].iter().rev() {
        match row(id) {
            Some((indent, true)) => {
                live_above = Some(indent);
                break;
            }
            Some((indent, false)) => hidden.push((id, indent)),
            None => {}
        }
    }
    let new = (own + 1).min(live_above? + 1);
    if new <= own {
        return None;
    }
    let in_front_of = hidden
        .iter()
        .rev()
        .find(|(_, indent)| *indent < new)
        .map(|(id, _)| *id);
    Some((new, in_front_of))
}

/// Apply a single-item move through the backend (undoable). Free function so the
/// model's reorder closure can call it without capturing the view-model (which
/// would create an `Rc` cycle model → closure → vm → model).
pub(crate) fn apply_move(
    ctx: &AppContext,
    stack: Option<u64>,
    item_id: u64,
    target_id: u64,
    target_is_binder: bool,
    place: DropPosition,
) -> anyhow::Result<()> {
    let move_place = match place {
        DropPosition::Before => MovePlace::Before,
        DropPosition::After => MovePlace::After,
        DropPosition::Into => MovePlace::Into,
    };
    binder_item_management_commands::move_items(
        ctx,
        stack,
        &MoveDto {
            item_ids: vec![item_id],
            target_id: Some(target_id),
            target_is_binder,
            move_place,
        },
    )
}

/// The redundancy filter itself, split out from the backend reads so it can be tested.
///
/// A row qualifies only if it carries an ordinal at all (so scenes, notes and anything the
/// writer excluded are never candidates) and its title merely restates that ordinal, judged
/// in the language the row is actually written in — its own tag if it has one, else the
/// Work's, which is the resolution the exporter's `HeadingLanguage::Auto` performs per row.
/// Getting that wrong in either direction is what makes this worth isolating: an English
/// manuscript must not have "Chapitre 3" cleared, and a French one must.
fn redundant_of(
    items: &[frontend::direct_access::BinderItemDto],
    numbers: &HashMap<u64, skribisto_model::numbering::Numbered>,
    work_langs: &[String],
) -> Vec<(u64, String)> {
    let mut out = Vec::new();
    for it in items {
        let Some(n) = numbers.get(&it.id) else {
            continue;
        };
        let tags: &[String] = if it.dict_language.iter().any(|t| !t.is_empty()) {
            &it.dict_language
        } else {
            work_langs
        };
        let lang = skribisto_model::language::primary(tags);
        if !it.title.trim().is_empty()
            && headings::is_redundant_number_title(&it.title, lang, n.level, n.number())
        {
            out.push((it.id, it.title.clone()));
        }
    }
    out
}

#[cfg(test)]
mod tests;
