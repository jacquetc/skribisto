// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Editor ▸ Distraction-free — everything the mode does differently, on one page:
//! typography (via the shared [`typography_rows`](super::typography::typography_rows)),
//! the mode's own column width, and which items its control strip keeps.
//!
//! [`distraction_free_form`] is that body. The popover reuses its *rows* rather
//! than the whole page — it is a picker you reach mid-sentence, not a settings
//! window — which is why the shared unit is a `FormLayout` you append to and not
//! a finished widget.

use crate::settings::search::PageIndex;

#[allow(unused_imports)]
use super::super::*;

/// Append every distraction-free setting to `form`: the typography bundle, the
/// mode's own column width, and which items its control strip keeps.
pub(in crate::settings) fn distraction_free_form(
    ctx: &mut BuildContext,
    form: FormLayout,
    vm: &SettingsViewModel,
    typo: &EditorTypography,
    page: &PageIndex,
) -> FormLayout {
    let form = super::typography::typography_rows(ctx, form, typo, page);
    let column = page.group(tr!(settings_group_writing_column()));
    let width = column.setting(tr!(settings_field_column_width()));
    let strip = page.group(tr!(settings_group_distraction_free_strip()));
    let title = strip.setting(tr!(settings_distraction_free_title()));
    let word_count = strip.setting(tr!(settings_distraction_free_word_count()));
    let session = strip.setting(tr!(settings_distraction_free_session()));
    let go = strip.setting(tr!(settings_distraction_free_go()));
    let go_to = strip.setting(tr!(settings_distraction_free_go_to()));
    form
        // The mode's own column width — a flat pixel measure like the two on the
        // Page layout page (not a character-count cap: `teksilo-text`'s
        // reachable surface has no horizontal glyph-advance metrics to fake
        // one), and its own setting so widening the normal Scene column can
        // never silently widen (or narrow) this one.
        .full_width(column.header())
        .line(
            width.label(),
            width.control(slider_field_tipped(
                vm.distraction_free_width(),
                400.0,
                1200.0,
                20.0,
                |v| crate::shared::units::pixels(v as f64),
                width.note(tr!(settings_distraction_free_width_hint())),
            )),
        )
        // Which items the control strip keeps. On = kept. There is deliberately
        // no Exit toggle — Exit always stays, and that promise is on the first
        // tip here so its absence is not read as an oversight.
        .full_width(strip.header())
        .line(
            title.label(),
            title.control(
                Toggle::new(vm.distraction_free_title())
                    .labelled_externally()
                    .rich_tooltip_content(title.tip(
                        "settings.df_chrome",
                        tr!(settings_distraction_free_chrome_hint()),
                    )),
            ),
        )
        .line(
            word_count.label(),
            word_count.control(Toggle::new(vm.distraction_free_word_count()).labelled_externally()),
        )
        .line(
            session.label(),
            session.control(Toggle::new(vm.distraction_free_session()).labelled_externally()),
        )
        .line(
            go.label(),
            go.control(Toggle::new(vm.distraction_free_go()).labelled_externally()),
        )
        .line(
            go_to.label(),
            go_to.control(Toggle::new(vm.distraction_free_go_to()).labelled_externally()),
        )
}

/// The settings page.
pub(in crate::settings) fn distraction_free_pane(
    ctx: &mut BuildContext,
    crumbs: &Crumbs,
    vm: &SettingsViewModel,
    typo: &EditorTypography,
) -> impl Widget {
    let page = tr!(settings_page_distraction_free());
    let form = FormLayout::new()
        .label(page.clone())
        .label_gap(16.0)
        .row_spacing(14.0);
    let index = crumbs.index(Pane::DistractionFree);
    let form = distraction_free_form(ctx, form, vm, typo, &index);
    pane_frame(crumbs.of(Pane::DistractionFree), form)
}
