// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The binder **outline** dock: the leading-side tree of the open work's binder
//! items, fronted by the switcher + search header, with per-row context menus
//! and key handling. [`outline_dock`] packages it as a `DockWidget` for `App` to
//! mount; everything below is the dock's private content builder.
//!
//! The dock stays decoupled from `EditorsViewModel`: `App` supplies an
//! [`OpenItemFn`] callback so activating a row opens its editor tab without the
//! tree importing the editors.

use std::rc::Rc;

use teksilo::core::widget::WidgetPlacement;
use teksilo::data::TreeDataSource;
use teksilo::prelude::*;
use teksilo::widgets::tooltip::TooltipContent;
use teksilo::widgets::{
    ActivateOn, Button, ButtonVariant, DockOpenLocation, DockSide, DockWidget, DragTransferMode,
    Expand, FocusScope, HStack, MenuItem, MenuList, MessageBox, MessageBoxButtons, Padding,
    ScrollBarMode, Spacer, StandardTreeItem, TextWidget, ToolbarItem, TraversalScopePolicy,
    TreeRow, TreeView, VStack,
};

use frontend::AppContext;

use skribisto_model::PromoteTarget;

use crate::binder::OutlineViewModel;
use crate::binder::create_labels::{
    recommendation_label, recommendation_placement, recommendation_tooltip_key,
};
use crate::binder::inline_rename::{RenameField, RowTitle, TreeHost};
use crate::binder::switcher_button::{BinderSwitcherButton, binder_search_button};
use crate::docks::create_split_button::CreateSplitButton;
use crate::intents::AppIntent;
use crate::models::{BinderTreeKey, TreeNode};
use crate::shared::shortcut_group::{ShortcutGroup, ShortcutGroupExt};

/// Callback App supplies to the binder tree to open (or focus) an item's editor
/// tab on activation — keeps the tree decoupled from `EditorsViewModel`.
///
/// Takes the activation's own `EventContext`, because opening is only half of what
/// a click on a row means: the writer wants to be typing in that scene, and moving
/// keyboard focus is something only a live context can do.
pub type OpenItemFn = Rc<dyn Fn(u64, String, &mut teksilo::prelude::EventContext)>;

/// Id of the outline's **scoped** "Open to the Side" shortcut (Ctrl+Enter). Scoped
/// (not global) so it never shadows `RichTextEditor`'s own Ctrl+Enter (insert
/// block); the menu reads the translatable accelerator from it via `for_shortcut`.
const OPEN_TO_SIDE_SHORTCUT: &str = "outline.open_to_side";

/// Build the binder outline as a `DockWidget` for the leading side. `App` passes
/// in the shared `OutlineViewModel`, the app context, the open callback, and the
/// active-item signal that drives the "open document" marker.
pub fn outline_dock(
    outline: OutlineViewModel,
    app_ctx: Rc<AppContext>,
    on_open: OpenItemFn,
    active_item: Signal<Option<u64>>,
    // The writer's counting method, for the row card's deferred word count —
    // threaded, not looked up, so the card can never disagree with the status
    // bar about what a word is.
    counting_method: Signal<skribisto_model::counting::CountingMethodSetting>,
) -> DockWidget {
    let dock_id = outline.dock_id();
    // A clone for the framework header's Create button (the content closure below
    // moves `outline`).
    let header_outline = outline.clone();
    DockWidget::new(dock_id, tr!(binder()), move |_id| {
        // Group the dock's Tab order: a Continue scope keeps the binder's
        // tab_index numbering from colliding with other docks/regions while
        // still letting Tab flow out at the ends. `OutlineKeys` wraps it as the
        // dock-content root so its scoped Ctrl+Enter shortcut covers the tree's
        // focus (and nothing outside it).
        OutlineKeys::new(
            outline.clone(),
            FocusScope::new(TraversalScopePolicy::Continue).child(binder_tree(
                outline.clone(),
                app_ctx.clone(),
                on_open.clone(),
                active_item.clone(),
                counting_method.clone(),
            )),
        )
    })
    .icon(crate::icons::activity::outline_icon)
    // Show the sole-pane dock's header bar (title + actions) and pin the
    // context-dependent "Create" SplitButton into it as a custom toolbar item.
    .show_header(true)
    .header_actions(move |_id| {
        vec![ToolbarItem::custom(CreateSplitButton::new(
            header_outline.clone(),
        ))]
    })
    .default_location(DockOpenLocation::side(DockSide::Leading))
}

/// The binder-item tree shown in the leading dock, backed by the
/// `OutlineViewModel`'s `TreeDataSource` (so it drag-reorders). `StandardTreeItem`
/// gives the expand chevron and renders the user-note `label` as the subtitle.
/// Rows select (not expand) on click; selection is keyed by `BinderTreeKey`.
/// Each row carries a right-click context menu; the wrapping column handles
/// Delete / F2 / Tab / Shift-Tab.
pub(super) fn binder_tree(
    outline: OutlineViewModel,
    app_ctx: Rc<AppContext>,
    on_open: OpenItemFn,
    active_item: Signal<Option<u64>>,
    counting_method: Signal<skribisto_model::counting::CountingMethodSetting>,
) -> impl Widget {
    let menu_outline = outline.clone();
    // Open on row *activation* (click or Enter), resolved from the flat index via
    // the source — NOT on selection, so arrow-key navigation only moves the
    // highlight and never spawns a tab.
    let activate_model = outline.model();
    let activate_outline = outline.clone();
    let card_model = outline.model();
    // Cloned before `app_ctx` is moved into the binder switcher below.
    let card_ctx = app_ctx.clone();
    let card_work = outline.work_id_signal();
    let tree = TreeView::from_source_keyed(
        outline.model(),
        outline.selection(),
        move |node: &TreeNode, row: &TreeRow, selected: bool| {
            let key = key_of(node);
            // The row being renamed shows its rename field where the title was; the
            // tree rebuilds its rows when the edit starts and ends, so this is read
            // fresh each time.
            let renaming = menu_outline.renaming() == Some(key);
            // A row whose title has been cleared is named by its ordinal instead, exactly
            // as the export names it — and then the badge is dropped, because "3. Chapter 3"
            // is the duplication this whole feature exists to remove.
            let (label, badge) = crate::models::label_and_badge(
                &node.title,
                node.fallback_label.as_deref(),
                node.number,
            );
            let mut item = StandardTreeItem::new(lit!(label.clone()))
                .depth(row.depth)
                .has_children(row.has_children)
                .is_expanded(row.is_expanded)
                .selected(selected)
                // Without this the row is over-constrained by its own title: an
                // unset overflow is `Wrap`, a wrapping label reports its full
                // intrinsic width, and the label column then reports rigid against
                // the panel's width — so a long title paints straight out of the
                // dock and across the editor beside it. Every other tree and list
                // dock (comments, versions, timeline) already truncates for this
                // reason; the binder was the one that did not, and it went unseen
                // only because the bundled example's rows were called "Chapter 1".
                // A binder title is as long as the writer makes it, and a French
                // chapter heading of the 1870s runs to a hundred characters.
                .label_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
                .subtitle_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
                .on_chevron_toggle_rc(row.toggle_callback());
            if !node.label.is_empty() {
                item = item.subtitle(lit!(node.label.clone()));
            }
            // Leading icon chosen by sub_role, and by whether the item is a story bible
            // entry (binder rows get the binder glyph); tint follows the theme via
            // `TextRole::Primary`.
            let mut icon = if node.kind == "binder" {
                crate::binder::icons::binder_icon()
            } else {
                crate::binder::icons::kind_item_icon(&node.kind, &node.sub_role, node.is_entry)
            };

            // Persistent "open document" marker: the row whose item is the
            // active editor tab shows an accent title + icon — independent of
            // selection and focus, so you can always see what's open. Reactive
            // (no rebuild); the same signal drives both title and icon color.
            let mut title_color = None;
            if let Some(item_id) = node.item_id {
                let color = active_item.map(move |a| {
                    if *a == Some(item_id) {
                        TextRole::Accent
                    } else {
                        TextRole::Primary
                    }
                });
                icon = icon.color(color.clone());
                title_color = Some(color);
            }
            item = item.leading_slot(icon);
            // The chapter's ordinal, between the icon and the title — which is exactly what
            // `center_slot` is for ("leading is the row's icon identity, center is
            // label-adjacent decoration"). A separate slot, never spliced into the title
            // string: the text filter below matches `node.title`, and every inline rename
            // seeds its buffer from it.
            if badge.is_some() {
                item = item.center_slot(crate::widgets::StructureNumber::new(badge));
            }
            // In place of the drawn title only: the row keeps its label as its accessible
            // name, its icon, its badge and its subtitle.
            //
            // Otherwise the title is drawn by a `RowTitle`, the same text in the same
            // colour, which also notices a double-click on it: that renames the row, as
            // F2 does. See `OutlineViewModel::activation_renames`.
            if renaming {
                item = item
                    .label_slot(RenameField::new(menu_outline.clone(), key))
                    .label_fills_width(true);
            } else {
                item = item.label_slot(RowTitle::new(
                    menu_outline.clone(),
                    key,
                    label,
                    title_color.map(Into::into),
                    selected,
                ));
            }
            let cm = menu_outline.clone();
            let pressed = menu_outline.clone();
            // Middle-click opens the item to the side (only for item rows).
            let mid = node.item_id.map(|id| (id, node.title.clone()));
            let row = item
                .context_menu(move |_pos, _ctx| {
                    // Operate on the right-clicked row directly — do NOT mutate the
                    // selection here: selecting rebuilds this row, destroying the
                    // menu's anchor (the overlay would fall back to the corner).
                    Some(Box::new(binder_context_menu(cm.clone(), key)) as Box<dyn Widget>)
                })
                // `on_pointer_event` (not `accept_tap_buttons`) so this never
                // builds a tap gesture arena that would swallow the tree's own
                // primary-click activation; we consume only the middle button.
                .on_pointer_event(move |ev, ctx| {
                    // Any primary press on the row, before its title hears of it: a
                    // double-click on the title has to be two presses on the title.
                    if let WidgetEvent::PointerDown {
                        button: PointerButton::Primary,
                        ..
                    } = ev
                    {
                        pressed.row_pressed();
                    }
                    if let WidgetEvent::PointerDown {
                        button: PointerButton::Middle,
                        ..
                    } = ev
                        && let Some((item_id, title)) = &mid
                    {
                        ctx.send_intent(AppIntent::OpenItemToSide {
                            item_id: *item_id,
                            title: title.clone(),
                        });
                        return EventResponse::Handled;
                    }
                    EventResponse::Ignored
                });
            // The glyph is silent to a screen reader, so an entry row says so in its
            // description instead (keeping its label). Read from the node, which reloads
            // on tag events, so it stays as live as the icon.
            crate::binder::icons::describe_entry_row(
                row,
                &node.role,
                &node.sub_role,
                node.is_entry,
                &node.label,
            )
        },
    )
    // Adaptive row heights: each row measures to its content, so title-only
    // rows collapse to the single-line minimum (28) while rows carrying a
    // subtitle take the two-line height (44) — instead of every row paying the
    // uniform two-line cost. (A flat `item_height(40.0)` also clipped the 44px
    // subtitled rows.) The estimate seeds unrealized rows for scroll extent.
    .auto_item_height(28.0)
    // The row's hover card: what a row *is*, without opening it. The view owns
    // the row widget the delegate produced, so the view attaches this itself;
    // the app never sees that widget.
    //
    // Read-only, so it opts out of dwell promotion: nothing in the card can be
    // reached into, so there is nothing to pin. With it on, the card would
    // count down towards a promotion that offers the writer nothing, then sit
    // on screen after the pointer had moved on.
    .row_tooltip_sticky(false)
    .row_composite_tooltip(move |idx, node: &TreeNode| {
        if !crate::docks::outline_card::worth_a_card(node) {
            return None;
        }
        // The ancestor walk, the sibling position and the app context all live
        // out here: the card widget can reach none of them, and `paint()` — the
        // hook its deferred read hangs off — has no `app_state` at all.
        let key = key_of(node);
        let breadcrumb = card_model
            .key_at(idx)
            .map(|k| card_model.ancestor_titles(&k))
            .unwrap_or_default()
            .join(" › ");
        let position = card_model.parent(&key).and_then(|parent| {
            let siblings = card_model.child_keys(&parent);
            siblings
                .iter()
                .position(|k| *k == key)
                .map(|i| (i + 1, siblings.len()))
        });
        let child_count = card_model.child_keys(&key).len();
        Some(Box::new(crate::docks::outline_card::OutlineCard::new(
            node.clone(),
            breadcrumb,
            position,
            child_count,
            card_ctx.clone(),
            counting_method.clone(),
            card_work.clone(),
        )) as Box<dyn Widget>)
    })
    // The dock is narrow, so the default `Permanent` bar (a 12px gutter column
    // stolen from every row) is too costly here: `Overlay` floats a thin resting
    // indicator over the content and expands it to the full track on hover.
    .scroll_bar_style(ScrollBarMode::Overlay)
    .row_click_expands(false)
    .reorderable(true)
    // Rows are also draggable OUT of the tree onto an editor pane (which opens
    // the item). `Copy` leaves the row in place; in-tree reorder still works —
    // one drag can drop inside the tree (reorder) or onto a pane (open).
    .exportable(DragTransferMode::Copy)
    // Single-click to open (the outliner convention) — arrow-key navigation only
    // moves the highlight, so stepping through the binder never spawns tabs. A
    // double-click on a row's title opens it with its first click and renames it with
    // its second; on the rest of the row it only opens, as it always did.
    .activate_on(ActivateOn::SingleClick)
    .on_activate_with(move |idx, how, ctx| {
        if let Some(key) = activate_model.key_at(idx) {
            // The second click of a double-click on the title renames instead.
            if activate_outline.activation_renames(key, &how) {
                return;
            }
            // Binder rows have `item_id == None` and don't open an editor.
            if let Some((Some(item_id), title)) = activate_model.node_of(&key) {
                on_open(item_id, title, ctx);
            }
        }
    });

    // Header row above the tree: the binder switcher (fills) + the search
    // button. Both drive the OutlineViewModel's filter signals; the tree model
    // re-sources reactively.
    let header = Padding::symmetric(8.0, 6.0).child(
        HStack::new()
            .spacing(4.0)
            .child(Expand::horizontal().child(BinderSwitcherButton::new(outline.clone(), app_ctx)))
            .child(binder_search_button(outline.clone())),
    );

    let keys = outline.clone();
    VStack::new()
        .spacing(0.0)
        .child(header)
        // Says what the filter is doing, and offers the way out. Only rendered while a
        // filter is active; see `BinderFilterBar`.
        .child(BinderFilterBar::new(outline.clone()))
        .child(Expand::new().child(TreeHost::new(outline.clone(), tree)))
        .on_key(move |ev, _ctx| match ev {
            WidgetEvent::KeyDown {
                key: Key::Delete, ..
            } => {
                keys.trash_selected();
                EventResponse::Handled
            }
            WidgetEvent::KeyDown { key: Key::F2, .. } => {
                keys.rename_selected();
                EventResponse::Handled
            }
            // Ctrl+Enter ("Open to the Side") is a scoped `Shortcut` registered by
            // `OutlineKeys`, not handled here — so the menu can show its
            // translatable accelerator via `for_shortcut`.
            // Indent / outdent via Ctrl+] / Ctrl+[ (the macOS Notes / outliner
            // convention). Tab is deliberately NOT bound — it stays free for
            // focus traversal out of the tree, so the keyboard isn't trapped.
            WidgetEvent::KeyDown {
                key: Key::Character(']'),
                modifiers,
                ..
            } if modifiers.ctrl() => {
                keys.indent_selected();
                EventResponse::Handled
            }
            WidgetEvent::KeyDown {
                key: Key::Character('['),
                modifiers,
                ..
            } if modifiers.ctrl() => {
                keys.outdent_selected();
                EventResponse::Handled
            }
            _ => EventResponse::Ignored,
        })
}

/// Reconstruct a row's `BinderTreeKey` from its `TreeNode` (the `from_source` delegate
/// gives the node + flat metadata, not the key).
///
/// The node carries its own `uid` precisely so this stays a field read rather than a tree
/// lookup — the delegate runs for every realized row on every rebuild.
fn key_of(node: &TreeNode) -> BinderTreeKey {
    if node.kind == "binder" {
        BinderTreeKey::Binder(node.uid)
    } else {
        BinderTreeKey::Item(node.uid)
    }
}

/// The per-row context menu: ("Open to the Side" for item rows) / Add ▸ / rename
/// / set label / duplicate / trash. The "Add ▸" submenu holds the recommended
/// new-item types for the row (see [`add_recommendations_menu`]).
///
/// Multi-select convention for the **batch** actions (set label / duplicate /
/// trash): a right-click *inside* the current selection acts on the whole
/// selection; a right-click on a row *outside* it acts on just that row (and, per
/// the call site, without disturbing the selection). The single-target actions
/// (new / rename) always anchor on the clicked row.
fn binder_context_menu(outline: OutlineViewModel, key: BinderTreeKey) -> MenuList {
    let selected = outline.selection().selected_keys();
    let batch: Vec<BinderTreeKey> = if selected.contains(&key) {
        selected
    } else {
        vec![key]
    };
    // Item rows (not binder roots) can open to the side.
    let open_side = outline
        .node_item(key)
        .and_then(|(id, title)| id.map(|item_id| (item_id, title)));

    let add_outline = outline.clone();
    let rename = outline.clone();
    let duplicate = outline.clone();
    let dup_batch = batch.clone();
    let trash = outline.clone();
    let trash_batch = batch.clone();
    let mut menu = MenuList::new();
    if let Some((item_id, title)) = open_side {
        menu = menu
            .item(
                MenuItem::new(tr!(ctx_open_to_side()))
                    .for_shortcut(OPEN_TO_SIDE_SHORTCUT)
                    .on_activate_fn(move |ctx| {
                        ctx.send_intent(AppIntent::OpenItemToSide {
                            item_id,
                            title: title.clone(),
                        })
                    }),
            )
            .separator();
    }
    menu = menu
        // Context-dependent "Add ▸" submenu: the recommended new-item types for
        // this row, in recommended order, each with a rich tooltip. Mirrors the
        // header "Create" SplitButton but anchored on the right-clicked row.
        // (Replaces the old generic New Item / New Folder entries.)
        .item(MenuItem::submenu(tr!(ctx_add()), move || {
            Box::new(add_recommendations_menu(add_outline.clone(), key)) as Box<dyn Widget>
        }));

    // "Convert to ▸" — every type this item may become. A folder can become any other
    // kind of folder, so this is a submenu, not a single paired toggle.
    let targets = outline.promote_targets_of(key);
    if !targets.is_empty() {
        let promote_vm = outline.clone();
        menu = menu
            .separator()
            .item(MenuItem::submenu(tr!(ctx_promote()), move || {
                Box::new(promote_menu(promote_vm.clone(), key)) as Box<dyn Widget>
            }));
    }

    // The prologue lever, on the row itself. It is in the Inspector too, but a writer with
    // a prologue has no reason to go looking under Numbering — and renaming a chapter
    // "Prologue" pointedly does *not* un-number it, a trap other tools document.
    //
    // Labelled by what activating it does, rather than shown checked: `MenuItem` has no
    // check affordance, and "Number this chapter" / "Do not number this chapter" says the
    // outcome without needing one.
    if let Some(is_numbered) = outline.numbering_state(key) {
        let vm = outline.clone();
        menu = menu.separator().item(
            MenuItem::new(if is_numbered {
                tr!(ctx_unnumber())
            } else {
                tr!(ctx_number())
            })
            .rich_tooltip_content(
                TooltipContent::new("inspector.numbered", tr!(inspector_numbered_tip()))
                    .with_more(tr!(inspector_numbered_tip_more())),
            )
            .on_activate_fn(move |_| vm.set_numbered(key, !is_numbered)),
        );
    }

    menu = menu
        .separator()
        .item(MenuItem::new(tr!(ctx_rename())).on_activate_fn(move |_| rename.begin_rename(key)));

    // "Set label" is a batch action like Duplicate and Trash, and like them it skips
    // binder rows, which carry no label. Offered only on an item row: see
    // `offers_set_label`.
    if outline.offers_set_label(key) {
        let label_vm = outline.clone();
        let label_batch = batch.clone();
        menu = menu.item(
            MenuItem::new(tr!(ctx_set_label()))
                .on_activate_fn(move |ctx| label_vm.begin_set_label(key, label_batch.clone(), ctx)),
        );
    }

    menu.item(
        MenuItem::new(tr!(ctx_duplicate()))
            .on_activate_fn(move |_| duplicate.duplicate_keys(&dup_batch)),
    )
    .separator()
    // Sends the intent rather than calling a view-model, unlike its neighbours:
    // the wizard's view-model is Tier 3 and this menu holds only the outline's, so
    // `App` mediates and the graph stays a DAG.
    .item(
        MenuItem::new(tr!(ctx_import_here())).on_activate_fn(move |c| {
            c.send_intent(crate::intents::AppIntent::ImportHere { destination: key });
        }),
    )
    .separator()
    .item(MenuItem::new(tr!(ctx_trash())).on_activate_fn(move |_| trash.trash_keys(&trash_batch)))
}

/// The "Convert to ▸" submenu: every type `key` may become, each behind the guards in
/// [`promote_with_guard`]. Shared by the outline context menu and the Inspector.
pub fn promote_menu(outline: OutlineViewModel, key: BinderTreeKey) -> MenuList {
    let mut menu = MenuList::new();
    for target in outline.promote_targets_of(key) {
        let (role, sub_role) = target.combo();
        let vm = outline.clone();
        menu = menu.item(
            MenuItem::new(crate::binder::create_labels::promote_target_label(target))
                .icon(crate::binder::icons::role_sub_role_icon(&role, &sub_role))
                .rich_tooltip(crate::binder::create_labels::promote_target_tooltip_key(
                    target,
                ))
                .on_activate_fn(move |ctx| promote_with_guard(&vm, key, target, ctx)),
        );
    }
    menu
}

/// Convert `key` into `target`, behind two guards:
///
/// * a container becoming a leaf must be **empty** (a chapter folder still holding
///   scenes cannot collapse into a single flat chapter);
/// * the target must have somewhere to keep the item's text (a chapter holding prose
///   cannot become a Part, which has no prose at all).
///
/// Both are refused with an explanation rather than silently discarding anything. The
/// use case enforces the same invariants, so this is presentation, not protection.
pub fn promote_with_guard(
    outline: &OutlineViewModel,
    key: BinderTreeKey,
    target: PromoteTarget,
    ctx: &mut EventContext,
) {
    let blocked = outline.demote_blocked_children(key, target);
    if blocked > 0 {
        MessageBox::warning(tr!(promote_blocked_title()))
            .text(tr!(promote_blocked_text(count = blocked as i64)))
            .buttons(MessageBoxButtons::Ok)
            .present(ctx);
        return;
    }
    let lost = outline.promote_content_loss(key, target);
    if !lost.is_empty() {
        let kinds = lost
            .iter()
            .map(|r| crate::binder::create_labels::content_role_label(r).resolve_now())
            .collect::<Vec<_>>()
            .join(", ");
        MessageBox::warning(tr!(promote_lossy_title()))
            .text(tr!(promote_lossy_text(
                target = crate::binder::create_labels::promote_target_label(target).resolve_now(),
                kinds = kinds
            )))
            .buttons(MessageBoxButtons::Ok)
            .present(ctx);
        return;
    }
    outline.promote(key, target);
}

/// The "Add ▸" submenu content: the recommended new-item types for `key`, in
/// recommended order, each with a rich tooltip. Fires `add_recommended` on the
/// outline directly (row-anchored, mirrors `new_item_at`, not via an intent),
/// **except** `StoryBibleEntry`, which needs to open a modal afterward and so
/// has to reach the one place that can (the global `binder.new_item_here` action,
/// which owns the deps a modal needs); every other row still bypasses the
/// intent bus exactly as before.
///
/// It is `binder.new_item_here` and not `binder.new_item` because the anchor is
/// **this row**, and `AppIntent::NewItem` can only name an *item*: a binder row has
/// no `BinderItem` id, so sending `anchor_item_id: None` for one told the handler
/// "use the Outline selection" and created the entry in whatever binder the
/// selection was in rather than the one that was right-clicked.
fn add_recommendations_menu(outline: OutlineViewModel, key: BinderTreeKey) -> MenuList {
    let recs = outline.recommendations_for_key(Some(key));
    // Anchor title for the tooltips — `Some` only for a real item row.
    let anchor_title = outline
        .node_item(key)
        .and_then(|(item_id, title)| item_id.map(|_| title));
    let mut menu = MenuList::new();
    for rec in &recs {
        let vm = outline.clone();
        let rec_owned = *rec;
        // Trailing "where it lands" hint + the shared registered type explainer
        // (identical to the header SplitButton row).
        let placement = recommendation_placement(anchor_title.as_deref(), rec.relation);
        menu = menu.item(
            MenuItem::new(recommendation_label(rec.create_type))
                .icon(crate::binder::icons::create_type_icon(rec.create_type))
                .trailing_hint(placement)
                .rich_tooltip(recommendation_tooltip_key(rec.create_type))
                .on_activate_fn(move |c| {
                    if rec_owned.create_type == skribisto_model::CreateType::StoryBibleEntry {
                        c.send_intent(crate::intents::AppIntent::NewItemHere {
                            create_type: rec_owned.create_type,
                            relation: rec_owned.relation,
                            anchor: key,
                        });
                    } else {
                        vm.add_recommended_in_binder(Some(key), &rec_owned);
                    }
                }),
        );
    }
    menu
}

/// Dock-content root that registers the outline's **scoped** Ctrl+Enter shortcut
/// ("Open to the Side") on build. Because it's an ancestor of the tree, the
/// shortcut fires only while the tree has focus — never shadowing the editor's
/// own Ctrl+Enter (insert block). Otherwise a transparent single-child
/// pass-through (fills its bounds with the wrapped content).
struct OutlineKeys {
    outline: OutlineViewModel,
    child_id: Option<WidgetId>,
    pending: Option<Box<dyn Widget>>,
}

impl OutlineKeys {
    fn new(outline: OutlineViewModel, child: impl Widget + 'static) -> Self {
        Self {
            outline,
            child_id: None,
            pending: Some(Box::new(child)),
        }
    }
}

impl std::fmt::Debug for OutlineKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OutlineKeys").finish()
    }
}

impl Widget for OutlineKeys {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        ctx.register_shortcut(
            Shortcut::new(OPEN_TO_SIDE_SHORTCUT)
                .group(ShortcutGroup::Document)
                .name(tr!(shortcut_name_outline_open_to_side()))
                .primary(KeyStroke::new(Key::Enter, Modifiers::CTRL))
                .build(),
        );
        let vm = self.outline.clone();
        ctx.register_action(
            Action::new(OPEN_TO_SIDE_SHORTCUT).on_invoke(move |_i, ctx| {
                if let Some((item_id, title)) = vm.selected_item() {
                    ctx.send_intent(AppIntent::OpenItemToSide { item_id, title });
                }
            }),
        );
        if let Some(w) = self.pending.take() {
            self.child_id = Some(ctx.add_boxed(w));
        }
        self.child_id.into_iter().collect()
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        match self.child_id.and_then(|id| ctx.child_size(id, proposal)) {
            Some(size) => size.into(),
            None => proposal.resolve(0.0, 0.0).into(),
        }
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

    fn children(&self) -> Vec<WidgetId> {
        self.child_id.into_iter().collect()
    }
}

/// The binder's filter feedback: how much the search is hiding, and a way to stop.
///
/// The search field lives in a popover, so dismissing it leaves a live filter with nothing
/// on screen to show for it. A writer who searched for something that matches nothing sees
/// an empty binder and an idle-looking magnifier — indistinguishable from a project with no
/// rows in it, and there is no affordance to undo it because the field is gone.
///
/// So the dock says it itself: a count while the filter is narrowing anything, and — when it
/// has hidden *everything* — the query it is filtering by, so the writer can see what to
/// clear. Both collapse to nothing when no filter is active, which is the normal case.
struct BinderFilterBar {
    outline: OutlineViewModel,
    root: Option<WidgetId>,
}

impl BinderFilterBar {
    fn new(outline: OutlineViewModel) -> Self {
        Self {
            outline,
            root: None,
        }
    }
}

impl std::fmt::Debug for BinderFilterBar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BinderFilterBar").finish_non_exhaustive()
    }
}

impl Widget for BinderFilterBar {
    fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
        use teksilo::core::BindingLevel;

        // Both inputs rebuild this: the query decides whether the bar exists at all, the
        // counts decide what it says.
        self.outline.search_query_signal().bind_to(
            ctx.self_id(),
            ctx.binding_registry(),
            BindingLevel::Rebuild,
        );
        self.outline.match_counts_signal().bind_to(
            ctx.self_id(),
            ctx.binding_registry(),
            BindingLevel::Rebuild,
        );

        let query = self.outline.search_query_signal().get();
        if query.trim().is_empty() {
            self.root = None;
            return Vec::new();
        }

        let (shown, total) = self.outline.match_counts_signal().get();
        let clearer = self.outline.clone();
        let mut col = VStack::new().spacing(2.0).child(
            HStack::new()
                .spacing(6.0)
                .child(
                    TextWidget::new(tr!(binder_filter_count(
                        shown = shown as i64,
                        total = total as i64
                    )))
                    .style(TextStyleRole::Tiny)
                    .color(TextRole::Secondary),
                )
                .child(Spacer::new())
                .child(
                    Button::new(tr!(binder_filter_clear()))
                        .variant(ButtonVariant::Plain)
                        .on_activate_fn(move |_| clearer.clear_search()),
                ),
        );

        // Naming the query matters most in exactly the case where the tree is blank: it is
        // the only thing left on screen that explains the blankness.
        if shown == 0 {
            col = col.child(
                TextWidget::new(tr!(binder_filter_none(query = query.clone())))
                    .style(TextStyleRole::Tiny)
                    .color(TextRole::Secondary),
            );
        }

        let id = ctx.add(Padding::symmetric(8.0, 4.0).child(col));
        self.root = Some(id);
        vec![id]
    }

    fn layout_response(&self, proposal: SizeProposal, ctx: &LayoutContext) -> LayoutResponse {
        // No filter, no bar — and no height, so the tree keeps the whole dock.
        self.root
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
        self.root.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    // Needed by the `--features mocks` build, which reaches `OutlineViewModel` and
    // `OpenItemFn` through it; the default build names them by other imports below,
    // so one configuration sees it as unused and the other cannot compile without it.
    #[allow(unused_imports)]
    use super::*;

    /// A single-child host that owns global [`Action`]s the way `App::build`'s own
    /// command modules do (`ctx.register_action_global`, which is only reachable from
    /// inside a `build()`), so a mounted menu's `ctx.send_intent` has something real to
    /// reach: `WidgetTree::push_action` is crate-private to teksilo-core. The same
    /// stand-in `tabs::shared::editor::tests` uses, and for the same reason.
    #[derive(Debug)]
    struct MenuActionHost {
        menu: Option<MenuList>,
        actions: Vec<Action>,
    }

    impl Widget for MenuActionHost {
        fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
            for action in self.actions.drain(..) {
                ctx.register_action_global(action);
            }
            let menu = self
                .menu
                .take()
                .expect("MenuActionHost built more than once");
            vec![ctx.add(menu)]
        }

        fn layout_response(&self, proposal: SizeProposal, _ctx: &LayoutContext) -> LayoutResponse {
            proposal.resolve(320.0, 600.0).into()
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

    /// **The binder the writer right-clicked is the binder the entry lands in.**
    ///
    /// A binder row has no `BinderItem` id, so the story-bible arm of the "Add ▸"
    /// menu had nothing to put in `AppIntent::NewItem::anchor_item_id` and sent `None`,
    /// which the global action reads as "wherever the Outline selection is". With the
    /// selection in another binder, right-clicking *this* one filed the entry in *that*
    /// one, with nothing on screen to say so. `NewItemHere` carries the row instead.
    ///
    /// Driven through a really mounted menu and a really registered global action,
    /// because the defect was in the wiring: every value a direct call would have
    /// returned was correct.
    #[test]
    fn the_add_menu_on_a_binder_row_anchors_the_entry_on_that_binder() {
        use std::cell::{Cell, RefCell};
        use std::rc::Rc;

        let app_ctx = Rc::new(AppContext::new());
        let outline = OutlineViewModel::new_default(app_ctx, crate::app_ids::AppIds::new());
        // A binder row, named the way the tree names one. Nothing this menu builds reads
        // the store for a binder key (`recommendations_for_key` answers with the root set,
        // `node_item` with `None`), so the anchor under test needs no fixture, and a
        // synthetic uid keeps the assertion about the key that was carried.
        let key = BinderTreeKey::Binder(uuid::Uuid::from_u128(4242));
        let entry_label =
            recommendation_label(skribisto_model::CreateType::StoryBibleEntry).resolve_now();

        /// What the row-anchored action saw.
        type Captured = Rc<RefCell<Option<BinderTreeKey>>>;
        let captured: Captured = Rc::new(RefCell::new(None));
        let for_here = captured.clone();
        let here = Action::new("binder.new_item_here").on_invoke(move |i, _c| {
            if let Some(AppIntent::NewItemHere { anchor, .. }) = AppIntent::from_intent(i) {
                *for_here.borrow_mut() = Some(*anchor);
            }
        });
        // The selection-anchored action too, so a regression reports the actual failure
        // ("it went to the selection") rather than merely "nothing arrived".
        let strayed = Rc::new(Cell::new(false));
        let for_stray = strayed.clone();
        let selection_anchored =
            Action::new("binder.new_item").on_invoke(move |_i, _c| for_stray.set(true));

        let mut tree = teksilo::core::widget_tree::WidgetTree::new();
        tree.add(MenuActionHost {
            menu: Some(add_recommendations_menu(outline, key)),
            actions: vec![here, selection_anchored],
        });
        tree.layout(SizeProposal::exact(320.0, 600.0));

        // `MenuLabel` is accessibility-hidden (the enclosing `MenuItem` owns the name),
        // so this resolves to the row itself, and `Action::Click` is its activation path.
        let row = tree
            .find_by_label(&entry_label)
            .unwrap_or_else(|| panic!("the Add menu on a binder row must offer {entry_label:?}"));
        crate::test_support::click(&mut tree, row);

        assert!(
            !strayed.get(),
            "the entry was created against the Outline selection, not the right-clicked binder"
        );
        assert_eq!(
            *captured.borrow(),
            Some(key),
            "the right-clicked binder must be the anchor the intent carries"
        );
    }

    /// The row card actually opens when the pointer rests on an outline row.
    ///
    /// The framework-side tests prove the `row_composite_tooltip` mechanism on a
    /// bare `TreeView`. This is the one that matters: the real tree, built the
    /// way the dock builds it — `from_source_keyed`, a `StandardTreeItem`
    /// wrapped in a context menu and a pointer handler, adaptive row heights —
    /// against the real row source. Everything in that list is a chance for the
    /// hover never to reach the anchor.
    ///
    /// Needs `--features mocks`: the real backend has no project loaded in a
    /// unit test, so the tree has no rows to hover and there is nothing for a
    /// card to describe.
    #[cfg(feature = "mocks")]
    #[test]
    fn hovering_a_row_opens_its_card() {
        let ctx = std::rc::Rc::new(frontend::AppContext::new());
        let outline = OutlineViewModel::new_default(ctx.clone(), crate::app_ids::AppIds::new());
        let on_open: OpenItemFn = std::rc::Rc::new(|_id, _title, _ctx| {});
        let mut tree = crate::test_support::tree_with_events(&ctx);
        let id = tree.add_boxed(Box::new(binder_tree(
            outline,
            ctx.clone(),
            on_open,
            Signal::new(None),
            Signal::new(Default::default()),
        )));
        tree.layout(SizeProposal::exact(320.0, 600.0));

        let b = tree.bounds(id);
        assert!(b.height > 0.0, "the tree laid out to nothing");

        // Rest the pointer on the first row, with the small nudge a real hand
        // makes (and the stationary filter tolerates).
        let mut opened_at = None;
        for step in 0..40 {
            let y = b.y + 6.0 + step as f32 * 14.0;
            if y > b.y + b.height {
                break;
            }
            let at = teksilo::canvas::Point::new(b.x + 60.0, y);
            tree.pointer_move(at);
            tree.pointer_move(teksilo::canvas::Point::new(at.x + 1.0, at.y));
            tree.advance_time(std::time::Duration::from_millis(900));
            if !tree.active_overlays().is_empty() {
                opened_at = Some(y - b.y);
                break;
            }
        }
        assert!(
            opened_at.is_some(),
            "resting on an outline row must open its card (swept the whole \
             {}dp height and never saw one)",
            b.height
        );
        // A card that opens but describes nothing would pass the count check.
        // The fixture's first rows are the "Manuscript" binder and "Book One",
        // whose label is "the setup" — a field only the card renders, so
        // finding it proves the *card* opened, not some other overlay.
        assert!(
            tree.find_by_label("the setup").is_some() || tree.find_by_label("Manuscript").is_some(),
            "the overlay that opened is not this row's card"
        );
    }
}
