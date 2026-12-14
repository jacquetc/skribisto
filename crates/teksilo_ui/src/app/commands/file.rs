// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Project and application lifecycle: New / Open / Open-a-given-path / Import / Close /
//! Settings / Quit / Welcome.
//!
//! **Every door that replaces this window's project goes through the guard.** New Work and
//! Open Work both close the open `Work` first, so both ask
//! [`ProjectSwitchViewModel`](crate::project::ProjectSwitchViewModel) rather
//! than calling the backend — which is what they used to do, destroying unsaved edits
//! outright. The guard performs the switch itself, now or once the deferred save lands;
//! these actions only *ask* for it.

use teksilo::core::modal::{ModalCloseBehavior, ModalPresentation, ModalRequest};
use teksilo::prelude::*;

use crate::import_document::panel::{ImportDocumentOptions, present_import_document};
use crate::import_manuskript::panel::present_import_manuskript;
use crate::import_plume::panel::present_import_plume;
use crate::import_scrivener::panel::present_import_scrivener;
use crate::intents::AppIntent;
use crate::new_work::panel::NewWorkPanel;
use crate::project::PendingSwitch;
use crate::settings::SettingsPanel;

use super::super::open_work_flow;
use super::CommandDeps;
use crate::shared::shortcut_group::{ShortcutGroup, ShortcutGroupExt};

pub(super) fn register(ctx: &mut BuildContext, deps: &CommandDeps) {
    // Work ▸ Save as folder, named so a second door (the Resources dock's offer to
    // switch a large single-file project) opens the same dialog.
    {
        let app_ctx = deps.app_ctx.clone();
        let ids = deps.ids.clone();
        let work = deps.session.single_work.clone();
        let save_as = deps.save_as.clone();
        ctx.register_action_global(Action::new("work.save_as_folder").on_invoke(move |_i, c| {
            crate::shell::project_menus::work::save_as_folder(c, &app_ctx, &ids, &work, &save_as);
        }));
    }
    ctx.register_shortcut_global(
        Shortcut::new("work.new")
            .group(ShortcutGroup::Work)
            .name(tr!(shortcut_name_work_new()))
            .primary(KeyStroke::ctrl(Key::N))
            .build(),
    );
    {
        let switch = deps.project_switch.clone();
        let ids = deps.ids.clone();
        let registry = deps.registry.clone();
        let app_ctx = deps.app_ctx.clone();
        let role = deps.role;
        ctx.register_action_global(Action::new("work.new").on_invoke(move |_i, c| {
            // A window that may not switch in place (attached, or a live
            // sibling) presents the form in "create beside this window" mode.
            if !crate::app::may_switch_project_in_place(&registry, &ids, role) {
                let Some(factory) = c
                    .app_state::<crate::shell::windows::ProjectWindowFactory>()
                    .cloned()
                else {
                    return;
                };
                let app_ctx = app_ctx.clone();
                c.present_modal(
                    ModalRequest::deferred(move |t| {
                        t.add(NewWorkPanel::new_beside_current(app_ctx, factory))
                    })
                    .presentation(ModalPresentation::InTree)
                    .title(tr!(new_work_title()).resolve_now())
                    .close_behavior(ModalCloseBehavior::EscapeOrClickOutside)
                    .size(640, 620),
                );
                return;
            }
            switch.request(c, PendingSwitch::NewWork, ids.work_id.get())
        }));
    }

    // Open Work (Ctrl+O): native picker for an existing `.skrib`, then the guard, then load.
    // The guard runs *after* the pick, so cancelling the picker — or choosing a backup file,
    // which opens in its own window and leaves this project untouched — never prompts about
    // unsaved changes.
    ctx.register_shortcut_global(
        Shortcut::new("work.open")
            .group(ShortcutGroup::Work)
            .name(tr!(shortcut_name_work_open()))
            .primary(KeyStroke::ctrl(Key::O))
            .build(),
    );
    {
        let switch = deps.project_switch.clone();
        let ids = deps.ids.clone();
        let registry = deps.registry.clone();
        let role = deps.role;
        let copies = deps.copies.clone();
        ctx.register_action_global(Action::new("work.open").on_invoke(move |_i, c| {
            open_work_flow(
                switch.clone(),
                ids.clone(),
                registry.clone(),
                role,
                copies.clone(),
                c,
            )
        }));
    }
    // Work ▸ Save a copy for another device… and Work ▸ Bring in a copy…
    {
        let copies = deps.copies.clone();
        ctx.register_action_global(
            Action::new("work.share_copy").on_invoke(move |_i, c| copies.share(c)),
        );
        let copies = deps.copies.clone();
        ctx.register_action_global(
            Action::new("work.bring_in_copy").on_invoke(move |_i, c| copies.bring_in(c)),
        );
    }
    // Work ▸ Exchange with another device…
    {
        let exchange = deps.exchange.clone();
        ctx.register_action_global(
            Action::new("work.exchange")
                .on_invoke(move |_i, c| crate::exchange::present(c, exchange.clone())),
        );
    }
    // Open an already-chosen path (payload in the intent) — the switcher popover's "Open
    // here" and the import toast's "Open now", both of which live outside `App` and pick the
    // path themselves. Same guard, no picker.
    {
        let switch = deps.project_switch.clone();
        let ids = deps.ids.clone();
        let registry = deps.registry.clone();
        let role = deps.role;
        ctx.register_action_global(Action::new("work.open_path").on_invoke(move |i, c| {
            if let Some(AppIntent::OpenWorkPath { path }) = AppIntent::from_intent(i) {
                if !crate::app::may_switch_project_in_place(&registry, &ids, role) {
                    crate::shell::windows::open_or_focus_project(c, path);
                    return;
                }
                switch.request(c, PendingSwitch::OpenWork(path.clone()), ids.work_id.get());
            }
        }));
    }

    // Work ▸ New Window (Ctrl+Shift+N): a SECOND window onto the Work this
    // window is already showing.
    //
    // The one project command that mutates nothing. Both windows share the live
    // `WorkSession` — one store view, one undo stack, one set of open documents,
    // one dirty state — so a scene typed in either is the same edit, and only
    // the last of them to close ends the project. What each window keeps to
    // itself is its desk: its own tabs, split editor, docks and outline. That is
    // the point of the command (two chapters side by side, or the binder pinned
    // to a second monitor), and it is why this is not "open the file again":
    // loading the same `.skrib` twice would give two independent, silently
    // diverging copies racing each other onto one path.
    //
    // Resolution and refcounting happen in
    // `ProjectWindowFactory::attached_window_config`, which needs both this
    // window's `work_id` and its project path — the latter for the new window's
    // persistence id. A `None` from it means the Work stopped being open between
    // the menu opening and the click (the menu item is hidden without a project,
    // so this is a race, not a normal path); doing nothing is the right answer,
    // since the thing the user asked for a second view of no longer exists.
    ctx.register_shortcut_global(
        Shortcut::new("window.new")
            .group(ShortcutGroup::Work)
            .name(tr!(shortcut_name_window_new()))
            .primary(KeyStroke::new(Key::N, Modifiers::CTRL | Modifiers::SHIFT))
            .build(),
    );
    {
        let app_ctx = deps.app_ctx.clone();
        let ids = deps.ids.clone();
        ctx.register_action_global(Action::new("window.new").on_invoke(move |_i, c| {
            let Some(work_id) = ids.work_id.get() else {
                return;
            };
            // The Work's own path, resolved through this window's `work_info_id`
            // — never `get_all_work_info`'s first entry, which with several Works
            // open answers about somebody else's project (see
            // `current_project_path`'s doc).
            let Some(path) = crate::current_project_path(&app_ctx, &ids) else {
                return;
            };
            let Some(factory) = c
                .app_state::<crate::shell::windows::ProjectWindowFactory>()
                .cloned()
            else {
                return;
            };
            // `None`: Work ▸ New Window opens the project, not one document —
            // the tab-strip menu's "Move into a new window" is what names an item.
            if let Some((config, _state)) = factory.attached_window_config(work_id, &path, None) {
                c.open_window(config);
            }
        }));
    }

    // Import from Plume Creator: present the Import Plume modal (menu-only, no shortcut).
    // Global so the title-bar overlay menu reaches it — like work.new. The body lives in
    // `import_plume::panel` because the Launcher registers this same action on its own
    // widget tree (see `welcome::panel`), and one command must not have two implementations.
    ctx.register_action_global(
        Action::new("work.import_plume").on_invoke(|_i, c| present_import_plume(c)),
    );
    // Same shape as the Plume row above, and registered the same way: the body
    // lives in `import_manuskript::panel` because the Launcher registers this
    // same action on its own tree.
    ctx.register_action_global(
        Action::new("work.import_manuskript").on_invoke(|_i, c| present_import_manuskript(c)),
    );

    // Import a Scrivener project: the wizard over this window's own view-model (Tier 3),
    // since the inspection it runs is wired to this window's tree. No chord, so the
    // command palette lists it by name, the shape of `help.shortcuts`; the Launcher
    // registers the same action on its own tree over its own view-model.
    ctx.register_shortcut_global(
        Shortcut::new("work.import_scrivener")
            .name(tr!(shortcut_name_work_import_scrivener()))
            .build(),
    );
    if let Some(import) = deps.import_scrivener.clone() {
        let reviewing = import.clone();
        let opening = import.clone();
        ctx.register_action_global(
            Action::new("work.import_scrivener").on_invoke(move |_i, c| {
                present_import_scrivener(c, opening.clone(), None);
            }),
        );
        // A failed import's **Review the import again**: the wizard, already reading the project.
        ctx.register_action_global(Action::new("work.import_scrivener_path").on_invoke(
            move |i, c| {
                if let Some(AppIntent::ImportScrivenerPath { path }) = AppIntent::from_intent(i) {
                    present_import_scrivener(c, reviewing.clone(), Some(path.clone()));
                }
            },
        ));
        register_scrivener_report(ctx, deps, import);
    }
    // **Open now** after a Scrivener import: the new project in a window of its own,
    // beside this one, through the door every "a window on this project" goes through.
    ctx.register_action_global(Action::new("work.open_path_new_window").on_invoke(|i, c| {
        if let Some(AppIntent::OpenWorkPathInNewWindow { path }) = AppIntent::from_intent(i) {
            crate::shell::windows::open_or_focus_project(c, path);
        }
    }));

    // Import documents (Markdown / plain text) INTO the open project: presents the wizard.
    // Menu-only, no shortcut. Global so the title-bar overlay menu reaches it.
    //
    // Unlike `work.import_plume` just above, the view-model is **threaded**, not looked up in
    // `app_state`: Plume produces a brand-new file nobody has opened, so one shared instance is
    // right for it; this one writes into the Work *this window* shows, and `app_state` holds
    // exactly one process-wide slot seeded by whichever window was built first. That lookup
    // would land an imported manuscript in another project — silently, and undoably only on
    // that project's stack.
    {
        let import = deps.import_document.clone();
        ctx.register_action_global(Action::new("work.import_document").on_invoke(move |_i, c| {
            present_import_document(c, import.clone(), ImportDocumentOptions::default());
        }));
    }

    // The binder's "Import here…" — the same wizard, opened already pointing at the row
    // the writer right-clicked. Data-bearing, because the outline row is the only place
    // that knows which row that was; `BinderTreeKey` travels rather than a store id, for
    // the reason every persisted or forwarded row reference in this app does.
    {
        let import = deps.import_document.clone();
        ctx.register_action_global(Action::new("binder.import_here").on_invoke(move |i, c| {
            let Some(AppIntent::ImportHere { destination }) = AppIntent::from_intent(i) else {
                return;
            };
            present_import_document(
                c,
                import.clone(),
                ImportDocumentOptions {
                    destination: Some(*destination),
                },
            );
        }));
    }

    // Close Work (Ctrl+W): the `work.close` *action* is registered in `App::build` (it shares
    // the unsaved-changes guard with the window close); here we only add its global shortcut.
    ctx.register_shortcut_global(
        Shortcut::new("work.close")
            .group(ShortcutGroup::Work)
            .name(tr!(shortcut_name_work_close()))
            .primary(KeyStroke::ctrl(Key::W))
            .build(),
    );

    // Settings (Ctrl+,): present the settings modal.
    ctx.register_shortcut_global(
        Shortcut::new("app.settings")
            .group(ShortcutGroup::Work)
            .name(tr!(shortcut_name_app_settings()))
            .primary(KeyStroke::ctrl(Key::Character(',')))
            .build(),
    );
    {
        let session = deps.session.clone();
        let undo = deps.undo_group.clone();
        ctx.register_action_global(Action::new("app.settings").on_invoke(move |_i, c| {
            let session = session.clone();
            // One door for every entry point — presentation, title and close
            // behaviour are stated once, in `settings::present`.
            let undo = undo.clone();
            crate::settings::present(c, move || SettingsPanel::new(session, &undo));
        }));
    }

    // Settings, opened straight at Editor ▸ Writing games — what the games
    // dock's own button fires. A separate action rather than a payload on
    // `app.settings` because that is how this app already addresses a specific
    // settings page (see `SettingsPanel::open_to_dictionaries`/`open_to_backup`).
    {
        let session = deps.session.clone();
        let undo = deps.undo_group.clone();
        ctx.register_action_global(Action::new("app.settings.games").on_invoke(move |_i, c| {
            let session = session.clone();
            let undo = undo.clone();
            crate::settings::present(c, move || SettingsPanel::open_to_games(session, &undo));
        }));
    }

    // Settings, opened straight at Appearance & Behaviour ▸ Themes:
    // what the focus-mode quick-settings popover's "Manage themes…" button fires.
    // Same shape as `app.settings.games` above, and for the same reason: that
    // popover exists so a writer in focus mode is not made to open the whole
    // preferences window and go hunting, and firing the generic `app.settings`
    // landed them on Editor ▸ Scene typography, which is exactly the hunt.
    {
        let session = deps.session.clone();
        let undo = deps.undo_group.clone();
        ctx.register_action_global(Action::new("app.settings.themes").on_invoke(move |_i, c| {
            let session = session.clone();
            let undo = undo.clone();
            crate::settings::present(c, move || SettingsPanel::open_to_themes(session, &undo));
        }));
    }

    // Settings, opened at whichever page the intent names: what a tip's "Show
    // me" fires. One action carrying the page rather than one action per page,
    // because a tip may lead to any of them and each new tip would otherwise
    // need a new action here.
    {
        let session = deps.session.clone();
        let undo = deps.undo_group.clone();
        ctx.register_action_global(Action::new("app.settings.page").on_invoke(move |i, c| {
            let Some(AppIntent::OpenSettingsPage { page }) = AppIntent::from_intent(i) else {
                return;
            };
            let page = page.to_string();
            let session = session.clone();
            let undo = undo.clone();
            crate::settings::present(c, move || {
                SettingsPanel::open_to_page(&page, session, &undo)
            });
        }));
    }

    // Quit (Ctrl+Q): really terminates the process, accounting for **every** open Work
    // first — see `QuitSequencer`'s module doc. Single-instance means several project
    // windows in one process is the ordinary shape, so Quit must guard all of them, not
    // just the invoking window's.
    //
    // Deliberately still NOT `close_window()`: that lands on the project window's close
    // guard, which always returns to the Launcher rather than terminating. The title-bar
    // X / Alt+F4 path is unchanged (still `close_window()`, still returns to the Launcher) —
    // closing *a window* and quitting *the app* are different requests.
    ctx.register_shortcut_global(
        Shortcut::new("app.quit")
            .group(ShortcutGroup::Work)
            .name(tr!(shortcut_name_app_quit()))
            .primary(KeyStroke::ctrl(Key::Q))
            .build(),
    );
    {
        let quit = deps.quit.clone();
        ctx.register_action_global(Action::new("app.quit").on_invoke(move |_i, ctx| {
            quit.begin(ctx);
        }));
    }

    // "Welcome" now means "close this work and go back to the Launcher" (the launcher-window
    // model — Welcome is a real window, not a modal any more). Fired from File ▸ Welcome….
    // A pure alias for `work.close`, dispatched by name, so it shares
    // that action's exact guard (unsaved-changes prompt, the on-close backup, backup-mode
    // handling) rather than bypassing it — do NOT inline a second copy of that logic here.
    // Global so the title-bar overlay menu reaches it (house rule).
    ctx.register_action_global(
        Action::new("welcome.show").on_invoke(|_i, c| c.send_intent(Intent::new("work.close"))),
    );
}

/// The Scrivener import report's two doors in a project window: the command palette's
/// entry, which reopens this window's last report, and a result notice's **See report**
/// (on the notice or in the notification log), which opens that import's. No chord, so the palette lists
/// it by name. Each item of a report about the project this window shows opens its row.
fn register_scrivener_report(
    ctx: &mut BuildContext,
    deps: &CommandDeps,
    import: crate::import_scrivener::ImportScrivenerViewModel,
) {
    ctx.register_shortcut_global(
        Shortcut::new(crate::import_scrivener::REPORT_ACTION)
            .name(tr!(shortcut_name_work_import_scrivener_report()))
            .build(),
    );
    let window = WindowProject {
        app_ctx: deps.app_ctx.clone(),
        ids: deps.ids.clone(),
    };
    {
        let (import, window) = (import.clone(), window.clone());
        ctx.register_action_global(
            Action::new(crate::import_scrivener::REPORT_ACTION).on_invoke(move |_i, c| {
                let project = window.path();
                import.show_window_report(c, project.as_deref(), Some(window.finder()));
            }),
        );
    }
    ctx.register_action_global(Action::new("work.import_scrivener_report_of").on_invoke(
        move |i, c| {
            if let Some(AppIntent::ImportScrivenerReportOf { output_path }) =
                AppIntent::from_intent(i)
            {
                let project = window.path();
                import.show_report_of(c, output_path, project.as_deref(), Some(window.finder()));
            }
        },
    ));
}

/// The project this window shows, as the import report asks about it.
#[derive(Clone)]
struct WindowProject {
    app_ctx: std::rc::Rc<frontend::AppContext>,
    ids: crate::app_ids::AppIds,
}

impl WindowProject {
    /// The `.skrib` this window shows, if any.
    fn path(&self) -> Option<String> {
        crate::current_project_path(&self.app_ctx, &self.ids)
    }

    /// Finds a live row of this window's project by uid: its id and its title.
    fn finder(&self) -> crate::import_scrivener::report_vm::ItemFinder {
        let (app_ctx, ids) = (self.app_ctx.clone(), self.ids.clone());
        std::rc::Rc::new(move |uid| {
            let work_id = ids.work_id.get()?;
            crate::models::binder_stream::ordered_flat_items(&app_ctx, work_id)
                .into_iter()
                .find(|(_, item)| item.uid == uid)
                .map(|(_, item)| (item.id, item.title))
        })
    }
}
