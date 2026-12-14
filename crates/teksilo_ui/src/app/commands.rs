// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The app's **scriptable command surface** — every global action and shortcut, grouped by
//! the feature it drives. Pure registration: each block clones the handles it needs out of
//! [`CommandDeps`] and hands a closure to the framework. Nothing here builds a widget.
//! Extracted out of `App::build` so that function is wiring + composition, not a wall of
//! action registrations.
//!
//! ## Everything is `_global`
//!
//! Every registration uses `register_action_global` / `register_shortcut_global`, never the
//! plain forms. Intents walk source-widget → root, so a plain `register_action` only fires
//! when the registering widget is on that path — and the title-bar menu renders in an
//! **overlay**, a sibling of `App`, which never touches it. The global forms are consulted
//! as a dispatch *fallback* regardless of origin (menu overlay, global shortcut, content),
//! which is the only thing that makes the menu work.
//!
//! ## Why the bare function keys
//!
//! A Global shortcut is resolved *before* the focused widget sees the raw key. That is what
//! lets Ctrl+F reach the find banner instead of being eaten by the editor — and equally why
//! F9/F7/F10 are bare function keys rather than Ctrl+letter chords: any Ctrl+letter
//! registered here would shadow one of `RichTextEditor`'s built-in commands (Ctrl+B bold,
//! Ctrl+E centre-align, …).
//!
//! ## Grouping
//!
//! By the feature each command drives, not by where it happens to appear in a menu:
//! [`view`] (docks + find banner), [`trash`], [`editor`] (spell-check, open item,
//! add-to-dictionary, save), [`export`], [`mod@file`] (project/app lifecycle), [`comments`],
//! [`mod@format`], [`templates`], [`binder`] (outline tree verbs), `go` (prev/next
//! Scene/Chapter/Note, scoped to the focused item's own binder).

use std::rc::Rc;

use teksilo::prelude::*;
use teksilo::widgets::DockWidgetId;

use frontend::AppContext;

use crate::binder::OutlineViewModel;
use crate::editors::EditorsViewModel;
use crate::export::ExportViewModel;
use crate::models::OpenDocsStore;
use crate::project::ProjectSwitchViewModel;
use crate::search::SearchReplaceViewModel;
use crate::shared::{FocusViewModel, FullscreenViewModel};
use crate::spellcheck::{DictionariesViewModel, UserDictionaryViewModel};
use crate::trash::TrashViewModel;

mod binder;
mod comments;
mod edit;
mod editor;
mod export;
mod file;
mod footnotes;
mod format;
mod go;
mod help;
mod images;
mod resources;
mod story_bible;
mod templates;
mod trash;
mod view;

/// The handles the command closures capture.
///
/// One bundle rather than fifteen parameters: every block clones only the fields it needs,
/// and adding a command that reaches a new view-model is one field here instead of a wider
/// signature on six functions. `App` builds it once per `build()` — the fields are all
/// cheap `Rc`/`Signal` clones of state that outlives any single build.
pub(super) struct CommandDeps {
    pub app_ctx: Rc<AppContext>,
    /// This window's own id-only Work state — threaded so `app.quit`'s guard
    /// (and any future close-adjacent command) resolves the *right* Work via
    /// `guard_unsaved_exit`. There is no app-wide `AppIds` (see
    /// `crate::app_ids`'s module doc and `close_outgoing_work`'s doc for why).
    pub ids: crate::app_ids::AppIds,
    /// The whole Tier-2 bundle for this window's own Work — threaded so
    /// `app.settings` can build `SettingsPanel` over the RIGHT Work's session
    /// instead of `ctx.app_state`'s stale, first-window-wins slot (see
    /// `SettingsPanel`'s own `session` field doc).
    pub session: crate::sessions::WorkSession,
    /// The app-global Work registry.
    pub registry: crate::sessions::WorkRegistry,
    /// How this window reached its Work — see [`crate::app::WindowRole`].
    /// Paired with `registry`/`ids` by `crate::app::may_switch_project_in_place`,
    /// which the New Work / Open Work doors in [`mod@file`] consult before
    /// replacing this window's project.
    pub role: crate::app::WindowRole,
    /// The app-global quit sequencer — `app.quit`'s whole implementation. Shared
    /// (not per-window) precisely because a quit spans every window: two windows
    /// running their own sequence over the same Works would prompt twice for each.
    pub quit: crate::project::QuitSequencer,
    pub outline: OutlineViewModel,
    /// This window's formatting resolver — the only thing that can answer "which editor has
    /// the caret". The template commands gate on its `has_target` and read/write through
    /// the handle it resolves, so they reach every registered editor rather than only the
    /// ones a tab happens to own.
    pub format: crate::format::FormatViewModel,
    /// Which history Ctrl+Z means in this window — see [`crate::edit`].
    pub undo_group: crate::edit::UndoGroupViewModel,
    /// This window's own "was I maximized/floating before I went fullscreen"
    /// memory — minted fresh per window (never a `ctx.app_state` lookup, see
    /// `FullscreenViewModel`'s own doc for why a shared instance would answer
    /// with the wrong window's memory the moment a second project window
    /// exists).
    pub fullscreen: FullscreenViewModel,
    /// This window's own distraction-free state (Increment 2) — minted fresh
    /// per window, never a `ctx.app_state` lookup, for the same reason as
    /// `fullscreen` above (see `FocusViewModel`'s own doc).
    pub focus: FocusViewModel,
    pub editors: EditorsViewModel,
    /// This window's comment view-model — threaded only so the two "add comment"
    /// commands can ask the *resolved* signature whether the remark they just
    /// created is unsigned, rather than keeping a second copy of that rule.
    pub comments: crate::comments::CommentsViewModel,
    pub trash: TrashViewModel,
    pub search: SearchReplaceViewModel,
    pub project_switch: ProjectSwitchViewModel,
    pub dictionaries: DictionariesViewModel,
    pub spell_docs: OpenDocsStore,
    /// Tier-2 (per-open-Work), threaded from `sessions::WorkSession` — never via
    /// `ctx.app_state::<T>()`: that slot is one process-wide value, so with a
    /// second Work open in a second window the lookup would silently resolve
    /// to whichever Work's session registered it first, and "Add to
    /// dictionary" fired from this window would write into *that* Work's
    /// personal dictionary instead of this window's own.
    pub user_dictionary: UserDictionaryViewModel,
    /// Tier-2 (per-open-Work, bound to this window's own `ids`) — threaded
    /// rather than looked up via `ctx.app_state::<ExportViewModel>()`: see
    /// `user_dictionary`'s doc above for why an `app_state` lookup would be
    /// wrong the moment a second Work opens in a second window.
    pub export: ExportViewModel,
    /// Tier-3 (per WINDOW, bound to this window's own `ids`) — threaded for the
    /// same reason as `export` above, and one sharper: this wizard writes into
    /// the Work whose window it was opened from, so an `app_state` lookup could
    /// land a whole imported manuscript in the wrong project.
    pub import_document: crate::import_document::ImportDocumentViewModel,
    /// Tier-3 (per WINDOW): the Scrivener wizard this window opens, whose inspection is
    /// wired to this window's tree. `None` only in a tree with no project-import job.
    pub import_scrivener: Option<crate::import_scrivener::ImportScrivenerViewModel>,
    /// Fixed dock ids (see [`crate::docks`]) that a command does more than reveal.
    /// The plain "show this panel" commands take theirs from `docks::panels`.
    pub search_dock: DockWidgetId,
    /// The timeline band, for `timeline.show` — the only door into it, since a
    /// hidden bottom side leaves no rail glyph behind.
    pub timeline_dock: DockWidgetId,
    /// The Scratchpad panel, revealed when a search result found in a scratchpad is
    /// opened.
    pub scratchpad_dock: DockWidgetId,
    /// This window's Scratchpad view-model, which selects such a result once its panel
    /// shows the item.
    pub scratchpad: crate::scratchpad::ScratchpadViewModel,
    /// This window's Resources view-model: the two commands a text fires at it, and
    /// the files dropped on a text that are not pictures.
    pub resources: crate::resources::ResourcesViewModel,
    /// This window's name picker, which `story_bible.insert_name` opens at the caret.
    pub name_picker: crate::story_bible::name_picker::NamePickerViewModel,
    /// This window's Save As view-model, for the named `work.save_as_folder` command.
    pub save_as: crate::save::SaveAsViewModel,
    /// This window's copies view-model: the copy for another device, and
    /// bringing one in.
    pub copies: crate::copies::CopiesViewModel,
    /// This window's exchange with another device.
    pub exchange: crate::exchange::ExchangeViewModel,
    /// Derived: the work has edits not on disk.
    pub unsaved: Signal<bool>,
    /// A backup file is open here — Save is off.
    pub backup_mode: Signal<bool>,
}

/// Register every global action and shortcut.
///
/// Order is not significant — these are independent registrations keyed by name; the
/// framework resolves an intent against the whole set. Grouped calls, not one flat list, so
/// each feature's commands stay findable.
pub(super) fn register_all(ctx: &mut BuildContext, deps: &CommandDeps) {
    edit::register(ctx, deps);
    view::register(ctx, deps);
    trash::register(ctx, deps);
    editor::register(ctx, deps);
    export::register(ctx, deps);
    file::register(ctx, deps);
    comments::register(ctx, deps);
    footnotes::register(ctx, deps);
    format::register(ctx, deps);
    templates::register(ctx, deps);
    binder::register(ctx, deps);
    go::register(ctx, deps);
    help::register(ctx, deps);
    images::register(ctx, deps);
    resources::register(ctx, deps);
    story_bible::register(ctx, deps);
}
