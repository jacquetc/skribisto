// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Settings ▸ Keymap — rebind application shortcuts.
//!
//! Drops Teksilo's stock [`ShortcutSettings`] into the Keymap page: every
//! shortcut currently registered in the tree's `ShortcutRegistry` (the same
//! ones the menus and global actions fire) listed by category, with Rebind /
//! Unbind / Reset and conflict confirmation. The panel's own toolbar holds
//! the filter field; the page keeps the filter's signal, so the settings
//! search can fill it with a command's name.

use teksilo::widgets::{Expand, ShortcutSettings, VStack};

#[allow(unused_imports)]
use super::super::*;

/// Settings ▸ Keymap — filter + the framework's shortcut rebind panel.
pub(in crate::settings) fn keymap_pane(ctx: &mut BuildContext, crumbs: &Crumbs) -> impl Widget {
    let page = crumbs.index(Pane::Keymap);
    // The panel is the whole page and has no label of its own (its toolbar's
    // texts are the framework's), so it is recorded under the page's name: one
    // row in the results with the page itself, and the place the commands
    // below are brought up at.
    let search = page.setting(Pane::Keymap.label());
    let filter = Signal::new(String::new());
    // The list below is drawn by the framework from the window's shortcut
    // registry, so its rows cannot say themselves to the settings search. The
    // same registry is read here instead: every command is found by its name,
    // and going to it fills this page's filter with that name, which leaves the
    // command's row the first (often the only) one under the field. The names are
    // read once, like every other text of the window: a change of language
    // builds the window again.
    let mut seen = std::collections::HashSet::new();
    for command in ctx.shortcut_registry().iter_effective() {
        let name = command.shortcut.name.get();
        if name.trim().is_empty() || !seen.insert(name.clone()) {
            continue;
        }
        let filter = filter.clone();
        search.item(lit!(name.clone()), move || filter.set(name.clone()));
    }
    // Conflict confirmation is on: rebinding a chord already used elsewhere
    // shows an inline "already assigned to X — Reassign / Cancel" prompt on
    // the row rather than silently stealing it.
    // The panel has its own toolbar (search field, find by keys, "Modified
    // only", "Reset all…"), so the page adds no field of its own: the anchor
    // wraps the whole panel, and an arrival puts the keyboard in its first
    // control, which is that search field.
    let body = VStack::new().spacing(12.0).child(
        Expand::horizontal().respect_intrinsic().child(
            search.control(
                ShortcutSettings::new()
                    .with_filter(filter)
                    .confirm_conflicts(true),
            ),
        ),
    );

    pane_frame(crumbs.of(Pane::Keymap), body)
}
