// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The left rail: the search field, and under it the category tree or, while
//! something is searched for, what the search found.
//!
//! The tree reads the same [`tree_spec`](super::nav::tree_spec) the rest of the
//! window does, and hands back the pieces a [`Navigator`] is assembled from: the
//! tree model, the selection model and the page → node map. What the search
//! finds is [`super::search`]'s to say; this file only shows it. They are free
//! functions rather than methods because the only thing they need from the
//! panel is which page is open, and taking that as an argument is what makes
//! them reachable from a test that never builds a `SettingsPanel`.

use std::collections::{HashMap, HashSet};

use teksilo::core::accesskit::Live;
use teksilo::data::{KeyedSelectionModel, NodeId, SelectionMode, TreeModel, TreeSliceHandle};
use teksilo::prelude::*;
use teksilo::widgets::{
    ActivateOn, ListView, ListViewHandle, Padding, SearchField, StandardListItem, StandardTreeItem,
    TextWidget, TreeView, TreeViewHandle,
};

use super::nav::{Branch, GroupKind, Navigator, PageFocus, Pane, Root, Sec, ancestors_of};
use super::search::Hit;
use super::search_vm::{SettingsSearchViewModel, row_place};
use super::section_title;

/// The parent rows the rail starts **open**.
///
/// Design-state expansion, and it is not cosmetic. The rail viewport is ~519 px,
/// so about 18 rows are above the fold; the fully expanded tree is 33, and the
/// "Work: `<title>`" header used to be row 23 — below the fold on *every* open,
/// whatever the writer did.
pub(crate) const DEFAULT_EXPANDED: &[Pane] = &[
    Pane::Section(Sec::AppearanceBehaviour),
    Pane::Section(Sec::Work),
];

/// The parent rows the rail starts **closed** — the other half of
/// [`DEFAULT_EXPANDED`].
///
/// **Editor and its nested Typography group start collapsed; Work stays open.**
/// The twelve Editor rows are what pushed Work under; and of the two, Editor is
/// the one that can afford to be closed. Its pages are searchable by name and
/// every one of them has another way in (the Document and View menus, the
/// distraction-free strip, the games dock's own "Writing game settings…"). The
/// Work section's pages — the tag palette, the status ladder, the template
/// library — have neither: they are the two largest editors in the window and
/// Settings is the only door to any of them.
///
/// This list is what [`super::DEFAULT_PANE`] is checked against: a landing page
/// under any row named here re-expands it on open and the 33-row rail is back,
/// which is the regression `the_landing_pane_has_no_collapsed_ancestor` exists
/// to catch.
pub(crate) const DEFAULT_COLLAPSED: &[Pane] = &[
    Pane::Section(Sec::Editor),
    Pane::Group(GroupKind::Typography),
    Pane::Section(Sec::Spelling),
    Pane::Section(Sec::BackupSync),
    Pane::Section(Sec::CompileExport),
];

/// The category tree (left rail). Walks `spec` into a `TreeModel`, seeds
/// selection to the active page, and wires selection → `selected_pane`.
/// Returns the `TreeView`, a handle onto its expand/collapse set, its selection
/// model, and the page → node map every other way of reaching a page goes
/// through ([`Navigator`]).
///
/// The expand handle is handed back rather than kept private because a jump
/// from a search suggestion or a parent's link has to open the rows its target
/// hides behind, and half the sections start collapsed. It is a handle onto the
/// `TreeView`'s *own* slice: a second `TreeSlice` over the same `TreeModel`
/// carries independent expand state, so it would fold a tree nobody renders.
/// See [`Navigator::go`].
///
/// `work_title` fills the Work section's row label; it is ignored when the
/// spec carries no Work section.
pub(crate) fn build_tree(
    ctx: &mut BuildContext,
    selected_pane: &Signal<Pane>,
    spec: &[Root],
    work_title: String,
    // Where each page is: Enter on a row takes the reader into that row's page,
    // which is built after this tree.
    focus: PageFocus,
) -> (
    impl Widget,
    Option<TreeSliceHandle<Pane>>,
    TreeViewHandle,
    KeyedSelectionModel<NodeId>,
    HashMap<Pane, NodeId>,
) {
    let model: TreeModel<Pane> = TreeModel::new();
    let mut nodes: HashMap<Pane, NodeId> = HashMap::new();

    // The tree IS the spec — order, nesting and membership all come from it,
    // so the rows, the reveal-on-open expansion and each parent's own page
    // cannot describe three different trees.
    for (i, root) in spec.iter().enumerate() {
        match root {
            Root::Page(page) => {
                nodes.insert(*page, model.insert_root(i, *page));
            }
            Root::Section(sec, branches) => {
                let sec_pane = Pane::Section(*sec);
                let sec_node = model.insert_root(i, sec_pane);
                nodes.insert(sec_pane, sec_node);
                for (j, branch) in branches.iter().enumerate() {
                    match branch {
                        Branch::Page(page) => {
                            nodes.insert(*page, model.insert_child(sec_node, j, *page));
                        }
                        Branch::Group(group, pages) => {
                            let group_pane = Pane::Group(*group);
                            let group_node = model.insert_child(sec_node, j, group_pane);
                            nodes.insert(group_pane, group_node);
                            for (k, page) in pages.iter().enumerate() {
                                nodes.insert(*page, model.insert_child(group_node, k, *page));
                            }
                        }
                    }
                }
            }
        }
    }

    // Single-selection, seeded to the active page so the pane + highlight
    // agree on open (`super::DEFAULT_PANE` unless a deep link named another).
    let selection = KeyedSelectionModel::<NodeId>::new(SelectionMode::Single);
    if let Some(id) = nodes.get(&selected_pane.get()) {
        selection.select(*id);
    }

    // Selection → active page. Every row is a page now, parents included:
    // selecting a section used to switch nothing, so the right-hand pane went
    // on showing whichever leaf was open last.
    {
        let selected_pane = selected_pane.clone();
        let model = model.clone();
        let sig = selection.selection_signal();
        ctx.effect(&sig, move |set: &HashSet<NodeId>| {
            if let Some(id) = set.iter().next().copied()
                && let Some(pane) = model.with_item(id, |p: &Pane| *p)
            {
                selected_pane.set(pane);
            }
        });
    }

    // A row-body click selects; the chevron (wired via `on_toggle_rc`)
    // expands/collapses a parent. Proven config (mirrors the framework's own
    // tree examples) — reliable for both mouse and synthetic input.
    let tree = TreeView::new_with_context(model, move |pane: &Pane, entry, selected, rowctx| {
        // The Work section's label is dynamic ("Work: `<title>`"); every
        // other row uses its static label.
        let label = match pane {
            Pane::Section(Sec::Work) => section_title(Sec::Work, &work_title),
            other => other.label(),
        };
        let mut row = StandardTreeItem::new(label.clone())
            // Every other row here is a `tr!()` label of known length, but the Work
            // section's is "Work: <the project's title>" — as long as the writer named
            // their book. See `binder::dock`.
            .label_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
            // …and an ellipsized label is otherwise unrecoverable. The rail is 262px
            // wide and the cut is not rare: French renders Appearance & Behavior as
            // "Apparence et comportement", which already truncates at the default
            // text scale, and there is nowhere else in the window that spells the row
            // out. The tooltip carries the same `LocalizedString` the row does, so it
            // follows a runtime locale switch with it.
            .tooltip(label)
            .from_entry(entry)
            .selected(selected)
            .on_chevron_toggle_rc(rowctx.toggle_callback());
        if let Some(icon) = pane.icon() {
            row = row.leading_slot(icon);
        }
        Box::new(row)
    })
    .keyed_selection(selection.clone())
    // Enter (or the activating click) goes into the page: the reader lands on its
    // first setting (see `pane_frame`), and a screen reader says what that is. The
    // selection has already moved to this row (an assistive technology's click
    // selects and activates in one event), so the selected pane is the row's, and
    // `PageFocus` waits for the page if it is not on screen yet.
    .on_activate({
        let selected_pane = selected_pane.clone();
        move |_row, ctx| focus.enter(selected_pane.get(), ctx)
    })
    .row_click_expands(false)
    // **Rows measure themselves.** A rail row's natural height is 31.7px at
    // interface text scale 1.3 and 35.3 at 1.5 — and that scale runs from 80% to
    // 200%, edited from Appearance ▸ Interface text size, a pane *inside this very
    // window*. A uniform height pins every row at the constant regardless, so from
    // about 115% up every label clipped vertically while the writer watched. The
    // 28.0 is now the estimate for rows not yet realized. Same fix, same reason as
    // `binder::dock`.
    .auto_item_height(28.0);

    // Design-state expansion (see `DEFAULT_EXPANDED` / `DEFAULT_COLLAPSED`).
    //
    // A pane the spec left out (Work, with nothing open) has no node, so its line
    // is a no-op rather than a special case.
    let expand = |pane: Pane| {
        if let Some(id) = nodes.get(&pane) {
            tree.expand(*id);
        }
    };
    let collapse = |pane: Pane| {
        if let Some(id) = nodes.get(&pane) {
            tree.collapse(*id);
        }
    };
    for pane in DEFAULT_EXPANDED {
        expand(*pane);
    }
    for pane in DEFAULT_COLLAPSED {
        collapse(*pane);
    }
    // Reveal the page we opened at — a nicety for the default landing page, whose
    // one ancestor is expanded above anyway, and load-bearing for the `open_to_*`
    // deep links: Dictionaries sits under Spelling, Backup under Backup & Sync and
    // Games under Editor, all three of them collapsed above. Whatever pane the
    // panel opens at ends up expanded, visible and selected; the collapse above
    // only decides what the *rest* of the tree does. Idempotent with the
    // design-state expansion.
    for ancestor in ancestors_of(spec, selected_pane.get()) {
        expand(ancestor);
    }
    // …and scroll its row into view. Expanding is not enough once the window can
    // open on the page the writer went to last: Work ▸ Punctuation is the last of
    // 22 rows in a rail that shows about 18, so the page opened with its highlight
    // below the fold and the rail at the top. The search field keeps the focus, and
    // the tree only scrolls to its selection when it takes the focus itself.
    // Nearest, not top: a row already in view leaves the rail where it is.
    if let (Some(slice), Some(id)) = (tree.tree_slice(), nodes.get(&selected_pane.get()))
        && let Some(index) = slice.flat_index_of(*id)
    {
        tree.handle().ensure_index_visible(index);
    }

    // The same expand set the chevrons and the loops above drive, handed out so
    // a jump that lands inside a folded branch can open it. `tree_slice()` is
    // `None` only on the `from_source` path; this rail is on the `TreeModel`
    // one, so it is `Some` here in practice.
    let reveal = tree.tree_slice().map(|slice| slice.handle());
    // …and the way to scroll the rail to a row, for a jump made while the rail
    // is not where the reader is looking: from a search result, a link, a crumb.
    let rail = tree.handle();

    (tree, reveal, rail, selection, nodes)
}

/// The "Search settings" field. What is typed is searched for in every page's
/// content ([`super::search`]), and the rail shows the results in place of the
/// tree (see [`search_results`]).
///
/// The field keeps the focus while the reader chooses: Down and Up move the
/// highlight ([`rail_keys`]) and Enter goes to the highlighted result, which is
/// the best one until an arrow says otherwise.
///
/// Returns the field's own [`WidgetId`], which the panel hands back as its
/// initial-focus hint: opening Settings parked focus on the header's ✕ otherwise,
/// which is the one control in the window nobody opened it to reach.
pub(crate) fn search_field(
    ctx: &mut BuildContext,
    search: &SettingsSearchViewModel,
    nav: Navigator,
) -> WidgetId {
    // The results follow the query. Bound here, below the field and never above
    // it: a rebuild that took the field with it would put the caret back at 0
    // with the text selected, and the next letter would replace the query.
    {
        let search = search.clone();
        ctx.effect(&search.query(), move |_| search.refresh());
    }
    let submit = search.clone();
    ctx.add(
        SearchField::new(search.query())
            // A placeholder is gone once the writer types and is never a name.
            .label(tr!(settings_search()))
            .placeholder(tr!(settings_search()))
            .on_submit_fn(move |ctx| {
                if let Some(hit) = submit.chosen() {
                    go_to(&nav, &hit, ctx);
                }
            }),
    )
}

/// Take the reader to a result: its page, and the setting on it.
fn go_to(nav: &Navigator, hit: &Hit, ctx: &mut EventContext) {
    // First what brings the hit up on its page (the Keymap's filter filled with
    // the command found), so the reader arrives with it already there.
    if let Some(bring) = &hit.bring {
        bring.run();
    }
    nav.enter_at(hit.pane, hit.anchor.clone(), ctx);
}

/// What the search found, for the rail to show in place of the tree: one row
/// per setting, its name over where it is, best first.
///
/// A list and not suggestions under the field. A popup of suggestions holds
/// eight rows of one line each and closes when one is picked; a word like
/// "font" is on twenty settings, each of which needs its page said beside it,
/// and a reader who picked the wrong one wants the list still there.
///
/// Returns the list's handle too, so the arrows can keep the highlight in view.
pub(crate) fn search_results(
    search: &SettingsSearchViewModel,
    nav: Navigator,
) -> (impl Widget + 'static, ListViewHandle) {
    let activate = search.clone();
    let list = ListView::new(search.hits(), |_index, hit: &Hit, selected| {
        let place = row_place(hit);
        let mut row = StandardListItem::new(lit!(hit.title.clone()))
            .selected(selected)
            .label_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing));
        if !place.is_empty() {
            row = row
                .subtitle(lit!(place.clone()))
                // One line, cut: the rail is 262 px and a French path with a
                // quoted sentence after it wraps to three otherwise. The tooltip
                // has all of it.
                .subtitle_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
                .tooltip(lit!(place));
        }
        Box::new(row)
    })
    .selection(search.selection())
    // A click goes there, as a click on a row of the tree does; the arrows only
    // move the highlight.
    .activate_on(ActivateOn::SingleClick)
    .on_activate(move |index, ctx| {
        if let Some(hit) = activate.hit(index) {
            go_to(&nav, &hit, ctx);
        }
    })
    // Rows measure themselves, for the reason the tree's do: the interface text
    // scale is set from a page of this window.
    .auto_item_height(44.0);
    let handle = list.handle();
    (
        list.access_label(tr!(settings_search_results_list())),
        handle,
    )
}

/// The line between the field and the results: how many there are, or that
/// nothing matches, said where the first result would have been.
///
/// A live region, because the focus stays in the field while the reader types:
/// a screen reader says the line as its words change, which is the only way the
/// number of results reaches someone who cannot see the list.
pub(crate) fn search_status(search: &SettingsSearchViewModel) -> impl Widget + 'static {
    let status = search.status();
    Padding::symmetric(6.0, 12.0).child(
        TextWidget::new(lit!(""))
            .text(status.map(|line| line.clone().unwrap_or_default()))
            .style(TextStyleRole::Small)
            .color(TextRole::Secondary)
            .access_live(Live::Polite)
            .visible_when(status.map(Option::is_some)),
    )
}

/// Down and Up in the rail, while something is searched for: they move the
/// highlight through the results.
///
/// Answered on the rail's column, so the field never has to give up the focus
/// for the reader to choose. With nothing searched for the arrows are the tree's.
pub(crate) fn rail_keys(
    search: &SettingsSearchViewModel,
    list: ListViewHandle,
) -> impl Fn(&WidgetEvent, &mut EventContext) -> EventResponse + 'static {
    let search = search.clone();
    move |event, ctx| {
        let WidgetEvent::KeyDown { key, .. } = event else {
            return EventResponse::Ignored;
        };
        if !search.is_searching() {
            return EventResponse::Ignored;
        }
        let delta = match key {
            Key::ArrowDown => 1,
            Key::ArrowUp => -1,
            _ => return EventResponse::Ignored,
        };
        if let Some((row, described)) = search.step(delta) {
            // The list follows its own cursor, not a highlight moved from outside.
            list.ensure_index_visible(row);
            ctx.announce(described);
        }
        EventResponse::Handled
    }
}

/// Escape in the rail, while something is searched for: it empties the field and
/// puts the reader back in it.
///
/// **Escape closes the window**, and the window is asked first: a modal offers
/// the key only to the preview handlers between it and the focus before it goes.
/// So this is a preview handler, and it takes the key only while there is a query
/// to drop. A first Escape that closed Settings would throw the search away with
/// the window; a second one, with the field empty, closes it as it always did.
pub(crate) fn rail_escape(
    search: &SettingsSearchViewModel,
    field: WidgetId,
) -> impl Fn(&WidgetEvent, &mut EventContext) -> EventResponse + 'static {
    let search = search.clone();
    move |event, ctx| match event {
        WidgetEvent::KeyDown {
            key: Key::Escape, ..
        } if search.is_searching() => {
            search.clear();
            // The results are parked with the query: the focus may not stay in them.
            ctx.request_focus(field);
            EventResponse::Handled
        }
        _ => EventResponse::Ignored,
    }
}
