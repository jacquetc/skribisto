// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `ProjectSwitchViewModel` — the unsaved-changes guard for **replacing this
//! window's project in place**.
//!
//! A window shows exactly one project, and four commands swap it for another
//! one *without going through a close*:
//!
//!   * **New Work** (Ctrl+N / File ▸ New Work) — `new_work`
//!   * **Open Work** (Ctrl+O / File ▸ Open Work…) — `load_work`
//!   * the project switcher's **"Open here"** — `load_work`
//!   * the Plume importer's **"Open now"** toast action — `load_work`
//!
//! `EditorsViewModel::close_all` explicitly does not flush or prompt — that's
//! the close flow's job — so without this guard all four would silently
//! discard unsaved edits. The close paths (window X, Alt+F4, Ctrl+Q, Ctrl+W,
//! File ▸ Close Work) have always prompted; these simply never called it.
//!
//! **The outgoing Work's backend subtree.** `new_work`/`load_work` no longer
//! close the previous Work themselves (so two different Works can coexist in
//! two windows), so [`ProjectSwitchViewModel::perform`]'s `OpenWork` branch calls
//! `crate::app::close_outgoing_work` itself, right before `load_work`. The
//! `NewWork` branch only shows the form here — the actual close happens later,
//! on "Create Work" (`NewWorkViewModel::create`), so cancelling the form never
//! leaves the window projectless. The outgoing Work's id is threaded through as
//! a plain parameter, resolved by each of the four doors from THEIR OWN
//! window's `AppIds`. There is no app-wide `AppIds` (see `crate::app_ids`'s
//! module doc): a process-wide one would answer with the wrong window's id once
//! a second Work is open elsewhere.
//!
//! This view-model *is* that guard, factored so all four doors share one branch
//! order — [`unsaved_decision`], which `work.close` also matches on, so the two
//! guards cannot drift apart:
//!
//! | open project | outcome |
//! |---|---|
//! | clean | switch now |
//! | dirty, autosave on | save, then switch when the write lands (no prompt) |
//! | dirty, autosave off | ask: **Save** / **Discard** / **Cancel** |
//! | dirty, backup mode | ask: **Discard** / **Cancel** — Save is off for a backup file; Save As and Restore are how those edits are kept |
//!
//! **The switch is deferred, not raced.** `save_work` returns immediately and
//! writes on a background thread; switching as soon as it was *started* would
//! tear the store out from under it. A Save-branch switch is parked in
//! [`ProjectSwitchViewModel::pending`] and performed only when its own write lands — waited on by
//! **edit sequence** ([`ProjectSwitchViewModel::on_saved`], `saved_seq >= covers`), not "a save
//! finished": with autosave on, a `save_work` can already be in flight when the
//! guard asks for one, its snapshot predating our flush, and the op that
//! finally carries our edits may be a coalesced follow-up with a different id.
//!
//! **A save that fails** is asked about rather than dropped
//! ([`ProjectSwitchViewModel::on_save_failed`],
//! [`crate::project::save_failed_question`]): with autosave on, a dropped switch
//! saved again on the next New/Open, failed again and stayed again. *Continue
//! without saving* performs the switch the way Discard does; Cancel keeps the
//! project, and every edit in it.
//!
//! Single-instance live state: created in `main.rs` and registered as
//! app-state; `App::build` takes it from there to install its hooks and to
//! serve the `work.new` / `work.open` / `work.open_path` actions. The two
//! doors outside `App` — the project-switcher popover and the import toast —
//! fire the `work.open_path` intent rather than reaching in for this
//! view-model, keeping the view-model graph a DAG. The two things only the
//! view layer can do (flush editors to disk; show the New Work form) are
//! injected by `App::build` as hooks — the same idiom the backup scheduler
//! uses for its flush.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use teksilo::prelude::*;
use teksilo::widgets::{
    EventContextMessageBoxExt, MessageBox, MessageBoxButton, MessageBoxButtons, StandardButton,
};

use frontend::AppContext;
use frontend::commands::work_management_commands;
use frontend::work_management::LoadWorkDto;

use crate::project::save_failed_question::{
    Leaving, SaveFailedAnswer, ask_after_failed_save, work_title,
};
use crate::shared::long_op::CapturedWork;

/// The window action that performs a switch the writer chose Discard for. See
/// [`ProjectSwitchViewModel::after_discard`].
pub const PERFORM_DISCARDED: &str = "project.switch.discarded";

/// A project switch, either performed at once or parked until the save lands.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum PendingSwitch {
    #[default]
    None,
    /// Put the New Work form on screen; it creates the work (in place) on confirm.
    NewWork,
    /// Load this already-chosen `.skrib` path over the open project.
    OpenWork(String),
}

/// What to do about the open project's unsaved edits before something takes it
/// away. **The one branch order every unsaved-changes guard in the app shares** —
/// the four switch doors here, and `work.close` (Ctrl+W / File ▸ Close Work).
///
/// Pure, so it is testable without a widget tree (this crate has no `EventContext`
/// harness), and single-sourced so the guards cannot silently drift apart: what
/// happens to your unsaved chapter must not depend on *which* command is about to
/// discard it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnsavedDecision {
    /// Nothing to protect — go ahead now.
    Proceed,
    /// Save first (autosave is on: the user already said "just save"), then go
    /// ahead when the write lands. No prompt.
    SaveThenProceed,
    /// Ask: Save / Discard / Cancel.
    PromptSaveDiscardCancel,
    /// Backup mode: the backup file is read-only, so there is no Save to offer —
    /// only Discard / Cancel. (Save As and Restore are the ways to keep the edits,
    /// both on the banner.)
    PromptDiscardOnly,
}

/// The shared branch order (see [`UnsavedDecision`]). `unsaved` is true whenever
/// the project has edits not yet on disk — including text still sitting in an
/// editor buffer, since typing bumps it through the editors' `edited` signal (see
/// `App::build`).
/// How many extra saves a parked switch may ask for while typing continues.
const MAX_RESAVES: u8 = 3;

/// A yes/no question answered by the Work's save state — see [`ProjectSwitchViewModel::set_unsaved_probe`].
type Probe = Rc<dyn Fn() -> bool>;

pub fn unsaved_decision(unsaved: bool, backup_mode: bool, autosave: bool) -> UnsavedDecision {
    match (unsaved, backup_mode, autosave) {
        (false, _, _) => UnsavedDecision::Proceed,
        (true, true, _) => UnsavedDecision::PromptDiscardOnly,
        (true, false, true) => UnsavedDecision::SaveThenProceed,
        (true, false, false) => UnsavedDecision::PromptSaveDiscardCancel,
    }
}

/// Start a save, returning its long-operation id when one was begun.
type SaveHook = Rc<dyn Fn() -> Option<u64>>;
/// Put the New Work form on screen.
type NewWorkFormHook = Rc<dyn Fn(&mut EventContext)>;

/// A switch the writer chose Discard for, and the Work it replaces.
type DiscardedSwitch = Option<(PendingSwitch, Option<u64>)>;

#[derive(Clone)]
pub struct ProjectSwitchViewModel {
    app_ctx: Rc<AppContext>,
    /// The open project has edits not yet on disk. Maintained by `App`.
    unsaved: Signal<bool>,
    /// A *backup file* is open here — read-only, so Save is off.
    backup_mode: Signal<bool>,
    autosave: Signal<bool>,
    /// The switch waiting for the in-flight save to land.
    pending: Signal<PendingSwitch>,
    /// The **edit sequence** [`Self::pending`] is waiting to see on disk (see
    /// `save_queue`): the switch fires when `saved_seq >= this`, not merely when
    /// "a save finished" — an autosave already in flight may have gathered the
    /// store before our flush.
    pending_seq: Rc<Cell<Option<u64>>>,
    /// The Work's own "is anything unsaved?" — see [`Self::set_unsaved_probe`].
    unsaved_probe: Rc<RefCell<Option<Probe>>>,
    /// "Should a landed save be followed by one more?" — see [`Self::set_resave_probe`].
    resave_probe: Rc<RefCell<Option<Probe>>>,
    /// How many extra saves this parked switch has already asked for.
    resaves: Rc<Cell<u8>>,
    /// The OUTGOING Work [`Self::pending`] will close (see
    /// `crate::app::close_outgoing_work`) once it fires — the caller's own
    /// window's `AppIds.work_id` at the moment [`Self::request`] was called,
    /// captured here (alongside [`Self::pending_seq`]) rather than re-read
    /// later: by the time a parked switch actually performs, `App::build`'s own
    /// `LoadWork` subscriber may already have re-seeded `AppIds` for an
    /// unrelated reason, and re-reading it then would name the wrong Work (or
    /// none at all). A [`crate::shared::long_op::CapturedWork`] — see that type's doc
    /// (and [`CapturedWork::given`] in particular: this view-model holds no
    /// `AppIds` of its own, so the capture happens one layer up, in each
    /// switch door's own window).
    pending_work_id: Rc<Cell<CapturedWork>>,
    /// Flush the editors and ask for a disk write, returning the edit sequence it
    /// will cover (`EditorsViewModel::request_save`). Installed by `App::build`,
    /// which is where the editors are created; a no-op until then, and in headless
    /// tests.
    save_hook: Rc<RefCell<SaveHook>>,
    /// Put the New Work form on screen (`App::build` presents the modal). A view
    /// concern, injected — this view-model owns *when* the form may appear, not
    /// what it looks like.
    new_work_form_hook: Rc<RefCell<NewWorkFormHook>>,
    /// The switch the writer chose Discard for, waiting for [`Self::perform_discarded`].
    /// See [`Self::after_discard`].
    discarded: Rc<RefCell<DiscardedSwitch>>,
    /// This window's own desk, captured before an in-place switch leaves the
    /// project. See [`Self::set_workspace_layout`].
    workspace_layout: Rc<RefCell<Option<crate::workspace_layout::WorkspaceLayoutViewModel>>>,
}

impl ProjectSwitchViewModel {
    pub fn new(
        app_ctx: Rc<AppContext>,
        unsaved: Signal<bool>,
        backup_mode: Signal<bool>,
        autosave: Signal<bool>,
    ) -> Self {
        Self {
            app_ctx,
            unsaved,
            backup_mode,
            autosave,
            pending: Signal::new(PendingSwitch::None),
            pending_seq: Rc::new(Cell::new(None)),
            unsaved_probe: Rc::new(RefCell::new(None)),
            resave_probe: Rc::new(RefCell::new(None)),
            resaves: Rc::new(Cell::new(0)),
            pending_work_id: Rc::new(Cell::new(CapturedWork::none())),
            save_hook: Rc::new(RefCell::new(Rc::new(|| None) as Rc<dyn Fn() -> Option<u64>>)),
            new_work_form_hook: Rc::new(RefCell::new(
                Rc::new(|_: &mut EventContext| {}) as Rc<dyn Fn(&mut EventContext)>
            )),
            discarded: Rc::new(RefCell::new(None)),
            workspace_layout: Rc::new(RefCell::new(None)),
        }
    }

    /// Install this window's own [`WorkspaceLayoutViewModel`](crate::workspace_layout::WorkspaceLayoutViewModel),
    /// whose desk an in-place switch saves before it leaves the project. Each project
    /// window installs its own; without one (headless tests) no desk is saved.
    pub fn set_workspace_layout(&self, layout: crate::workspace_layout::WorkspaceLayoutViewModel) {
        *self.workspace_layout.borrow_mut() = Some(layout);
    }

    /// Install "flush the editors and ask for a disk write", from `App::build`.
    /// Visible on every clone already handed out (shared cell).
    /// Wire the Work's own answer to "is anything unsaved?" —
    /// `SaveStateViewModel::is_unsaved`, which also counts a change an extension
    /// reported from a thread that cannot bump `dirty_seq`. The `unsaved` signal
    /// alone is `dirty_seq > saved_seq`, and that pair never sees such a change:
    /// without this, New Work / Open Work replaced the project over it silently.
    pub fn set_unsaved_probe(&self, probe: Rc<dyn Fn() -> bool>) {
        *self.unsaved_probe.borrow_mut() = Some(probe);
    }

    /// Wire "should a landed save be followed by one more?": still unsaved, and
    /// not because a flush failed (that would only fail again). Text typed while
    /// the parked switch's save was writing is not in it, and without this the
    /// switch replaced the project over that text.
    pub fn set_resave_probe(&self, probe: Rc<dyn Fn() -> bool>) {
        *self.resave_probe.borrow_mut() = Some(probe);
    }

    fn is_unsaved(&self) -> bool {
        self.unsaved.get() || self.unsaved_probe.borrow().as_ref().is_some_and(|p| p())
    }

    /// Bounded: each extra save needs the writer to still be typing, and a
    /// project that never settles gets the switch it asked for after a few.
    fn should_resave(&self) -> bool {
        self.resaves.get() < MAX_RESAVES && self.resave_probe.borrow().as_ref().is_some_and(|p| p())
    }

    pub fn set_save_hook(&self, hook: Rc<dyn Fn() -> Option<u64>>) {
        *self.save_hook.borrow_mut() = hook;
    }

    /// Install "present the New Work form", from `App::build`.
    pub fn set_new_work_form_hook(&self, hook: Rc<dyn Fn(&mut EventContext)>) {
        *self.new_work_form_hook.borrow_mut() = hook;
    }

    /// **The guard.** Every in-place project switch goes through here: decide what
    /// to do with the open project's unsaved edits, then switch (now, or once the
    /// save lands, or not at all).
    ///
    /// `outgoing_work_id` is the CALLER's own window's `AppIds.work_id.get()` —
    /// the Work this switch is about to replace, resolved by the caller from its
    /// own, correct-for-this-window handle rather than by this view-model reaching
    /// for the process-wide `app_state` slot (see `crate::app::close_outgoing_work`'s
    /// doc for why that distinction matters once a second Work can be open in a
    /// second window). `None` when nothing is open yet.
    pub fn request(
        &self,
        ctx: &mut EventContext,
        switch: PendingSwitch,
        outgoing_work_id: Option<u64>,
    ) {
        match unsaved_decision(
            self.is_unsaved(),
            self.backup_mode.get(),
            self.autosave.get(),
        ) {
            UnsavedDecision::Proceed => self.perform(ctx, switch, outgoing_work_id),
            UnsavedDecision::SaveThenProceed => self.defer(ctx, switch, outgoing_work_id),
            UnsavedDecision::PromptDiscardOnly => {
                let me = self.clone();
                ctx.present_message_box(
                    MessageBox::question(tr!(switch_backup_discard_title()))
                        .text(tr!(switch_backup_discard_text()))
                        .buttons(MessageBoxButtons::Custom(vec![
                            MessageBoxButton::standard(StandardButton::Discard),
                            MessageBoxButton::standard(StandardButton::Cancel),
                        ]))
                        .default_button(StandardButton::Cancel)
                        .escape_button(StandardButton::Cancel)
                        .on_result(move |r, ctx| {
                            if r.button == StandardButton::Discard {
                                me.after_discard(ctx, switch.clone(), outgoing_work_id);
                            }
                        }),
                );
            }
            UnsavedDecision::PromptSaveDiscardCancel => {
                let me = self.clone();
                let title = match switch {
                    PendingSwitch::NewWork => tr!(new_work_unsaved_question()),
                    _ => tr!(open_work_unsaved_question()),
                };
                ctx.present_message_box(
                    MessageBox::question(title)
                        .text(tr!(unsaved_changes()))
                        .buttons(MessageBoxButtons::SaveDiscardCancel)
                        .default_button(StandardButton::Save)
                        .escape_button(StandardButton::Cancel)
                        .on_result(move |r, ctx| match r.button {
                            StandardButton::Save => me.defer(ctx, switch.clone(), outgoing_work_id),
                            // Discard: the edits stay in the store, unsaved — and
                            // the switch below wipes it. That is what was asked for.
                            StandardButton::Discard => {
                                me.after_discard(ctx, switch.clone(), outgoing_work_id)
                            }
                            _ => {}
                        }),
                );
            }
        }
    }

    /// Discard was chosen: hand the switch on to this window's own action
    /// ([`PERFORM_DISCARDED`], which calls [`Self::perform_discarded`]) rather than
    /// performing it here.
    ///
    /// `ctx` is the question's, and on macOS and Windows the question is a dialog
    /// window of its own, closing as this returns: the New Work form presented from
    /// it opened inside that dialog and closed with it, so Discard put nothing on
    /// screen. An intent sent as a dialog closes goes on to the window it blocked,
    /// and from a dialog in the window it runs once that has closed, so either way
    /// the switch is performed in the project window.
    fn after_discard(
        &self,
        ctx: &mut EventContext,
        switch: PendingSwitch,
        outgoing_work_id: Option<u64>,
    ) {
        *self.discarded.borrow_mut() = Some((switch, outgoing_work_id));
        ctx.send_intent(Intent::new(PERFORM_DISCARDED));
    }

    /// Perform the switch [`Self::after_discard`] handed on. Nothing when there is
    /// none, so a stray intent does nothing.
    pub fn perform_discarded(&self, ctx: &mut EventContext) {
        let Some((switch, outgoing_work_id)) = self.discarded.borrow_mut().take() else {
            return;
        };
        self.perform(ctx, switch, outgoing_work_id);
    }

    /// Replace the open project with what is at `path` (its own path) on disk,
    /// asking nothing about unsaved changes.
    ///
    /// For the one caller that has dealt with them already: the answer "use the
    /// version on disk" to a save stopped because the project changed there
    /// (`crate::app::reopen_from_disk`), taken only once this session's text is
    /// in a rescue copy. Every other in-place switch goes through
    /// [`Self::request`].
    ///
    /// Returns whether the project opened.
    pub fn reopen_from_disk(
        &self,
        ctx: &mut EventContext,
        path: String,
        outgoing_work_id: Option<u64>,
    ) -> bool {
        self.cancel();
        let workspace_layout = self.workspace_layout.borrow().clone();
        if let Some(workspace_layout) = workspace_layout {
            crate::app::capture_workspace_layout(&workspace_layout);
        }
        self.open_in_place(ctx, &path, outgoing_work_id)
    }

    /// Park the switch and ask for a save. [`Self::on_saved`] performs it once the
    /// edits it covers are actually on disk — see the module docs on why this must
    /// not race the background gather.
    ///
    /// The switch is parked only if a save was really asked for. If the command
    /// could not be issued at all, nothing is parked: a switch waiting on a write
    /// that will never happen is a command that silently never happens. The
    /// writer is asked instead, as when a parked save fails.
    fn defer(&self, ctx: &mut EventContext, switch: PendingSwitch, outgoing_work_id: Option<u64>) {
        let save = self.save_hook.borrow().clone();
        let Some(covers) = save() else {
            self.ask_after_failed_save(ctx, switch, outgoing_work_id, None);
            return;
        };
        self.pending.set(switch);
        self.pending_seq.set(Some(covers));
        self.resaves.set(0);
        self.pending_work_id
            .set(CapturedWork::given(outgoing_work_id));
    }

    /// Do the switch. The point of no return: `OpenWork` closes the outgoing Work's
    /// backend subtree itself (see `crate::app::close_outgoing_work`) immediately
    /// before `load_work`; `NewWork` only shows the form here — the outgoing Work
    /// stays open (and closeable-again by Cancel) until `NewWorkViewModel::create`
    /// itself closes it, right before the actual `new_work` call.
    fn perform(
        &self,
        ctx: &mut EventContext,
        switch: PendingSwitch,
        outgoing_work_id: Option<u64>,
    ) {
        // Persist the outgoing project's desk (open tabs + docks) while its store is
        // still alive — the in-place switches fire no `CloseWork` of their own before
        // this point, and `load_work` (via `close_outgoing_work`, right below) closes
        // the current Work before anyone could translate a tab into its persistable
        // ordinal. (For New Work, the form is only *shown* here; the current desk
        // captured now is the one being left.)
        //
        // The desk is this window's own, installed by the window that built this
        // view-model. A process-wide lookup would find the first window's, so an
        // Open in a second window saved the first window's tabs and lost its own.
        let workspace_layout = self.workspace_layout.borrow().clone();
        if let Some(workspace_layout) = workspace_layout {
            crate::app::capture_workspace_layout(&workspace_layout);
        }
        match switch {
            PendingSwitch::None => {}
            PendingSwitch::NewWork => {
                let form = self.new_work_form_hook.borrow().clone();
                form(ctx);
            }
            PendingSwitch::OpenWork(path) => {
                self.open_in_place(ctx, &path, outgoing_work_id);
            }
        }
    }

    /// Close this window's Work and load the project at `path` in its place.
    /// Returns whether the project opened. `false` either because nothing was
    /// closed (an import is writing `path`) or because the load failed after the
    /// close; both have been said in a toast.
    fn open_in_place(
        &self,
        ctx: &mut EventContext,
        path: &str,
        outgoing_work_id: Option<u64>,
    ) -> bool {
        // Claimed before the load, so an import started meanwhile, here or in
        // another copy, sees it open and backs out. Refused when an import is
        // writing it already, before anything is closed, so the window keeps
        // the project it had.
        let Some(claim) = crate::shell::open_registry::claim_for_load(path) else {
            ctx.show_toast(super::import_in_flight_toast(path));
            return false;
        };
        // Close the SAME window's own outgoing Work before replacing it —
        // see the module doc and `close_outgoing_work`'s own doc. This is
        // the terminal step (no further confirmation follows), so closing
        // here, immediately before `load_work`, never leaves the window
        // showing nothing for longer than this one synchronous call.
        crate::app::close_outgoing_work(&self.app_ctx, outgoing_work_id);
        crate::sync::trusted::before_load(path);
        let loaded = work_management_commands::load_work(
            &self.app_ctx,
            &LoadWorkDto {
                media_root: crate::media_paths::media_root_string(),
                file_name: path.to_string(),
            },
        );
        // Whatever was said to this open was for this open: a load that
        // failed before it judged the folder leaves nothing for the next.
        crate::sync::trusted::after_load(path);
        match loaded {
            Ok(_) => {
                claim.keep();
                true
            }
            Err(e) => {
                // The claim goes with the failed load. The outgoing Work is
                // already closed at this point (see above), so there is no
                // live Work to target any more: this window's own audience
                // is about to become the new (never-opened) one.
                // Origin-window default is correct.
                drop(claim);
                ctx.show_toast(super::open_failure_toast(path, &e));
                false
            }
        }
    }

    /// A save landed, and everything mutated up to `saved_seq` is now on disk. If
    /// that covers what the parked switch was waiting for, perform it.
    ///
    /// Keyed on the **edit sequence**, not on "a save finished" — and not on the
    /// op id either, because the save that finally carries our edits may not be the
    /// op we started: `SaveQueue` coalesces, so if another `save_work` was already
    /// in flight, ours is a *follow-up* op issued when that one lands. The sequence
    /// is what actually answers "are my edits on disk yet?".
    pub fn on_saved(&self, ctx: &mut EventContext, saved_seq: u64) {
        let Some(waiting_for) = self.pending_seq.get() else {
            return;
        };
        if saved_seq < waiting_for {
            return; // an earlier save landed; ours is still coming
        }
        // Text typed while that save was writing is not in it: one more write,
        // parked on the new sequence, before the project is replaced.
        if self.should_resave() {
            let save = self.save_hook.borrow().clone();
            if let Some(covers) = save() {
                self.resaves.set(self.resaves.get() + 1);
                self.pending_seq.set(Some(covers));
                return;
            }
        }
        let outgoing_work_id: Option<u64> = self.pending_work_id.get().into();
        let switch = self.take_pending();
        if switch != PendingSwitch::None {
            self.perform(ctx, switch, outgoing_work_id);
        }
    }

    /// The save the switch was waiting on failed. The project is still open and
    /// still dirty: unpark the switch and ask the writer whether to go on without
    /// saving or stay, instead of a New/Open that silently never happens (and,
    /// with autosave on, never can). Nothing is lost unless the writer says so.
    ///
    /// `error` is `None` when the save never started, so there is no backend message
    /// to quote.
    ///
    /// `true` if a switch *was* parked — the question is then the report, and the
    /// caller must not toast as well.
    pub fn on_save_failed(&self, ctx: &mut EventContext, error: Option<&str>) -> bool {
        if self.pending_seq.get().is_none() {
            return false;
        }
        // Read BEFORE `take_pending()` — it clears `pending_work_id` as part of
        // dropping the parked switch, so the outgoing Work's id must be
        // captured first.
        let outgoing_work_id: Option<u64> = self.pending_work_id.get().into();
        let switch = self.take_pending();
        self.ask_after_failed_save(ctx, switch, outgoing_work_id, error);
        true
    }

    /// Ask whether to go on with `switch` without saving `outgoing_work_id`.
    /// *Continue without saving* hands it to [`Self::after_discard`], the road
    /// Discard takes; anything else keeps the project as it is.
    fn ask_after_failed_save(
        &self,
        ctx: &mut EventContext,
        switch: PendingSwitch,
        outgoing_work_id: Option<u64>,
        error: Option<&str>,
    ) {
        if switch == PendingSwitch::None {
            return;
        }
        let me = self.clone();
        ask_after_failed_save(
            ctx,
            Leaving::Switch,
            work_title(ctx, outgoing_work_id),
            error,
            move |answer, c| {
                if answer == SaveFailedAnswer::LeaveWithoutSaving {
                    me.after_discard(c, switch.clone(), outgoing_work_id);
                }
            },
        );
    }

    /// Abandon any parked switch (the close flow won the race: the project is
    /// leaving this window entirely, so switching it is moot).
    pub fn cancel(&self) {
        self.take_pending();
    }

    fn take_pending(&self) -> PendingSwitch {
        let switch = self.pending.get();
        if switch != PendingSwitch::None {
            self.pending.set(PendingSwitch::None);
        }
        self.pending_seq.set(None);
        self.pending_work_id.set(CapturedWork::none());
        switch
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn test_vm(unsaved: bool, backup_mode: bool, autosave: bool) -> ProjectSwitchViewModel {
        ProjectSwitchViewModel::new(
            Rc::new(AppContext::new()),
            Signal::new(unsaved),
            Signal::new(backup_mode),
            Signal::new(autosave),
        )
    }

    // ── the branch order (pure) ──────────────────────────────────────────────

    #[test]
    fn a_clean_project_switches_with_no_prompt() {
        for backup in [false, true] {
            for autosave in [false, true] {
                assert_eq!(
                    unsaved_decision(false, backup, autosave),
                    UnsavedDecision::Proceed,
                    "nothing to protect (backup={backup}, autosave={autosave})"
                );
            }
        }
    }

    #[test]
    fn a_dirty_project_prompts_when_autosave_is_off() {
        assert_eq!(
            unsaved_decision(true, false, false),
            UnsavedDecision::PromptSaveDiscardCancel
        );
    }

    #[test]
    fn a_dirty_project_saves_first_when_autosave_is_on() {
        assert_eq!(
            unsaved_decision(true, false, true),
            UnsavedDecision::SaveThenProceed
        );
    }

    #[test]
    fn backup_mode_can_only_discard_because_save_is_off_there() {
        // Autosave must not silently "save" a backup window — `save_to_disk` is
        // inert there, so the switch would proceed having written nothing.
        for autosave in [false, true] {
            assert_eq!(
                unsaved_decision(true, true, autosave),
                UnsavedDecision::PromptDiscardOnly,
                "autosave={autosave}"
            );
        }
    }

    // ── the deferral (needs no `EventContext`) ───────────────────────────────

    /// `defer` needs an `EventContext` only for its "the save never started" toast,
    /// and this crate has no `EventContext` harness (see `backup_scheduler_vm.rs`).
    /// This is the ctx-free core it is built on: ask for the save, park the switch
    /// against the edit sequence that save will cover, and the outgoing Work it
    /// will close once it fires.
    fn defer_headless(
        vm: &ProjectSwitchViewModel,
        switch: PendingSwitch,
        outgoing_work_id: Option<u64>,
    ) {
        let save = vm.save_hook.borrow().clone();
        if let Some(covers) = save() {
            vm.pending.set(switch);
            vm.pending_seq.set(Some(covers));
            vm.pending_work_id
                .set(CapturedWork::given(outgoing_work_id));
        }
    }

    #[test]
    fn deferring_saves_and_parks_the_switch_until_the_write_lands() {
        let vm = test_vm(true, false, true);
        let saves = Rc::new(Cell::new(0u32));
        {
            let saves = saves.clone();
            vm.set_save_hook(Rc::new(move || {
                saves.set(saves.get() + 1);
                Some(7)
            }));
        }
        defer_headless(
            &vm,
            PendingSwitch::OpenWork("/tmp/other.skrib".into()),
            Some(42),
        );
        assert_eq!(saves.get(), 1, "the deferral must ask for the disk write");
        assert_eq!(
            vm.pending.get(),
            PendingSwitch::OpenWork("/tmp/other.skrib".into()),
            "the switch must be parked, not performed — the write is still in flight"
        );
        assert_eq!(vm.pending_seq.get(), Some(7));
        assert_eq!(
            vm.pending_work_id.get(),
            Some(42),
            "the outgoing Work to close once the switch fires must be parked too"
        );
    }

    #[test]
    fn a_switch_waits_for_the_save_that_covers_its_edits() {
        // The race this closes: with autosave on, a `save_work` can already be in
        // flight when the guard asks for one, and its snapshot may predate our
        // flush. Releasing the switch when *that* one lands would wipe the store
        // while the last sentence typed was still unwritten. So an earlier save
        // landing (a lower sequence) must not release it.
        let vm = test_vm(true, false, true);
        vm.set_save_hook(Rc::new(|| Some(9))); // our edits are at seq 9
        defer_headless(&vm, PendingSwitch::NewWork, Some(7));

        assert!(
            vm.pending_seq.get().is_some_and(|s| 8 < s),
            "a save covering only seq 8 does not cover our seq-9 edits"
        );
        assert_eq!(
            vm.pending.get(),
            PendingSwitch::NewWork,
            "still parked: the save that landed predates our edits"
        );

        assert!(
            vm.pending_seq.get().is_some_and(|s| 9 >= s),
            "a save covering seq 9 does cover them"
        );
        assert_eq!(vm.take_pending(), PendingSwitch::NewWork);
        assert_eq!(vm.pending.get(), PendingSwitch::None);
        assert!(vm.pending_seq.get().is_none());
        assert_eq!(
            vm.pending_work_id.get(),
            None,
            "take_pending must drop the parked outgoing-Work id too"
        );
    }

    #[test]
    fn a_save_that_never_started_parks_nothing() {
        // A switch waiting on a write that will never happen is a command that
        // silently never happens. Better to report it and stay put.
        let vm = test_vm(true, false, true);
        vm.set_save_hook(Rc::new(|| None)); // the command could not be issued
        defer_headless(&vm, PendingSwitch::NewWork, Some(7));
        assert_eq!(vm.pending.get(), PendingSwitch::None);
        assert!(vm.pending_seq.get().is_none());
        assert_eq!(vm.pending_work_id.get(), None);
    }

    #[test]
    fn cancel_abandons_a_parked_switch() {
        // The close flow wins the race: the project is leaving the window, so the
        // parked switch must not fire behind it.
        let vm = test_vm(true, false, true);
        vm.set_save_hook(Rc::new(|| Some(1)));
        defer_headless(&vm, PendingSwitch::NewWork, Some(7));
        vm.cancel();
        assert_eq!(vm.pending.get(), PendingSwitch::None);
        assert!(vm.pending_seq.get().is_none());
        assert_eq!(vm.pending_work_id.get(), None);
    }

    #[test]
    fn hooks_default_to_harmless_no_ops_and_are_visible_on_earlier_clones() {
        // Un-hooked (the headless shape): deferring must not panic, and parks
        // nothing to wait on.
        let vm = test_vm(true, false, true);
        defer_headless(&vm, PendingSwitch::NewWork, Some(7));
        assert!(vm.pending_seq.get().is_none());

        // The hook cells are shared, so installing from `App::build` reaches the
        // clones handed out earlier (the switcher popover, the import toast).
        let earlier_clone = vm.clone();
        let saves = Rc::new(Cell::new(0u32));
        {
            let saves = saves.clone();
            vm.set_save_hook(Rc::new(move || {
                saves.set(saves.get() + 1);
                None
            }));
        }
        defer_headless(&earlier_clone, PendingSwitch::NewWork, Some(7));
        assert_eq!(saves.get(), 1, "the earlier clone must see the new hook");
    }

    /// A project an import is still writing is not opened in place: the window keeps
    /// the project it has, and the writer is told why. Opened, the window would show
    /// the project the import is replacing, and its next save would write that project
    /// back over the import. Once the import lets go of it, it opens as any other.
    #[test]
    #[cfg(not(feature = "mocks"))]
    fn a_project_an_import_is_writing_is_not_opened_in_place() {
        use crate::shell::open_registry;
        use crate::test_support::{IsolatedOpenRegistry, RealProject, press};
        use frontend::commands::work_commands::get_all_work;

        let _registry = IsolatedOpenRegistry::new();
        let project = RealProject::empty_novel();
        project.save();
        let target = project.path.to_string_lossy().into_owned();
        let vm = ProjectSwitchViewModel::new(
            project.app_ctx.clone(),
            Signal::new(false),
            Signal::new(false),
            Signal::new(true),
        );
        let mut tree = crate::test_support::tree_with_events(&project.app_ctx);
        let open_ids = |app_ctx: &AppContext| -> Vec<u64> {
            get_all_work(app_ctx)
                .expect("get_all_work")
                .into_iter()
                .map(|work| work.id)
                .collect()
        };

        let claim = open_registry::claim_import(&target);
        let (switching, path, work) = (vm.clone(), target.clone(), project.work_id);
        press(&mut tree, move |c| {
            switching.request(c, PendingSwitch::OpenWork(path.clone()), Some(work))
        });
        assert_eq!(
            open_ids(&project.app_ctx),
            vec![project.work_id],
            "the window keeps the project it had"
        );

        drop(claim);
        let (switching, path, work) = (vm.clone(), target.clone(), project.work_id);
        press(&mut tree, move |c| {
            switching.request(c, PendingSwitch::OpenWork(path.clone()), Some(work))
        });
        let now = open_ids(&project.app_ctx);
        assert_eq!(now.len(), 1);
        assert_ne!(now, vec![project.work_id], "then it opens as any other");
    }

    /// The probes are what make a parked switch honest: a change only an
    /// extension knows about still prompts, and a save that landed while typing
    /// went on is followed by another — a few times, never forever.
    #[test]
    fn the_probes_decide_unsaved_and_resave_and_the_resaves_are_bounded() {
        let vm = test_vm(false, false, true);
        assert!(!vm.is_unsaved(), "nothing typed, nothing reported");
        vm.set_unsaved_probe(Rc::new(|| true));
        assert!(vm.is_unsaved(), "an extension's change counts");

        assert!(!vm.should_resave(), "no probe, no extra save");
        vm.set_resave_probe(Rc::new(|| true));
        defer_headless(&vm, PendingSwitch::OpenWork("/x.skrib".into()), Some(7));
        assert_eq!(vm.resaves.get(), 0, "parking resets the count");
        for _ in 0..MAX_RESAVES {
            assert!(vm.should_resave());
            vm.resaves.set(vm.resaves.get() + 1);
        }
        assert!(
            !vm.should_resave(),
            "the switch it asked for happens after a few"
        );
    }

    /// The window that registered [`PERFORM_DISCARDED`], as `App::build` does.
    struct Window {
        vm: ProjectSwitchViewModel,
    }

    impl std::fmt::Debug for Window {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("Window").finish_non_exhaustive()
        }
    }

    impl Widget for Window {
        fn build(&mut self, ctx: &mut BuildContext) -> Vec<WidgetId> {
            let vm = self.vm.clone();
            ctx.register_action_global(
                Action::new(PERFORM_DISCARDED).on_invoke(move |_i, c| vm.perform_discarded(c)),
            );
            Vec::new()
        }

        fn layout_response(
            &self,
            proposal: SizeProposal,
            _ctx: &LayoutContext,
        ) -> teksilo::core::widget::LayoutResponse {
            proposal.resolve(0.0, 0.0).into()
        }
    }

    /// A window on `vm`, laid out, and a counter of the New Work forms it shows.
    fn window_counting_forms(
        vm: &ProjectSwitchViewModel,
    ) -> (teksilo::core::widget_tree::WidgetTree, Rc<Cell<u32>>) {
        let forms = Rc::new(Cell::new(0u32));
        {
            let forms = forms.clone();
            vm.set_new_work_form_hook(Rc::new(move |_c: &mut EventContext| {
                forms.set(forms.get() + 1)
            }));
        }
        let mut tree = teksilo::core::widget_tree::WidgetTree::new();
        tree.add(Window { vm: vm.clone() });
        tree.layout(SizeProposal::exact(400.0, 300.0));
        (tree, forms)
    }

    /// New Work parked on a save (autosave on), and that save failed.
    fn a_parked_switch_whose_save_failed(
        vm: &ProjectSwitchViewModel,
        tree: &mut teksilo::core::widget_tree::WidgetTree,
    ) {
        vm.set_save_hook(Rc::new(|| Some(4)));
        defer_headless(vm, PendingSwitch::NewWork, Some(7));
        let failing = vm.clone();
        crate::test_support::press(tree, move |c| {
            assert!(
                failing.on_save_failed(c, Some("Read-only file system")),
                "a switch was parked, so the failure is reported here"
            );
        });
        assert_eq!(vm.pending.get(), PendingSwitch::None, "no longer parked");
    }

    /// With autosave on, a New Work whose save fails asks instead of staying put,
    /// and "Continue without saving" goes on with it, the way Discard does. Before,
    /// the switch was dropped with a toast, and the next New Work did the same.
    #[test]
    fn a_switch_whose_save_failed_asks_and_can_go_on_without_saving() {
        let vm = test_vm(true, false, true);
        let (mut tree, forms) = window_counting_forms(&vm);
        a_parked_switch_whose_save_failed(&vm, &mut tree);
        let untitled = crate::project::save_failed_question::display_title(None);
        crate::test_support::answer_dialog(
            &mut tree,
            &tr!(save_failed_switch_title(title = untitled)).resolve_now(),
            &tr!(save_failed_switch()).resolve_now(),
        );
        assert_eq!(forms.get(), 1, "the New Work form is shown");
    }

    /// Cancel keeps the project, unswitched.
    #[test]
    fn cancelling_after_a_failed_save_keeps_the_project() {
        let vm = test_vm(true, false, true);
        let (mut tree, forms) = window_counting_forms(&vm);
        a_parked_switch_whose_save_failed(&vm, &mut tree);
        let untitled = crate::project::save_failed_question::display_title(None);
        crate::test_support::answer_dialog(
            &mut tree,
            &tr!(save_failed_switch_title(title = untitled)).resolve_now(),
            &StandardButton::Cancel.default_label().resolve_now(),
        );
        assert_eq!(forms.get(), 0, "nothing was switched");
    }

    /// Discard in the unsaved-changes question opens the New Work form from the
    /// window's own action, never from the question's context.
    ///
    /// On macOS and Windows the question is a dialog window of its own, and the form
    /// presented from its context opened inside that dialog, which closed at once:
    /// Discard put nothing on screen. Handed on through an intent, the form is
    /// presented by the project window, once, and a second intent finds nothing left
    /// to perform.
    #[test]
    fn discard_opens_the_new_work_form_from_the_window_not_from_the_question() {
        let vm = test_vm(true, false, false);
        let forms = Rc::new(Cell::new(0u32));
        {
            let forms = forms.clone();
            vm.set_new_work_form_hook(Rc::new(move |_c: &mut EventContext| {
                forms.set(forms.get() + 1)
            }));
        }
        let mut tree = teksilo::core::widget_tree::WidgetTree::new();
        tree.add(Window { vm: vm.clone() });
        tree.layout(SizeProposal::exact(400.0, 300.0));

        let from_the_question = forms.clone();
        tree.run_with_event_context(&mut teksilo::core::NoopWindowOps, |ctx| {
            vm.after_discard(ctx, PendingSwitch::NewWork, Some(7));
            assert_eq!(
                from_the_question.get(),
                0,
                "the form was presented from the question's own context"
            );
        });
        assert_eq!(
            forms.get(),
            1,
            "the window's action presented the form once"
        );

        tree.run_with_event_context(&mut teksilo::core::NoopWindowOps, |ctx| {
            ctx.send_intent(Intent::new(PERFORM_DISCARDED));
        });
        assert_eq!(forms.get(), 1, "a stray intent performed the switch again");
    }
}
