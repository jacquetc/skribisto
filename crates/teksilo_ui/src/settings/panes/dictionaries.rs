// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Settings ▸ Spelling ▸ **Dictionaries** — the dictionary management pane.
//!
//! Two tabs:
//! - **Installed** — the dictionaries found on this machine (our downloads + system copies).
//!   Downloaded ones are removable; system ones are read-only (a distro package isn't ours to
//!   delete), badged accordingly.
//! - **Get more** — the catalogue, searchable, each row offering "View licence" and a Download
//!   (gated behind the licence-accept modal). A row already installed says so instead.
//!
//! `ListView` and `TabWidget` both parse and build fine through `teksu!` (see
//! docs/teksu-macro-reference.md), so that is not why this stays a chained-builder module.
//! The real friction is `installed_row`'s `match row.origin { .. }`: one arm needs a `let`
//! before its widget, and a `teksu!` match arm must be exactly one element with no
//! intermediate statement. Like `panes::backup`, it stays a plain-builder module.

use teksilo::data::{ListModel, SortFilterListModel};
use teksilo::prelude::*;
use teksilo::widgets::{
    Badge, Button, ButtonVariant, HStack, ListView, MinSize, Padding, SearchField, Spacer,
    StandardListItem, Switcher, TabId, TabInfo, TabWidget, TextWidget, VStack,
};

use crate::models::{DictOrigin, InstalledDictionaryRow};
use crate::panels::license;
use crate::settings::search::{PageIndex, Setting};
use crate::spellcheck::DictionariesViewModel;
use crate::spellcheck::dictionary_registry;

/// The whole Dictionaries pane body (a two-tab widget). The caller wraps it in `pane_frame`.
pub fn dictionaries_pane(
    ctx: &mut BuildContext,
    vm: &DictionariesViewModel,
    page: &PageIndex,
) -> impl Widget {
    // What the page holds, said before any of it is built. The rows of both lists
    // are made again as the dictionaries change, so what they show is recorded
    // here, once, against the tab they are in, and the rows are handed the texts.
    //
    // Only one tab is shown at a time, so each text also says which tab shows
    // it: a hit on "Download" opens "Get more" before it arrives.
    let selected: Signal<Option<TabId>> = Signal::new(None);
    let (installed_id, get_more_id) = (TabId::fresh(), TabId::fresh());
    let tab = |id: TabId| {
        let selected = selected.clone();
        move || {
            if selected.get() != Some(id) {
                selected.set(Some(id));
            }
        }
    };
    let installed = page.setting(tr!(settings_dict_tab_installed()));
    installed.shown_by(tab(installed_id));
    let add = page.action(tr!(dict_add_button()));
    add.shown_by(tab(installed_id));
    let installed_texts = InstalledTexts {
        remove: installed.note(tr!(dict_remove())),
        system: installed.note(tr!(dict_system_badge())),
    };
    let get_more = page.setting(tr!(settings_dict_tab_get_more()));
    get_more.shown_by(tab(get_more_id));
    let search = page.setting(tr!(dict_get_more_search()));
    search.shown_by(tab(get_more_id));
    // The catalogue is the application's own list, the same on every machine:
    // a language is found by the name its row shows, and the hit opens the tab.
    for entry in dictionary_registry::entries() {
        get_more.note(lit!(entry.display_name.clone()));
    }
    let catalog_texts = CatalogTexts {
        download: get_more.note(tr!(dict_download_button())),
        downloading: get_more.note(tr!(dict_downloading())),
        installed: get_more.note(tr!(dict_installed_label())),
        view_license: get_more.note(tr!(dict_view_license())),
    };

    TabWidget::new(selected)
        .static_tab_with_id(
            installed_id,
            TabInfo::new().title(installed.text()),
            installed.control(installed_tab(vm, &add, installed_texts)),
        )
        .static_tab_with_id(
            get_more_id,
            TabInfo::new().title(get_more.text()),
            get_more.control(get_more_tab(ctx, vm, &search, catalog_texts)),
        )
}

/// The fixed texts an installed row shows, recorded once with the page.
#[derive(Clone)]
struct InstalledTexts {
    remove: LocalizedString,
    system: LocalizedString,
}

/// The fixed texts a catalogue row shows, recorded once with the page.
#[derive(Clone)]
struct CatalogTexts {
    download: LocalizedString,
    downloading: LocalizedString,
    installed: LocalizedString,
    view_license: LocalizedString,
}

// ── Installed tab ──

fn installed_tab(vm: &DictionariesViewModel, add: &Setting, texts: InstalledTexts) -> impl Widget {
    let model = vm.installed_model().list_model();
    let list_vm = vm.clone();
    let list = ListView::new(model, move |_i, row: &InstalledDictionaryRow, selected| {
        Box::new(installed_row(&list_vm, row, selected, &texts))
    })
    .auto_item_height(52.0);

    // A trailing "Add dictionary…" button opens the sideload modal (name + code + local
    // `.aff`/`.dic`). Cloning the view-model into the handler lets it present over this window.
    let add_vm = vm.clone();
    let toolbar = HStack::new().spacing(8.0).child(Spacer::new()).child(
        add.control(
            Button::new(add.text())
                .variant(ButtonVariant::Tinted)
                .on_activate_fn(move |c| {
                    crate::spellcheck::add_dictionary_panel::present_add_dictionary(
                        c,
                        add_vm.clone(),
                    )
                }),
        ),
    );

    // A bounded height so the virtualised list actually shows rows and scrolls internally —
    // an `Expand::vertical` here would collapse to zero inside the settings pane's scroll.
    VStack::new()
        .spacing(0.0)
        .child(Padding::symmetric(8.0, 8.0).child(toolbar))
        .child(Padding::symmetric(4.0, 0.0).child(MinSize::new(0.0, 340.0).child(list)))
}

fn installed_row(
    vm: &DictionariesViewModel,
    row: &InstalledDictionaryRow,
    selected: bool,
    texts: &InstalledTexts,
) -> impl Widget {
    // A trailing slot: a Remove button for our downloads, a read-only badge for system copies.
    let trailing: Box<dyn Widget> = match row.origin {
        DictOrigin::Downloaded => {
            let vm = vm.clone();
            let id = row.id.clone();
            Box::new(
                Button::new(texts.remove.clone())
                    .variant(ButtonVariant::Plain)
                    .on_activate_fn(move |c| vm.remove(&id, c)),
            )
        }
        DictOrigin::System => Box::new(Badge::new(texts.system.clone())),
    };

    let subtitle = if row.also_system {
        texts.system.clone()
    } else {
        lit!(row.id.clone())
    };

    StandardListItem::new(lit!(row.display_name.clone()))
        // See the note in `themes::theme_row`.
        .label_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
        .subtitle_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
        .subtitle(subtitle)
        .trailing_slot_boxed(trailing)
        .selected(selected)
}

// ── Get more tab ──

#[derive(Clone)]
struct CatalogRow {
    id: String,
    display_name: String,
    size: String,
    license_name: String,
}

const NAME_COL: &str = "name";

fn get_more_tab(
    ctx: &mut BuildContext,
    vm: &DictionariesViewModel,
    search_setting: &Setting,
    texts: CatalogTexts,
) -> impl Widget {
    let rows: Vec<CatalogRow> = dictionary_registry::entries()
        .iter()
        .map(|e| CatalogRow {
            id: e.id.clone(),
            display_name: e.display_name.clone(),
            size: human_size(e.approx_size_bytes),
            license_name: e.license_name.clone(),
        })
        .collect();
    let model = ListModel::from_vec(rows);
    let filtered = SortFilterListModel::new(model).with_predicate(NAME_COL, |text| {
        let needle = text.trim().to_lowercase();
        Box::new(move |row: &CatalogRow| {
            needle.is_empty()
                || row.display_name.to_lowercase().contains(&needle)
                || row.id.to_lowercase().contains(&needle)
        })
    });

    // The search box drives a plain mutable `query`; push it into the filter through an effect
    // (ties the observer to the widget's lifetime — `filters_signal` would panic on a *derived*
    // signal, which is why the push is imperative).
    let query = Signal::new(String::new());
    let search = search_setting.control(
        SearchField::new(query.clone())
            .label(search_setting.text())
            .placeholder(search_setting.text()),
    );
    {
        let filter_view = filtered.clone();
        ctx.effect(&query, move |q| filter_view.set_filter(NAME_COL, q));
    }

    let vm = vm.clone();
    let list = ListView::from_source(filtered, move |_i, row: &CatalogRow, selected| {
        Box::new(catalog_row(&vm, row, selected, &texts))
    })
    .auto_item_height(56.0);

    VStack::new()
        .spacing(0.0)
        .child(Padding::symmetric(8.0, 8.0).child(search))
        .child(Padding::symmetric(4.0, 0.0).child(MinSize::new(0.0, 340.0).child(list)))
}

fn catalog_row(
    vm: &DictionariesViewModel,
    row: &CatalogRow,
    selected: bool,
    texts: &CatalogTexts,
) -> impl Widget {
    let id = row.id.clone();

    // Row state → which trailing widget to show: 0 Download, 1 Downloading, 2 Installed.
    let state_idx = {
        let vm_i = vm.clone();
        let _vm_d = vm.clone();
        let id_i = id.clone();
        let id_d = id.clone();
        let installed = vm.changed_signal().map(move |_| vm_i.is_installed(&id_i));
        let downloading = vm.downloading_signal().map(move |s| s.contains(&id_d));
        installed.zip(&downloading).map(move |(inst, dl)| {
            if *dl {
                1usize
            } else if *inst {
                2usize
            } else {
                0usize
            }
        })
    };

    // Download button: gate behind the licence-accept modal, then download.
    let download_btn = {
        let vm = vm.clone();
        let id = id.clone();
        Button::new(texts.download.clone())
            .variant(ButtonVariant::Tinted)
            .on_activate_fn(move |c| {
                if vm.has_accepted(&id) {
                    vm.download(&id, c);
                } else {
                    let vm2 = vm.clone();
                    let id2 = id.clone();
                    license::present_license_accept(c, &id, move |c2| {
                        vm2.accept_license(&id2, &now_rfc3339());
                        vm2.download(&id2, c2);
                    });
                }
            })
    };
    let trailing = Switcher::new(state_idx)
        .child(download_btn)
        .child(TextWidget::new(texts.downloading.clone()).color(TextRole::Secondary))
        .child(TextWidget::new(texts.installed.clone()).color(TextRole::Secondary));

    // "View licence" + the state widget.
    let view_btn = {
        let id = id.clone();
        Button::new(texts.view_license.clone())
            .variant(ButtonVariant::Plain)
            .on_activate_fn(move |c| license::present_license_view(c, &id))
    };
    let actions = HStack::new().spacing(6.0).child(view_btn).child(trailing);

    StandardListItem::new(lit!(row.display_name.clone()))
        // See the note in `installed_row` above.
        .label_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
        .subtitle_overflow(TextOverflow::Ellipsis(EllipsisMode::Trailing))
        .subtitle(lit!(format!("{}  ·  {}", row.size, row.license_name)))
        .trailing_slot(actions)
        .selected(selected)
}

/// RFC3339 "now" for an acceptance record.
fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// A compact human size, e.g. `1.2 MB`.
fn human_size(bytes: u64) -> String {
    crate::shared::units::byte_size(bytes)
}
