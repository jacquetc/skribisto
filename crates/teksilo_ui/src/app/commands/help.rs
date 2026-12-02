// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Help commands: the Help window, the keyboard-shortcuts sheet, the command palette,
//! and the two outward links the Help menu owes a reader who is stuck.
//!
//! Every one is registered with `register_action_global` rather than
//! `register_action`, for the reason `App::build` documents at length: intents walk
//! source-widget to root, and the title-bar menu renders in an overlay that is a
//! *sibling* of `App`, so a plain registration is never reached from a menu row.
//!
//! ## Why the palette is registered here and not with the feature it opens
//!
//! It opens nothing of this app's. `CommandPalette` is a teksilo widget that reads the
//! tree's own `ShortcutRegistry`, so the palette's contents are whatever this app (and
//! any extension) registered as a shortcut. Wiring it is four lines and belongs next to
//! the other "how do I find things" commands.

use std::time::Duration;

use teksilo::prelude::*;
use teksilo::widgets::{CommandPalette, Toast};

use super::CommandDeps;
use crate::help::window::open_or_focus_help;
use crate::shared::shortcut_group::{ShortcutGroup, ShortcutGroupExt};

/// One toast surface for the hand-driven check, replaced in place by id rather
/// than stacked, so pressing the menu row twice leaves one toast and not two.
const UPDATE_TOAST_ID: &str = "update.check";

/// How long that toast stays. Long enough to read a version number, short enough
/// that it is gone before the reader is back in a sentence.
const TOAST_DWELL: Duration = Duration::from_secs(6);

/// Commands that must never appear as rows in the palette itself.
///
/// Opening the palette from the palette is a loop with nothing at the end of it, and
/// "Command palette" is the one row a reader who is already looking at the palette
/// certainly does not need.
const PALETTE_HIDDEN: &[&str] = &["app.command_palette"];

/// Whether a registered shortcut belongs in the palette.
///
/// The palette reads the whole `ShortcutRegistry`, which in a debug build also holds
/// teksilo's own inspector bindings (Toggle Picker, Cycle Bounds Overlay, Next Tab).
/// Those are development tools; a writer searching for a command should not meet them,
/// and having no category they sort to the top of an empty query.
fn belongs_in_palette(cmd: &teksilo::widgets::PaletteCommand) -> bool {
    !PALETTE_HIDDEN.contains(&cmd.id) && crate::commands_ext::is_palette_command(cmd.id)
}

pub(super) fn register(ctx: &mut BuildContext, deps: &CommandDeps) {
    // F1 is the platform convention on Windows and Linux and is unbound in this app
    // (F2, F3, F7 and F9 through F11 are taken; F1 was not). macOS has no F1 help
    // convention, but leaving it bound there costs nothing and keeps one description of
    // the shortcut across platforms.
    ctx.register_shortcut_global(
        Shortcut::new("help.topics")
            .group(ShortcutGroup::Help)
            .name(tr!(shortcut_name_help_topics()))
            .primary(KeyStroke::new(Key::F1, Modifiers::NONE))
            .build(),
    );
    ctx.register_action_global(Action::new("help.topics").on_invoke(|_i, c| {
        // `None`: a reader returning to a Help window they left open has not asked to
        // lose their place. See `open_or_focus_help`.
        open_or_focus_help(c, None);
    }));

    // No chord: this is a command you find by name, and every chord spent is one the
    // writer cannot have. It is still rebindable in Settings ▸ Keymap, because the
    // registry lists it either way.
    ctx.register_shortcut_global(
        Shortcut::new("help.shortcuts")
            .group(ShortcutGroup::Help)
            .name(tr!(shortcut_name_help_shortcuts()))
            .build(),
    );
    // The screen-reader guide, by name and from the Help menu. No chord, like
    // `help.shortcuts` above, and for the same reason.
    ctx.register_shortcut_global(
        Shortcut::new("help.screen_reader")
            .group(ShortcutGroup::Help)
            .name(tr!(shortcut_name_help_screen_reader()))
            .build(),
    );
    ctx.register_action_global(Action::new("help.screen_reader").on_invoke(|_i, c| {
        open_or_focus_help(c, Some(crate::help::SCREEN_READER_TOPIC));
    }));
    // Another tip in the status bar, now, whatever the startup setting says: the
    // way to read one on purpose, and the way to get one back after it has left
    // by itself. No chord, like its neighbours.
    ctx.register_shortcut_global(
        Shortcut::new("help.tip")
            .group(ShortcutGroup::Help)
            .name(tr!(shortcut_name_help_tip()))
            .build(),
    );
    ctx.register_action_global(Action::new("help.tip").on_invoke(|_i, c| {
        let mut spoken = None;
        crate::tips::view_model()
            .show_another(std::time::Instant::now(), |text| spoken = Some(text));
        if let Some(text) = spoken {
            c.announce(text);
        }
    }));
    // Settings, opened straight at Keymap: every chord the app has, searchable, and
    // where one is changed. It used to open a read-only sheet whose rows took no
    // focus, so a keyboard reader met a filter field and two buttons and nothing
    // else; the sheet's own button led here.
    {
        let session = deps.session.clone();
        let undo = deps.undo_group.clone();
        ctx.register_action_global(Action::new("help.shortcuts").on_invoke(move |_i, c| {
            let session = session.clone();
            let undo = undo.clone();
            crate::settings::present(c, move || {
                crate::settings::SettingsPanel::open_to_keymap(session, &undo)
            });
        }));
    }

    // The two outward rows exist only where the running edition declares an
    // address for them (`identity::links`). Registered conditionally, exactly as
    // the matching menu rows are built, so a row can never point at an action that
    // was not registered, and an edition that declared nothing gets no command in
    // the palette that would open the community project.
    let links = crate::identity::links();
    if let Some(url) = links.website {
        ctx.register_shortcut_global(
            Shortcut::new("help.website")
                .group(ShortcutGroup::Help)
                .name(tr!(shortcut_name_help_website()))
                .build(),
        );
        ctx.register_action_global(Action::new("help.website").on_invoke(move |_i, c| {
            crate::shared::external_link::open_external_link(&url, c);
        }));
    }

    if links.translation_form.is_some() {
        ctx.register_shortcut_global(
            Shortcut::new("help.report_translation")
                .group(ShortcutGroup::Help)
                .name(tr!(shortcut_name_help_report_translation()))
                .build(),
        );
        ctx.register_action_global(Action::new("help.report_translation").on_invoke(|_i, c| {
            crate::translation_report::window::open_or_focus_translation_report(c, None);
        }));
    }

    if let Some(url) = links.issues {
        ctx.register_shortcut_global(
            Shortcut::new("help.report")
                .group(ShortcutGroup::Help)
                .name(tr!(shortcut_name_help_report()))
                .build(),
        );
        ctx.register_action_global(Action::new("help.report").on_invoke(move |_i, c| {
            crate::shared::external_link::open_external_link(&url, c);
        }));
    }

    // Asking on purpose, which is a different thing from the once-a-day check and
    // obeys neither its cadence nor its setting: a reader who opens this menu has
    // asked a question and is owed an answer now.
    //
    // Registered only where the channel shows update state at all. On a Flathub or
    // distribution install there is no honest answer to give about *this* copy, so
    // the row is absent rather than present and misleading. No chord: this is a
    // command you find by name, and it still reaches the command palette and
    // Settings ▸ Keymap from the registry.
    if crate::updates::shows_update_state() {
        ctx.register_shortcut_global(
            Shortcut::new("help.check_updates")
                .group(ShortcutGroup::Help)
                .name(tr!(shortcut_name_help_check_updates()))
                .build(),
        );
        ctx.register_action_global(Action::new("help.check_updates").on_invoke(|_i, c| {
            crate::updates::view_model().check_now(c, |outcome, ctx2| {
                // Auto-dismissing, never persistent, and never `.broadcast()`:
                // the reader who asked is looking at this window, and a standing
                // panel in every other one is the failure mode the passive
                // surfaces exist to avoid.
                let toast = match outcome {
                    crate::updates::CheckOutcome::Behind(a) => {
                        Toast::info(tr!(update_check_behind(version = a.version)))
                    }
                    crate::updates::CheckOutcome::Current => {
                        Toast::success(tr!(update_check_current()))
                    }
                    crate::updates::CheckOutcome::Failed(e) => {
                        Toast::error(tr!(update_check_failed(error = e)))
                    }
                };
                ctx2.show_toast(toast.id(UPDATE_TOAST_ID).auto_dismiss_after(TOAST_DWELL));
            });
        }));
    }

    // Ctrl+Shift+P: the convention every editor with a palette uses, and unbound here.
    ctx.register_shortcut_global(
        Shortcut::new("app.command_palette")
            .group(ShortcutGroup::Help)
            .name(tr!(shortcut_name_command_palette()))
            .primary(KeyStroke::ctrl_shift(Key::P))
            .build(),
    );
    ctx.register_action_global(Action::new("app.command_palette").on_invoke(|_i, c| {
        CommandPalette::new().include(belongs_in_palette).present(c);
    }));
}
