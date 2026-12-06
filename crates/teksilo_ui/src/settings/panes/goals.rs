// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Editor ▸ Goals — word/character targets and how they are counted.

#[allow(unused_imports)]
use super::super::*;

/// Editor ▸ Goals — the word-**counting method** (a global USER preference that
/// drives only the live status-bar count; the canonical progress snapshot always
/// counts with `Auto`) and whether the status bar shows characters beside words.
/// The 4-variant method is bridged to the `RadioGroup`'s `usize` selection with two
/// guarded effects — the shape `work_structure_pane` uses for `ChapterMode`.
pub(in crate::settings) fn goals_pane(
    ctx: &mut BuildContext,
    crumbs: &Crumbs,
    vm: &SettingsViewModel,
) -> impl Widget {
    let method = vm.counting_method();
    let index: Signal<usize> = Signal::new(method_to_index(method.get()));
    {
        let index = index.clone();
        ctx.effect(&method, move |m| {
            let i = method_to_index(*m);
            if index.get() != i {
                index.set(i);
            }
        });
    }
    {
        let method = method.clone();
        ctx.effect(&index, move |i| {
            let m = index_to_method(*i);
            if method.get() != m {
                method.set(m);
            }
        });
    }

    // The radio buttons are the values of the Counting heading, which is the only
    // label they have. `RadioGroup` takes bare `RadioButton`s, so it is the group
    // as a whole that says where it is.
    let page = crumbs.index(Pane::Goals);
    let counting = page.group(tr!(settings_group_counting()));
    let display = page.group(tr!(settings_group_goals_display()));
    let show_characters = display.setting(tr!(settings_show_characters()));

    let form = FormLayout::new()
        .label(tr!(settings_page_goals()))
        .label_gap(16.0)
        .row_spacing(14.0)
        .full_width(counting.header())
        .full_width(
            counting.control(
                RadioGroup::new()
                    .radio(
                        RadioButton::new(0, index.clone())
                            .label(counting.choice(tr!(settings_counting_auto())))
                            .rich_tooltip_content(
                                counting
                                    .tip("settings.counting_auto", tr!(settings_counting_hint())),
                            ),
                    )
                    .radio(
                        RadioButton::new(1, index.clone())
                            .label(counting.choice(tr!(settings_counting_whitespace()))),
                    )
                    .radio(
                        RadioButton::new(2, index.clone())
                            .label(counting.choice(tr!(settings_counting_unicode_words()))),
                    )
                    .radio(
                        RadioButton::new(3, index.clone())
                            .label(counting.choice(tr!(settings_counting_cjk_hybrid()))),
                    ),
            ),
        )
        .full_width(display.header())
        .line(
            show_characters.label(),
            show_characters.control(Toggle::new(vm.show_characters()).labelled_externally()),
        );

    pane_frame(crumbs.of(Pane::Goals), form)
}
