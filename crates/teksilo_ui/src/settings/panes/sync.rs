// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Backup & Sync ▸ Sync: a project kept in a folder a sync service copies
//! between two computers.
//!
//! Under them, the way back from "Never check this folder" on the banner of a
//! project kept as a folder (`crate::sync::trusted`): one button that has every
//! such folder checked again. A list to pick from would be a page of paths for
//! a choice a writer makes for one or two folders; all of them at once is the
//! honest size of it.
//!
//! Three settings, all app-level: they are about this computer, not about a
//! manuscript. What is **not** here is the protection itself: a save never
//! writes over a project that changed on disk, whatever these say.
//!
//! The name field is bound straight to its store signal, like the fields of
//! Settings ▸ User: the write is debounced, and the name is read when the
//! presence file is next refreshed.

use teksilo::widgets::TextInput;

#[allow(unused_imports)]
use super::super::*;

pub(in crate::settings) fn sync_pane(crumbs: &Crumbs, vm: &SettingsViewModel) -> impl Widget {
    let page = crumbs.index(Pane::Sync);
    let group = page.group(tr!(settings_group_sync()));
    let announce = group.setting(tr!(settings_sync_announce()));
    let label = group.setting(tr!(settings_sync_device_label()));
    let catch_up = group.setting(tr!(settings_sync_catch_up()));
    let trusted = group.setting(tr!(settings_sync_trusted()));
    // Read as the page is built: the choice is made on a banner, in a project
    // window, never while this page is being looked at.
    let any_trusted = Signal::new(crate::sync::trusted::count() > 0);
    let check_again_action = page.action(tr!(settings_sync_trusted_clear()));
    let check_again = Button::new(check_again_action.text())
        .enabled(any_trusted.clone())
        .rich_tooltip_content(
            trusted.tip("settings.sync_trusted", tr!(settings_sync_trusted_hint())),
        )
        .on_activate_fn(move |_| {
            crate::sync::trusted::forget_all();
            any_trusted.set(false);
        });

    // The name the other computers show when nothing is typed: this computer's
    // own. Data, not a translated string.
    let host = crate::sync::device::host_name();
    let name = TextInput::new(vm.sync_device_label())
        .placeholder(label.note(lit!(host)))
        .rich_tooltip_content(label.tip(
            "settings.sync_device_label",
            tr!(settings_sync_device_label_hint()),
        ));

    let form = FormLayout::new()
        .label(tr!(settings_page_sync()))
        .label_gap(16.0)
        .row_spacing(14.0)
        .full_width(group.header())
        .line(
            announce.label(),
            announce.control(
                Toggle::new(vm.sync_announce_presence())
                    .labelled_externally()
                    .rich_tooltip_content(
                        announce.tip("settings.sync_announce", tr!(settings_sync_announce_hint())),
                    ),
            ),
        )
        .line(label.label(), label.control(name))
        .line(
            catch_up.label(),
            catch_up.control(
                Toggle::new(vm.sync_catch_up_when_clean())
                    .labelled_externally()
                    .rich_tooltip_content(
                        catch_up.tip("settings.sync_catch_up", tr!(settings_sync_catch_up_hint())),
                    ),
            ),
        )
        .line(trusted.label(), check_again_action.control(check_again))
        .full_width(group.hint(tr!(settings_sync_hint())));

    pane_frame(crumbs.of(Pane::Sync), form)
}
