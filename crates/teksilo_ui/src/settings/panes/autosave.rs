// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Backup & Sync ▸ Autosave.

#[allow(unused_imports)]
use super::super::*;

pub(in crate::settings) fn autosave_pane(crumbs: &Crumbs, vm: &SettingsViewModel) -> impl Widget {
    let page = crumbs.index(Pane::Autosave);
    let group = page.group(tr!(settings_group_autosave()));
    let autosave = group.setting(tr!(settings_autosave()));

    let form = FormLayout::new()
        .label(tr!(settings_page_autosave()))
        .label_gap(16.0)
        .row_spacing(14.0)
        .full_width(group.header())
        .line(
            autosave.label(),
            autosave.control(
                Toggle::new(vm.autosave())
                    .labelled_externally()
                    .rich_tooltip_content(
                        autosave.tip("settings.autosave", tr!(settings_autosave_hint())),
                    ),
            ),
        );

    pane_frame(crumbs.of(Pane::Autosave), form)
}
