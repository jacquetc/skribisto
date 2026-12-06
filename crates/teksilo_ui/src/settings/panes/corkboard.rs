// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Editor ▸ Corkboard — card size, what a card shows, and how the grid behaves.

use teksilo::widgets::tooltip::TooltipContent;

#[allow(unused_imports)]
use super::super::*;

/// Editor ▸ Corkboard — the card-board defaults: nested-vs-flat mode, card
/// size, and what a card shows. All store-backed, so a change fans out live to
/// every open board. The nested/flat radio bridges a `usize` selection to the
/// `corkboard_nested` bool via two guarded effects — the shape `goals_pane` uses.
pub(in crate::settings) fn corkboard_pane(
    ctx: &mut BuildContext,
    crumbs: &Crumbs,
    vm: &SettingsViewModel,
) -> impl Widget {
    let nested = vm.corkboard_nested();
    // 0 = Nested, 1 = Flat.
    let index: Signal<usize> = Signal::new(if nested.get() { 0 } else { 1 });
    {
        let index = index.clone();
        ctx.effect(&nested, move |n| {
            let i = if *n { 0 } else { 1 };
            if index.get() != i {
                index.set(i);
            }
        });
    }
    {
        let nested = nested.clone();
        ctx.effect(&index, move |i| {
            let n = *i == 0;
            if nested.get() != n {
                nested.set(n);
            }
        });
    }

    let typo = vm.corkboard_typo();
    let page = crumbs.index(Pane::Corkboard);
    let layout = page.group(tr!(settings_group_corkboard_layout()));
    // The two radio buttons are the values of the Layout heading, the only label
    // they have.
    let nested_label = layout.choice(tr!(corkboard_view_nested()));
    let flat_label = layout.choice(tr!(corkboard_view_flat()));
    let layout_hint = layout.note(tr!(corkboard_layout_hint()));
    let cards = page.group(tr!(settings_group_corkboard_cards()));
    let card_size = cards.setting(tr!(corkboard_card_size()));
    let word_count = cards.setting(tr!(corkboard_show_word_count()));
    let card_numbers = cards.setting(tr!(corkboard_show_card_numbers()));
    let modal_size = cards.setting(tr!(corkboard_modal_size()));
    let form = FormLayout::new()
        .label(tr!(settings_page_corkboard()))
        .label_gap(16.0)
        .row_spacing(14.0)
        .full_width(layout.header())
        .full_width(
            layout.control(
                RadioGroup::new()
                    .radio(
                        RadioButton::new(0, index.clone())
                            .label(nested_label)
                            .rich_tooltip_content(TooltipContent::new(
                                "settings.corkboard_layout",
                                layout_hint.clone(),
                            )),
                    )
                    .radio(
                        RadioButton::new(1, index.clone())
                            .label(flat_label)
                            .rich_tooltip_content(TooltipContent::new(
                                "settings.corkboard_layout_flat",
                                layout_hint,
                            )),
                    ),
            ),
        )
        .full_width(cards.header())
        // Label lives on the FormLayout row (via `field_label` +
        // `access_labelled_by`); do not also put `.label()` on the Slider —
        // that would name the control twice for AT.
        .line(
            card_size.label(),
            card_size.control(
                Slider::new(
                    vm.corkboard_card_size(),
                    crate::CORKBOARD_CARD_SIZE_MIN,
                    crate::CORKBOARD_CARD_SIZE_MAX,
                )
                .step(crate::CORKBOARD_CARD_SIZE_STEP),
            ),
        )
        .line(
            word_count.label(),
            word_count.control(Toggle::new(vm.corkboard_show_word_count()).labelled_externally()),
        )
        .line(
            card_numbers.label(),
            card_numbers
                .control(Toggle::new(vm.corkboard_show_card_numbers()).labelled_externally()),
        )
        // The **expanded** editor's own size, beside the card's. The writer opens
        // "expand synopsis" to draft rather than to scan, so it is the one place on
        // the board where a comfortable reading size beats fitting a tile — which is
        // exactly why it cannot share the card's scale.
        .line(
            modal_size.label(),
            // The same constants `CorkboardViewModel::modal_typo` gives the
            // expanded editor's bundle, so this slider and Ctrl+Wheel over that
            // editor agree on its wider ceiling.
            modal_size.control(slider_field(
                vm.corkboard_modal_size(),
                crate::CORKBOARD_MODAL_SIZE_MIN,
                crate::CORKBOARD_MODAL_SIZE_MAX,
                crate::EDITOR_TYPO_SIZE_STEP,
                |v| crate::shared::units::percent(v as f64),
            )),
        );

    // The card's own synopsis typography — mirrors the Scene / Synopsis / Notes
    // pages, so cards can read distinctly from the Full-Synopsis pane. Through the
    // shared helper, not a copy of its six rows: the copy that used to live here
    // meant six settings were maintained in two places, and `typography_pane`'s own
    // doc comment had to admit it.
    let form = super::typography::typography_rows(ctx, form, &typo, &page);

    pane_frame(crumbs.of(Pane::Corkboard), form)
}
