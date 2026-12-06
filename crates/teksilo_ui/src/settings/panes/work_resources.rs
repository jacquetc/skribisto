// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Settings ▸ Work ▸ **Resources** — the project's resources that no item carries
//! ([`UnattachedResourcesViewModel`] says why such a page exists).
//!
//! Shaped like the Templates page: a description, then the size the project's stored
//! files take (with, for a large single-file project, the advice to keep it as a folder
//! and the button that does it), a toolbar acting on the selection, and a bordered list.
//! Every action is also on each row's menu, so one resource needs no selection first.
//!
//! The list is a `ListView` bound to a `ListModel` the view-model's rows are reconciled
//! into on every change, several rows selectable at once (Ctrl+click, Shift+click).
//! Plain builders under the shell, like the Templates page beside it.

use teksilo::core::overlay::OverlayPlacement;
use teksilo::data::{ListModel, SelectionMode, SelectionModel};
use teksilo::prelude::*;
use teksilo::tokens::{BorderRole, SurfaceRole, TextRole};
use teksilo::widgets::{
    ActivateOn, Button, ButtonVariant, Expand, HStack, IconButton, IconWidget, ListView, MenuItem,
    MenuList, MinSize, Padding, Panel, PopoverIconButton, ScrollBarMode, Spacer, Switcher,
    TextWidget, VStack,
};

use crate::models::ResourceRow;
use crate::resources::ResourcesViewModel;
use crate::resources::row::{ResourceIcon, detail_widget, row_name, title_of};
use crate::resources::unattached::{SAVE_AS_FOLDER, UnattachedResourcesViewModel};
use crate::sessions::WorkSession;
use crate::settings::search::{Group, PageIndex, Setting};

/// The page over `session`'s project.
pub fn work_resources_pane(
    ctx: &mut BuildContext,
    session: &WorkSession,
    page: &PageIndex,
) -> impl Widget + use<> {
    let resources = session.resources.clone();
    let vm = ResourcesViewModel::new(
        resources.app_ctx(),
        session.ids.clone(),
        resources.clone(),
        // The page follows no item: what it acts on is the rows the writer picks.
        Signal::new(None),
        session.single_work_info.shape(),
        session.single_work.unique_id(),
    );
    let unattached = UnattachedResourcesViewModel::new(session.ids.work_id.clone(), vm);
    work_resources_body(ctx, &unattached, page)
}

/// The page's body over `vm`: what [`work_resources_pane`] frames, and what a test builds.
pub(crate) fn work_resources_body(
    ctx: &mut BuildContext,
    vm: &UnattachedResourcesViewModel,
    page: &PageIndex,
) -> impl Widget + use<> {
    // What the page holds, said before any of it is built. The list's rows are
    // built again as the resources change, so what they show (the menu, the
    // "not found" mark, the tooltip of the menu button) is recorded here, once,
    // and the rows are handed the very texts.
    let description = page.note(tr!(settings_resources_description()));
    let storage = page.group(tr!(settings_resources_group_storage()));
    let unattached = page.group(tr!(settings_resources_group_unattached()));
    let attach = unattached.action(tr!(resources_attach_to_items()));
    let export = unattached.action(tr!(resources_export_copies()));
    let remove = unattached.action(tr!(resources_remove()));
    let texts = RowTexts {
        open: unattached.note(tr!(resources_open())),
        show_in_folder: unattached.note(tr!(resources_show_in_folder())),
        attach: attach.text(),
        export_copy: unattached.note(tr!(resources_export_copy())),
        remove: remove.text(),
        actions: unattached.note(tr!(resources_actions())),
        not_found: unattached.note(tr!(resources_not_found())),
    };
    let empty = unattached.note(tr!(settings_resources_empty()));

    let model = ListModel::from_vec(vm.rows());
    let selection = SelectionModel::new(SelectionMode::Multi);
    {
        let vm = vm.clone();
        let model = model.clone();
        let selection = selection.clone();
        ctx.effect(&vm.version(), move |_| {
            follow_rows(&model, &selection, vm.rows())
        });
    }

    let list = {
        let row_vm = vm.clone();
        let open_vm = vm.resources().clone();
        let open_model = model.clone();
        ListView::new(model.clone(), move |_i, row: &ResourceRow, _sel| {
            Box::new(unattached_row(row, &row_vm, &texts)) as Box<dyn Widget>
        })
        .selection(selection.clone())
        .auto_item_height(52.0)
        .scroll_bar_style(ScrollBarMode::Overlay)
        .activate_on(ActivateOn::DoubleClick)
        .type_ahead_label(title_of)
        .on_activate(move |idx, c| {
            if let Some(row) = open_model.with_item(idx, |r| r.clone()) {
                open_vm.open(c, &row);
            }
        })
    };

    let empty_idx = {
        let vm = vm.clone();
        vm.version().map(move |_| usize::from(vm.rows().is_empty()))
    };
    let list_card = Panel::new()
        .background(SurfaceRole::Content)
        .border_color(BorderRole::Default)
        .border_width(1.0)
        .corner_radius(8.0)
        .padding(0.0)
        .child(
            MinSize::new(0.0, crate::settings::fields::LIST_MIN_HEIGHT).child(
                Switcher::new(empty_idx)
                    .child(Expand::vertical().child(list))
                    .child(empty_state(empty)),
            ),
        );

    let size = size_line(ctx, vm, &storage);
    VStack::new()
        .spacing(16.0)
        .child(TextWidget::new(description).color(TextRole::Secondary))
        .child(storage.header())
        .child(size)
        .child(unattached.header())
        .child(toolbar(vm, model, selection, &attach, &export, &remove))
        .child(crate::settings::fields::list_box(
            Expand::horizontal().child(list_card),
        ))
}

/// Bring the list to `rows`, keeping selected the resources that were and still are.
///
/// Every change to any resource bumps the version, a background pickup of an edited file
/// included, so the writer's Ctrl+click picks must survive one. A row that left the list
/// (attached, deleted) is not selected any more, and none is selected under the index
/// another row had.
fn follow_rows(model: &ListModel<ResourceRow>, selection: &SelectionModel, rows: Vec<ResourceRow>) {
    let shown: Vec<u64> = (0..model.len())
        .filter_map(|i| model.with_item(i, |r| r.id))
        .collect();
    let picked = crate::resources::row::selected_ids(selection, &shown);
    // Cleared first: the list moves an index selection along as rows go and come, and
    // the picks are put back by resource below.
    selection.clear();
    let now: Vec<u64> = rows.iter().map(|r| r.id).collect();
    model.reconcile_by_key(rows, |r| r.id);
    crate::resources::row::select_ids(selection, &picked, &now);
}

/// "Files stored in this project: 120 MB", and for a single-file project past the notice
/// size the advice to keep it as a folder, with the button that does it.
fn size_line(
    ctx: &mut BuildContext,
    vm: &UnattachedResourcesViewModel,
    storage: &Group,
) -> impl Widget + use<> {
    // Shown only for a large single-file project, so recorded here, under the
    // heading that is always there.
    let folder_advice = storage.note(tr!(settings_resources_folder_advice()));
    // The button is there only with the advice, so it is not a place of its
    // own: a hit on its name arrives at the heading, like the advice.
    let folder_switch = storage.note(tr!(resources_folder_switch()));
    let total = {
        let vm = vm.clone();
        vm.version().map(move |_| {
            tr!(settings_resources_stored(
                size = crate::shared::units::byte_size(vm.stored_bytes())
            ))
            .resolve_now()
        })
    };
    // A plain signal kept in step, not a derived one: the show/hide gate observes it,
    // and observing a derived signal panics.
    let advice_shown = Signal::new(vm.suggests_folder());
    {
        let (vm, shown) = (vm.clone(), advice_shown.clone());
        ctx.effect(&vm.version(), move |_| {
            shown.set_if_changed(vm.suggests_folder());
        });
    }
    {
        let (vm, shown) = (vm.clone(), advice_shown.clone());
        ctx.effect(&vm.shape(), move |_| {
            shown.set_if_changed(vm.suggests_folder());
        });
    }
    let advice = HStack::new()
        .spacing(10.0)
        .child(
            Expand::horizontal().child(TextWidget::new(folder_advice).color(TextRole::Secondary)),
        )
        .child(
            Button::new(folder_switch)
                .variant(ButtonVariant::Plain)
                .on_activate_fn(|c| c.send_intent(Intent::new(SAVE_AS_FOLDER))),
        );
    VStack::new()
        .spacing(6.0)
        .child(TextWidget::new(lit!("")).text(total))
        .child(crate::tabs::shared::editor::VisibleWhen::new(
            advice_shown,
            advice,
        ))
}

/// The count, and the three actions on the selected rows.
fn toolbar(
    vm: &UnattachedResourcesViewModel,
    model: ListModel<ResourceRow>,
    selection: SelectionModel,
    attach: &Setting,
    export: &Setting,
    delete: &Setting,
) -> impl Widget + use<> {
    let count = {
        let vm = vm.clone();
        vm.version().map(move |_| {
            tr!(settings_resources_count(count = vm.rows().len() as i64)).resolve_now()
        })
    };
    let any = selection.selection_signal().map(|s| !s.is_empty());
    let selected = move || -> Vec<ResourceRow> {
        selection
            .selected_indices()
            .into_iter()
            .filter_map(|i| model.with_item(i, |r| r.clone()))
            .collect()
    };
    let attach_button = {
        let (vm, selected) = (vm.clone(), selected.clone());
        attach.control(
            Button::new(attach.text())
                .variant(ButtonVariant::Plain)
                .enabled(any.clone())
                .on_activate_fn(move |c| vm.pick_items_and_attach(c, selected())),
        )
    };
    let export_button = {
        let (vm, selected) = (vm.clone(), selected.clone());
        export.control(
            Button::new(export.text())
                .variant(ButtonVariant::Plain)
                .enabled(any.clone())
                .on_activate_fn(move |c| vm.export(c, selected())),
        )
    };
    let delete_button = {
        let vm = vm.clone();
        delete.control(
            Button::new(delete.text())
                .variant(ButtonVariant::Plain)
                .enabled(any)
                .on_activate_fn(move |c| vm.delete(c, &selected())),
        )
    };
    HStack::new()
        .spacing(10.0)
        .child(
            TextWidget::new(lit!(""))
                .text(count)
                .color(TextRole::Secondary),
        )
        .child(Expand::horizontal().child(Spacer::new()))
        .child(attach_button)
        .child(export_button)
        .child(delete_button)
}

/// Shown instead of the list when every resource is on an item.
fn empty_state(text: LocalizedString) -> impl Widget {
    teksilo::widgets::Center::new().child(
        Padding::symmetric(24.0, 24.0).child(TextWidget::new(text).color(TextRole::Secondary)),
    )
}

/// The fixed texts a row shows, recorded once when the page is built and handed to
/// every row the list makes afterwards.
#[derive(Clone)]
struct RowTexts {
    open: LocalizedString,
    show_in_folder: LocalizedString,
    attach: LocalizedString,
    export_copy: LocalizedString,
    remove: LocalizedString,
    actions: LocalizedString,
    not_found: LocalizedString,
}

/// One resource: its type, its title, its size or address, and its menu.
fn unattached_row(
    row: &ResourceRow,
    vm: &UnattachedResourcesViewModel,
    texts: &RowTexts,
) -> impl Widget + use<> {
    let actions = texts.actions.clone();
    let more = PopoverIconButton::new(
        IconButton::new(IconWidget::chevron_down(12.0)).tooltip(actions.clone()),
    )
    .bare()
    .show_disclosure_caret(false)
    .content(row_menu(row, vm, texts))
    .placement(OverlayPlacement::BelowPreferred)
    .access_label(actions);
    let text = VStack::new()
        .spacing(2.0)
        .child(
            TextWidget::new(lit!(title_of(row)))
                .style(TextStyleRole::Small)
                .single_line()
                .overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing)),
        )
        .child(detail_widget(row));
    let mut line = HStack::new()
        .spacing(8.0)
        .child(ResourceIcon::new(row))
        .child(Expand::horizontal().child(text));
    if row.missing {
        line = line.child(
            TextWidget::new(texts.not_found.clone())
                .style(TextStyleRole::Tiny)
                .color(TextRole::Warning)
                .single_line(),
        );
    }
    Padding::symmetric(6.0, 10.0)
        .child(line.child(more))
        .access_label(row_name(row))
}

/// A row's menu: open it, show it in its folder, and the page's three actions on it alone.
fn row_menu(row: &ResourceRow, vm: &UnattachedResourcesViewModel, texts: &RowTexts) -> MenuList {
    let mut menu = MenuList::new();
    {
        let (r, row) = (vm.resources().clone(), row.clone());
        menu =
            menu.item(MenuItem::new(texts.open.clone()).on_activate_fn(move |c| r.open(c, &row)));
    }
    if !row.is_web_link() {
        let (r, row) = (vm.resources().clone(), row.clone());
        menu = menu.item(
            MenuItem::new(texts.show_in_folder.clone())
                .enabled(!row.missing)
                .on_activate_fn(move |c| r.reveal(c, &row)),
        );
    }
    menu = menu.separator();
    {
        let (vm, row) = (vm.clone(), row.clone());
        menu = menu.item(
            MenuItem::new(texts.attach.clone())
                .on_activate_fn(move |c| vm.pick_items_and_attach(c, vec![row.clone()])),
        );
    }
    {
        let (vm, row) = (vm.clone(), row.clone());
        menu = menu.item(
            MenuItem::new(texts.export_copy.clone())
                .on_activate_fn(move |c| vm.export(c, vec![row.clone()])),
        );
    }
    let (vm, row) = (vm.clone(), row.clone());
    menu.item(
        MenuItem::new(texts.remove.clone())
            .on_activate_fn(move |c| vm.delete(c, std::slice::from_ref(&row))),
    )
}

#[cfg(test)]
mod tests {
    use teksilo::data::{ListModel, SelectionMode, SelectionModel};

    use super::follow_rows;
    use crate::models::ResourceRow;

    fn row(id: u64, title: &str) -> ResourceRow {
        ResourceRow {
            id,
            title: title.into(),
            ..Default::default()
        }
    }

    /// The writer's picks survive a change to the resources, wherever their rows land;
    /// one that left the list is no longer picked.
    #[test]
    fn a_multi_selection_survives_a_change_for_the_rows_still_listed() {
        let model = ListModel::from_vec(vec![row(1, "A"), row(2, "B"), row(3, "C"), row(4, "D")]);
        let selection = SelectionModel::new(SelectionMode::Multi);
        selection.select(1);
        selection.toggle(2);
        selection.toggle(3);
        // B was renamed to the end, C was attached to an item, E came in.
        follow_rows(
            &model,
            &selection,
            vec![row(1, "A"), row(4, "D"), row(5, "E"), row(2, "Z")],
        );
        assert_eq!(selection.selected_indices(), [1, 3], "D and B, not E");
    }
}
