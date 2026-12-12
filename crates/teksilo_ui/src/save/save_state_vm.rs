// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! `SaveStateViewModel` — the save-tracking state for the open **Work**, shared by
//! every window onto it.
//!
//! ⚠ **Dirty-tracking does not key off entity events.** `frontend::flat_event`'s
//! `is_mutation` answers "is this a per-entity Created/Updated/Removed?", which is
//! *not* the same question as "did the store change?": every `…Management…`
//! use-case event is excluded, and several of those (bulk imports, trash ops,
//! binder-item ops) mutate entities through a `CreateOrphan`-style UoW action that
//! publishes only the one feature-level event and no per-row ones. Driving `dirty`
//! from it would silently miss those batches. The monotonic `dirty_seq` below is
//! the mechanism instead, which is why it exists at all.
//!
//! ## Why this exists
//!
//! A Work can have several windows (Work ▸ New Window), but the save operation is
//! global: one `.skrib` on disk, one [`SaveQueue`] making sure at most one
//! `save_work` runs at a time. So the tracking of it — the monotonic edit sequence
//! (`dirty_seq`), the highest sequence actually written (`saved_seq`), the "a
//! write is in flight" flag (`saving`), and the queue itself — is owned by this
//! one Work-scoped object, created once in `main`, registered as `app_state`, and
//! shared by every window's `App`/`EditorsViewModel` by clone (cheap —
//! `Rc`-backed). A per-window copy of any of this breaks the moment a second
//! window opens onto the same Work: `SaveQueue`'s completion/failure are
//! one-shot-consuming, so only the window whose queue happened to hold the op
//! would see it land — every sibling's `saved_seq` would stall while `dirty_seq`
//! kept climbing off the same shared mutation events.
//!
//! ## Idempotency
//!
//! Sharing the object relocates that one-shot problem rather than solving it: the
//! *same* broadcast event now reaches every window's subscription, and each calls
//! [`SaveStateViewModel::on_save_completed`] / [`SaveStateViewModel::on_save_failed`] on this same shared
//! handle. Both methods cache the outcome keyed by op id and replay it for repeat
//! deliveries, so the real queue transition, `saved_seq` advance and any
//! follow-up save each run **exactly once**, and every window — first or Nth —
//! gets back the identical [`SaveLanded`] / error. `saved_seq` is advanced with
//! `max`, never overwritten, so a stale or out-of-order completion can never move
//! it backwards.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use teksilo::prelude::Signal;

use frontend::AppContext;
use frontend::commands::{long_operation_commands, work_management_commands};
use frontend::common::event::Event;
use frontend::common::long_operation::{OperationStatus, lock_or_recover};
use frontend::work_management::SaveWorkDto;

use crate::app_ids::AppIds;

use super::save_queue::{SaveQueue, SaveRequest};
use crate::shared::long_op::{event_id, parse_payload};

/// A `save_work` of ours landed — what a window needs to release whatever was
/// waiting on it (a deferred close, a parked project switch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveLanded {
    /// Everything mutated up to this edit sequence is now on disk.
    pub saved_seq: u64,
    /// Edits had arrived during that save, so a follow-up was due — and it could
    /// **not** be issued. Nothing further is coming: no further completion, no
    /// failure event (there is no operation to fail). Anything still parked on a
    /// sequence beyond [`Self::saved_seq`] would wait forever, so a caller must
    /// drop it and say so, exactly as it does for an outright failure.
    pub follow_up_failed: bool,
    /// The save wrote **nothing**: the project on disk was not the one this
    /// session last read or wrote, and replacing it would have destroyed whatever
    /// put it there (another computer's version, brought by a sync service).
    /// [`Self::saved_seq`] has not moved, and no follow-up is coming. Anything
    /// parked on this save must be dropped and the writer asked, exactly as for a
    /// failure; the project is now [held](SaveStateViewModel::held).
    pub stopped: Option<StopReason>,
    /// The save completed and what it did cannot be read: why, in the backend's
    /// words. Nothing is known to be on disk, so nothing is credited:
    /// [`Self::saved_seq`] has not moved and no follow-up is coming. Anything parked
    /// on this save is dropped and the writer told, exactly as for a failed save.
    pub unread: Option<Rc<str>>,
}

/// What became of a request to save, as a window makes one
/// (`EditorsViewModel::request_save`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveAsked {
    /// A save is running or queued, and will cover this edit sequence. Whether it
    /// writes is its completion's to say ([`SaveLanded::stopped`]).
    Issued(u64),
    /// This window never saves: it shows a backup. Nothing is coming and nothing
    /// is unsaved because of it.
    Inert,
    /// The save could not be started. No operation exists, so no completion and
    /// no failure event will follow.
    NotStarted,
}

impl SaveAsked {
    /// The edit sequence the save covers, when one was issued.
    pub fn covers(self) -> Option<u64> {
        match self {
            SaveAsked::Issued(covers) => Some(covers),
            SaveAsked::Inert | SaveAsked::NotStarted => None,
        }
    }
}

/// Why a save wrote nothing. The UI's reading of
/// `work_management::disk_baseline`'s outcome codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// The project on disk is not the one this session last read or wrote.
    ChangedOnDisk,
    /// The project is no longer at its path.
    MissingOnDisk,
    /// The project's data is in the cloud, not on this computer.
    NotDownloaded,
    /// The project is there and cannot be read.
    UnreadableOnDisk,
    /// The project is as this session knows it, and its version history cannot be
    /// read: saving would write the project back without it.
    HistoryUnreadable,
}

impl StopReason {
    /// The reason an outcome code names; `None` for `"saved"`, and for a code
    /// this build does not know (which is then not treated as a stop: an unknown
    /// word must not freeze saving for good).
    pub fn from_outcome(outcome: &str) -> Option<Self> {
        use frontend::work_management::disk_baseline as b;
        match outcome {
            b::OUTCOME_CHANGED_ON_DISK => Some(Self::ChangedOnDisk),
            b::OUTCOME_MISSING_ON_DISK => Some(Self::MissingOnDisk),
            b::OUTCOME_NOT_DOWNLOADED => Some(Self::NotDownloaded),
            b::OUTCOME_UNREADABLE_ON_DISK => Some(Self::UnreadableOnDisk),
            b::OUTCOME_HISTORY_UNREADABLE => Some(Self::HistoryUnreadable),
            _ => None,
        }
    }
}

/// A project whose saves are stopped until the writer decides: what the last
/// save found on disk instead of the project it knew.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub reason: StopReason,
    /// Where the project is.
    pub path: String,
    /// The blake3 of the file found there, when one could be read: the one file
    /// a "keep my version" save may write over.
    pub disk_digest: Option<String>,
    /// For a project kept as a folder: how the folder differs from the one this
    /// session knows, or why it is open for reading.
    pub folder: Option<FolderDetail>,
}

/// See `work_management::disk_baseline::FolderDetail`.
pub use frontend::work_management::disk_baseline::FolderDetail;

impl Held {
    /// A stop with nothing known of the file on disk.
    pub fn bare(reason: StopReason, path: impl Into<String>) -> Self {
        Held {
            reason,
            path: path.into(),
            disk_digest: None,
            folder: None,
        }
    }

    /// Why the folder is open for reading, as the JSON of the reasons, when
    /// that is what stops saving: the folder was not whole when it was opened,
    /// and nothing typed since can be saved into it.
    pub fn reading(&self) -> Option<&str> {
        self.folder
            .as_ref()
            .map(|f| f.reading.as_str())
            .filter(|r| !r.is_empty())
    }

    /// Whether the project is kept as a folder, as far as the stop says.
    pub fn is_folder(&self) -> bool {
        self.folder.is_some()
    }

    /// Read a save's result. `None` when it saved.
    pub fn from_result(result: &frontend::work_management::SaveResultDto) -> Option<Self> {
        let reason = StopReason::from_outcome(&result.outcome)?;
        let detail = serde_json::from_str::<serde_json::Value>(&result.detail).ok();
        let disk_digest = detail
            .as_ref()
            .and_then(|v| v.get("disk_digest")?.as_str().map(str::to_string));
        let folder = detail
            .as_ref()
            .and_then(|v| v.get("folder"))
            .and_then(|f| serde_json::from_value::<FolderDetail>(f.clone()).ok());
        Some(Held {
            reason,
            path: result.output_path.clone(),
            disk_digest,
            folder,
        })
    }
}

struct Inner {
    app_ctx: Rc<AppContext>,
    /// The Work this save state is scoped to (`AppIds::work_id`, shared with
    /// every other Tier-2 view-model on the same `WorkSession`) — what
    /// `start_save` stamps onto `SaveWorkDto.work_id`. Not a snapshot: reading
    /// it live means a `WorkSession` can never save the wrong Work, even if
    /// `ids.work_id` were ever reseeded out from under an existing session.
    ids: AppIds,
    /// Monotonic edit sequence: bumped on every mutation (typing, tree edits,
    /// metadata — see `App::mutation_origins`). A save started after a flush at
    /// seq *n* is said to *cover* n.
    dirty_seq: Signal<u64>,
    /// The highest edit sequence actually written to disk. With [`Self::dirty_seq`]
    /// this is the truth behind "unsaved" (`dirty_seq > saved_seq`), read the same
    /// way by every window.
    saved_seq: Signal<u64>,
    /// A `save_work` is in flight (or a follow-up is about to be). Drives every
    /// window's save indicator.
    saving: Signal<bool>,
    /// Saves are stopped: the last one found the project changed on disk and wrote
    /// nothing. `None` again once a save lands, or the project is replaced. Every
    /// window on the Work shows its banner from this.
    held: Signal<Option<Held>>,
    /// The `replace` the next `save_work` carries, set by the writer's answer to
    /// a held project and used once.
    replace_next: RefCell<String>,
    /// The next `save_work` leaves an unreadable version history behind: the
    /// writer's answer to [`StopReason::HistoryUnreadable`], used once.
    without_history_next: Cell<bool>,
    /// The rescue copy being written, if one is: its operation and its path.
    rescue_running: RefCell<Option<(String, std::path::PathBuf)>>,
    /// When the last rescue copy was asked for, and the edit sequence it covers.
    rescue_last: Cell<Option<(Instant, u64)>>,
    /// The edit sequence the last rescue copy **written** covers, and where it is.
    /// What tells an answer that gives up this session's text that the text is
    /// kept somewhere first.
    rescue_safe: RefCell<Option<(u64, std::path::PathBuf)>>,
    /// The folder the last rescue copy could not be written into, until one is
    /// written or the project is no longer held. The banner says so in place of
    /// its reassurance, in every window on the Work.
    rescue_failed: Signal<Option<std::path::PathBuf>>,
    /// The edit sequence the rescue copy being written will cover once it has
    /// landed, when the flush before it handed over every editor's text. `None`
    /// for a copy taken after a flush that failed: it is still worth having, and
    /// it proves nothing about what was typed.
    rescue_covers: Cell<Option<u64>>,
    /// The project whose rescue copies this session wrote, and the highest edit
    /// sequence one of them covers: what a later save must reach before those
    /// copies stop being the only place some text is.
    rescued_for: RefCell<Option<(String, u64)>>,
    /// When this session asked for its first rescue copy: every copy it wrote
    /// was taken since, and no copy of an earlier session was.
    rescued_since: Cell<Option<std::time::SystemTime>>,
    /// The version on disk already set aside to be looked at, by its digest, so
    /// that looking twice, or keeping one's own version afterwards, does not
    /// copy the same file again.
    compared: RefCell<Option<(String, std::path::PathBuf)>>,
    /// The `work_management::external_changes` generation the last completed
    /// save covered.
    ///
    /// The same pair as [`Self::dirty_seq`] and [`Self::saved_seq`], for the
    /// half of a project's state that this side never sees change. An extension
    /// whose own work finishes on a worker thread cannot bump `dirty_seq`,
    /// because a `Signal` is `Rc`-backed and belongs to this thread; it bumps a
    /// counter behind a lock instead, and this is what that counter is compared
    /// against.
    ///
    /// A generation rather than a flag because a change that lands **while a
    /// save is in flight** may or may not be in the bytes that save is writing.
    /// Recording the number the save started from answers that correctly in
    /// both directions; clearing a flag on completion answers it wrongly in one.
    external_saved: Cell<u64>,
    /// The generation the save currently in flight is writing. Promoted into
    /// [`Self::external_saved`] when that save lands, and never read otherwise.
    external_in_flight: Cell<u64>,
    /// The highest generation already folded into [`Self::dirty_seq`] by
    /// [`SaveStateViewModel::poll_external`], so one extension change bumps the
    /// sequence once, not once per pumped frame.
    external_seen: Cell<u64>,
    /// Run before each save is asked for and before a close decides whether anything
    /// is unsaved, to bring into the store what changed outside it: a resource another
    /// application edited (`resources::ResourcesSession`). Each says whether it did.
    outside_changes: RefCell<Vec<Rc<dyn Fn() -> bool>>>,
    /// The save last asked for was preceded by an editor flush that failed —
    /// see [`SaveStateViewModel::request_save_after_flush`].
    flush_failed: Cell<bool>,
    /// One `save_work` at a time, with coalescing — see [`SaveQueue`].
    queue: RefCell<SaveQueue>,
    /// The last `LongOperation::Completed` op id this object has already turned
    /// into a [`SaveLanded`], and what it produced — the idempotency cache
    /// described in the module docs. `SaveQueue::completed` is one-shot
    /// (`take_if`), so replaying this rather than calling it again is what lets
    /// every window's subscriber see the same completion, not just the first.
    last_completed: RefCell<Option<(String, SaveLanded)>>,
    /// The same idea for `LongOperation::Failed` — see [`SaveStateViewModel::on_save_failed`].
    last_failed: RefCell<Option<(String, String)>>,
    /// Which op id has already had its failure *reported to the user*, and
    /// whether that report was the specific kind — see
    /// [`SaveStateViewModel::claim_generic_failure_report`].
    ///
    /// Deliberately separate from [`Self::last_failed`], which every window must
    /// keep seeing (each one has to decide what its own deferred close/switch
    /// does about the failure). This is the narrower question of who *says so*,
    /// and it has exactly one right answer per Work.
    failure_reported: RefCell<Option<(String, bool)>>,
}

/// Work-scoped save-tracking state: `dirty_seq`, `saved_seq`, `saving` and the
/// [`SaveQueue`], in one place. Created once (in `main`) and registered as
/// `app_state`; every window's `App` and `EditorsViewModel` clone it rather than
/// minting their own copies — see the module docs for why a per-window copy of
/// any of this is a bug the moment a second window exists.
///
/// Cheap to clone (`Rc`-backed): every clone shares the same signals and queue.
/// Why what was found on disk could not be set aside before an answer to a
/// stopped save was carried out. Nothing was done in any of these cases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetAsideError {
    /// The platform gives the app no folder to keep it in.
    NoFolder,
    /// Saving is no longer stopped: the notice was answered already.
    NothingHeld,
    /// The version on disk could not be read when the save was stopped.
    DiskUnreadable,
    /// Copying failed, for the reason the system gave.
    Failed(String),
}

impl SetAsideError {
    /// What is said when the version found on disk could not be set aside.
    pub fn said_of_version(&self) -> teksilo::i18n::LocalizedString {
        use teksilo::prelude::tr;
        match self {
            SetAsideError::NoFolder => tr!(disk_changed_no_aside_folder()),
            SetAsideError::NothingHeld => tr!(disk_changed_already_answered()),
            SetAsideError::DiskUnreadable => tr!(disk_changed_disk_unreadable()),
            SetAsideError::Failed(error) => {
                tr!(disk_changed_set_aside_failed(error = error.clone()))
            }
        }
    }

    /// What is said when the unreadable history could not be set aside.
    pub fn said_of_history(&self) -> teksilo::i18n::LocalizedString {
        use teksilo::prelude::tr;
        match self {
            SetAsideError::NoFolder => tr!(disk_history_no_aside_folder()),
            SetAsideError::NothingHeld => tr!(disk_changed_already_answered()),
            // A history is set aside without reading the version on disk.
            SetAsideError::DiskUnreadable => tr!(disk_changed_disk_unreadable()),
            SetAsideError::Failed(error) => {
                tr!(disk_history_set_aside_failed(error = error.clone()))
            }
        }
    }
}

#[derive(Clone)]
pub struct SaveStateViewModel {
    inner: Rc<Inner>,
}

impl SaveStateViewModel {
    pub fn new(app_ctx: Rc<AppContext>, ids: AppIds) -> Self {
        Self {
            inner: Rc::new(Inner {
                app_ctx,
                ids,
                dirty_seq: Signal::new(0),
                saved_seq: Signal::new(0),
                saving: Signal::new(false),
                held: Signal::new(None),
                replace_next: RefCell::new(String::new()),
                without_history_next: Cell::new(false),
                rescue_running: RefCell::new(None),
                rescue_last: Cell::new(None),
                rescue_safe: RefCell::new(None),
                rescue_failed: Signal::new(None),
                rescue_covers: Cell::new(None),
                rescued_for: RefCell::new(None),
                rescued_since: Cell::new(None),
                compared: RefCell::new(None),
                external_saved: Cell::new(0),
                external_in_flight: Cell::new(0),
                external_seen: Cell::new(0),
                outside_changes: RefCell::new(Vec::new()),
                flush_failed: Cell::new(false),
                queue: RefCell::new(SaveQueue::default()),
                last_completed: RefCell::new(None),
                last_failed: RefCell::new(None),
                failure_reported: RefCell::new(None),
            }),
        }
    }

    // ── Signals ──────────────────────────────────────────────────────────────

    /// The monotonic edit sequence. Bump with [`Self::bump_dirty`] on every
    /// mutation; read (with [`Self::saved_seq`]) to derive "unsaved".
    pub fn dirty_seq(&self) -> Signal<u64> {
        self.inner.dirty_seq.clone()
    }

    /// The highest edit sequence actually written to disk.
    pub fn saved_seq(&self) -> Signal<u64> {
        self.inner.saved_seq.clone()
    }

    /// A disk save is in flight.
    pub fn saving(&self) -> Signal<bool> {
        self.inner.saving.clone()
    }

    /// Why saving is stopped, when it is: the last save found the project changed
    /// on disk and wrote nothing. Bind a banner to it; answer it with
    /// [`Self::keep_mine`], [`Self::save_here_again`] or [`Self::clear_held`].
    pub fn held(&self) -> Signal<Option<Held>> {
        self.inner.held.clone()
    }

    /// Whether saving is stopped. A timer asks before saving again: a save that
    /// would only be stopped the same way is not started.
    pub fn is_held(&self) -> bool {
        self.inner.held.get().is_some()
    }

    /// The project is no longer the one the stop was about (it was saved
    /// elsewhere and the window follows the copy), or the writer wants the save
    /// tried again as it is.
    pub fn clear_held(&self) {
        // A Save As has just written everything this session holds.
        self.settle_rescues(u64::MAX);
        self.set_held(None);
    }

    /// [`Self::clear_held`] after a Save As that could not take in everything
    /// the editors hold: the window follows the copy and saving is no longer
    /// stopped, but the rescue copies still hold text the copy does not, and
    /// stay to be announced.
    pub fn clear_held_keeping_rescues(&self) {
        self.set_held(None);
    }

    /// This session's version is saved up to `saved_seq` (into the project, or
    /// as a copy the window now follows). If that reaches everything its rescue
    /// copies hold, they hold nothing that is not saved, and the next open of
    /// the project need not announce them.
    ///
    /// A copy that covers text typed **after** what was saved stays unannounced:
    /// should the session end before another save, it is where that text is.
    /// And nothing is settled for a project closed or reopened while its save
    /// was stopped: there the copy is the only place the session's text is.
    fn settle_rescues(&self, saved_seq: u64) {
        let settled = self
            .inner
            .rescued_for
            .borrow()
            .as_ref()
            .is_some_and(|(_, covers)| saved_seq >= *covers);
        if !settled {
            return;
        }
        if let Some((path, _)) = self.inner.rescued_for.borrow_mut().take() {
            self.mark_own_rescues_seen(std::path::Path::new(&path));
        }
    }

    /// The rescue copies **this session** wrote of the project at `project`
    /// need not be announced at its next open. Those an earlier session left
    /// are not touched: the writer is told of them until they answer.
    pub fn mark_own_rescues_seen(&self, project: &std::path::Path) {
        if let Some(since) = self.inner.rescued_since.get() {
            crate::save::kept_copies::mark_rescues_seen_since(
                project,
                &crate::save::kept_copies::folders(),
                since,
            );
        }
    }

    /// The rescue copy just written for the held project covers `covers`.
    fn note_rescued(&self, covers: u64) {
        let Some(held) = self.inner.held.get() else {
            return;
        };
        let mut rescued = self.inner.rescued_for.borrow_mut();
        let covers = rescued
            .as_ref()
            .filter(|(path, _)| *path == held.path)
            .map_or(covers, |(_, before)| covers.max(*before));
        *rescued = Some((held.path, covers));
    }

    /// A look at the disk, not a save, found the project changed there
    /// (`sync::SyncWatchViewModel`): stop saving now, before the writer types
    /// into a version that is no longer the one on disk, exactly as the next
    /// save would have.
    ///
    /// Nothing happens (`false`) while saving is already stopped, or while a
    /// save is running: that save makes its own check, under the lock the look
    /// could not take, and its answer is the one that counts.
    pub fn hold_from_look(&self, held: Held) -> bool {
        if self.is_held() || self.inner.saving.get() {
            return false;
        }
        self.set_held(Some(held));
        true
    }

    /// A look at the disk found the project there to be the one this session
    /// knows again (a sync service put the file back, a drive came back): what
    /// stopped saving is gone, and the next save would pass its check.
    ///
    /// Nothing happens (`false`) when saving is not stopped, when it is stopped
    /// for the version history (which a look does not read), or when the writer
    /// has already answered and that answer's save is on its way.
    pub fn release_from_look(&self, path: &std::path::Path) -> bool {
        let Some(held) = self.inner.held.get() else {
            return false;
        };
        if std::path::Path::new(&held.path) != path {
            // A look at another place than the one saving is stopped about
            // (the window has since followed a Save As) says nothing of it.
            return false;
        }
        // A folder open for reading stays so until it is opened again: the
        // session read it while it was not whole, and holds that reading.
        if held.reason == StopReason::HistoryUnreadable
            || held.reading().is_some()
            || self.inner.saving.get()
            || !self.inner.replace_next.borrow().is_empty()
            || self.inner.without_history_next.get()
        {
            return false;
        }
        self.set_held(None);
        true
    }

    /// Set only on a real change: every window rebuilds its banner on this.
    fn set_held(&self, held: Option<Held>) {
        if held.is_none() {
            // What was said and asked about the stop goes with it.
            *self.inner.compared.borrow_mut() = None;
            self.set_rescue_failed(None);
        }
        if self.inner.held.get() != held {
            self.inner.held.set(held);
        }
    }

    /// The version found on disk, set aside in `set_aside_dir` so that it can be
    /// opened and read beside this session's. Nothing is decided by it: saving
    /// stays stopped. Asked twice about the same file, it answers with the copy
    /// it already made.
    pub fn disk_version_to_compare(
        &self,
        set_aside_dir: &std::path::Path,
    ) -> Result<std::path::PathBuf, SetAsideError> {
        let Some(held) = self.inner.held.get() else {
            return Err(SetAsideError::NothingHeld);
        };
        let Some(digest) = held.disk_digest.clone() else {
            return Err(SetAsideError::DiskUnreadable);
        };
        if let Some(kept) = self.compared_copy(&digest) {
            return Ok(kept);
        }
        let kept = frontend::work_management::disk_baseline::set_aside(
            std::path::Path::new(&held.path),
            set_aside_dir,
            &digest,
        )
        .map_err(|e| SetAsideError::Failed(format!("{e:#}")))?;
        *self.inner.compared.borrow_mut() = Some((digest, kept.clone()));
        Ok(kept)
    }

    /// The copy [`Self::disk_version_to_compare`] made of the file `digest`
    /// names, if it is still there.
    fn compared_copy(&self, digest: &str) -> Option<std::path::PathBuf> {
        self.inner
            .compared
            .borrow()
            .as_ref()
            .filter(|(d, path)| d == digest && path.is_file())
            .map(|(_, path)| path.clone())
    }

    // ── Giving up this session's version ─────────────────────────────────────

    /// Whether everything typed in this session is kept somewhere: on disk in
    /// the project, or in a rescue copy written since the last change. Only then
    /// may an answer that closes the session without saving go ahead unasked.
    pub fn changes_are_safe(&self) -> bool {
        // What an extension changed from another thread counts as typed: folded
        // into the sequence first, so a copy taken before it does not cover it.
        self.poll_external();
        let kept = self
            .inner
            .rescue_safe
            .borrow()
            .as_ref()
            .is_some_and(|(seq, path)| *seq >= self.inner.dirty_seq.get() && path.is_file());
        // A project that changed on disk no longer holds what this session
        // saved into it: "nothing unsaved" then says only that the session's
        // version was once there. It is kept like typed text before it is let go.
        let replaced_on_disk = self
            .inner
            .held
            .get()
            // A folder open for reading never took a save of this session:
            // there is no version of it to keep but what was typed since.
            .is_some_and(|held| {
                held.reason == StopReason::ChangedOnDisk && held.reading().is_none()
            });
        kept || (!replaced_on_disk && !self.is_unsaved())
    }

    /// The rescue copy that keeps this session's changes, when one does.
    pub fn safe_rescue_copy(&self) -> Option<std::path::PathBuf> {
        self.inner
            .rescue_safe
            .borrow()
            .as_ref()
            .filter(|(seq, path)| *seq >= self.inner.dirty_seq.get() && path.is_file())
            .map(|(_, path)| path.clone())
    }

    /// The folder the last rescue copy could not be written into, while that is
    /// still the latest word on it.
    pub fn rescue_failed(&self) -> Signal<Option<std::path::PathBuf>> {
        self.inner.rescue_failed.clone()
    }

    /// A rescue copy could not be written into `folder` (or not even started).
    pub fn note_rescue_failed(&self, folder: &std::path::Path) {
        self.set_rescue_failed(Some(folder.to_path_buf()));
    }

    fn set_rescue_failed(&self, folder: Option<std::path::PathBuf>) {
        if self.inner.rescue_failed.get() != folder {
            self.inner.rescue_failed.set(folder);
        }
    }

    /// The writer keeps this session's version over the one found on disk.
    ///
    /// The version on disk is first copied, byte for byte, into `set_aside_dir`
    /// (the caller's, outside the project's own folder so a sync service does
    /// not carry it around), and the next save is allowed to replace **that
    /// exact file** and no other: should yet another version arrive in between,
    /// the save is stopped again and the writer asked again.
    ///
    /// Returns where the copy went. The caller then asks for a save as usual
    /// (it owns the editor flush). An error leaves everything as it was.
    ///
    /// Asked again about the same file before the save carrying the answer has
    /// landed (a second click), it answers with the copy it already made: the
    /// version on disk is set aside once.
    pub fn keep_mine(
        &self,
        set_aside_dir: &std::path::Path,
    ) -> Result<std::path::PathBuf, SetAsideError> {
        let Some(held) = self.inner.held.get() else {
            return Err(SetAsideError::NothingHeld);
        };
        let Some(digest) = held.disk_digest.clone() else {
            return Err(SetAsideError::DiskUnreadable);
        };
        // Already set aside, to be looked at or by an earlier answer: that
        // copy is the one kept.
        let kept = match self.compared_copy(&digest) {
            Some(kept) => kept,
            None => frontend::work_management::disk_baseline::set_aside(
                std::path::Path::new(&held.path),
                set_aside_dir,
                &digest,
            )
            .map_err(|e| SetAsideError::Failed(format!("{e:#}")))?,
        };
        *self.inner.compared.borrow_mut() = Some((digest.clone(), kept.clone()));
        // Older versions set aside of this project make room, by their own rule.
        crate::save::kept_copies::prune_set_aside(std::path::Path::new(&held.path), set_aside_dir);
        *self.inner.replace_next.borrow_mut() = digest;
        Ok(kept)
    }

    /// The writer wants the project written back where it has gone missing.
    /// The caller then asks for a save as usual.
    pub fn save_here_again(&self) {
        *self.inner.replace_next.borrow_mut() =
            frontend::work_management::disk_baseline::REPLACE_NOTHING.to_string();
    }

    /// The writer saves without a version history that cannot be read.
    ///
    /// What is unreadable is first copied into `set_aside_dir` as it is (the whole
    /// file of a single-file project, the history folder of a folder project), so
    /// that whatever can still be recovered from it later is not written over. The
    /// next save then starts a new history, and for a single file replaces exactly
    /// the file that was copied.
    ///
    /// Returns where the copy went. The caller then asks for a save as usual. An
    /// error leaves everything as it was.
    pub fn save_without_history(
        &self,
        set_aside_dir: &std::path::Path,
    ) -> Result<std::path::PathBuf, SetAsideError> {
        let Some(held) = self.inner.held.get() else {
            return Err(SetAsideError::NothingHeld);
        };
        let kept = frontend::work_management::disk_baseline::set_history_aside(
            std::path::Path::new(&held.path),
            set_aside_dir,
        )
        .map_err(|e| SetAsideError::Failed(format!("{e:#}")))?;
        if let Some(digest) = kept.replaces {
            *self.inner.replace_next.borrow_mut() = digest;
        }
        self.inner.without_history_next.set(true);
        Ok(kept.path)
    }

    /// Whether the writer has answered a held project and the save carrying that
    /// answer has not started yet.
    fn answer_pending(&self) -> bool {
        !self.inner.replace_next.borrow().is_empty() || self.inner.without_history_next.get()
    }

    // ── Rescue copies ────────────────────────────────────────────────────────
    //
    // While saving is stopped, what the writer types exists only in memory. A
    // rescue copy is the session's own version written whole to a file of its
    // own under the app's data. It reads nothing from the project on disk, which
    // is the thing in doubt: it is a `save_work` to a path where nothing is, so
    // there is no history to carry and no file to compare with.

    /// Whether a rescue copy is due: saving is stopped, something is unsaved, and
    /// either none was taken yet or [`RESCUE_EVERY`] has passed and there is
    /// something new to put in it.
    pub fn rescue_due(&self) -> bool {
        if !self.is_held() || !self.is_unsaved() || self.inner.rescue_running.borrow().is_some() {
            return false;
        }
        rescue_is_due(
            self.inner
                .rescue_last
                .get()
                .map(|(at, seq)| (at.elapsed(), seq)),
            self.inner.dirty_seq.get(),
        )
    }

    /// Whether a rescue copy is being written now.
    pub fn rescue_in_flight(&self) -> bool {
        self.inner.rescue_running.borrow().is_some()
    }

    /// Start writing a rescue copy into `dir`. The caller flushes its editors
    /// first. `false` when it could not even be started (the caller says so).
    ///
    /// `flushed` is whether that flush handed over every editor's text. A copy
    /// taken after one that did not is still written, since most of the session
    /// is better kept than none, and is never counted as keeping what was typed.
    pub fn start_rescue(&self, dir: &std::path::Path, flushed: bool) -> bool {
        if self.rescue_in_flight() {
            // One at a time: its completion is what the caller waits on. What
            // it covers was decided when it started.
            return true;
        }
        let Some(target) = self.rescue_target(dir) else {
            return false;
        };
        match self.issue_rescue(&target) {
            Some(op_id) => {
                *self.inner.rescue_running.borrow_mut() = Some((op_id, target));
                let seq = self.inner.dirty_seq.get();
                self.inner.rescue_last.set(Some((Instant::now(), seq)));
                self.inner.rescue_covers.set(flushed.then_some(seq));
                true
            }
            None => false,
        }
    }

    /// Write a rescue copy into `dir` and wait for it, for a quit nobody can
    /// answer. `true` once it is written.
    ///
    /// One already being written is waited for instead of starting a second.
    pub fn rescue_before_exit(&self, dir: &std::path::Path, budget: Duration) -> bool {
        if let Some(written) = self.finish_rescue(budget) {
            return written;
        }
        let Some(target) = self.rescue_target(dir) else {
            return false;
        };
        let Some(op_id) = self.issue_rescue(&target) else {
            return false;
        };
        let covers = self.inner.dirty_seq.get();
        let written = matches!(
            wait_for_operation(&self.inner.app_ctx, &op_id, Instant::now() + budget),
            Some(OperationStatus::Completed)
        ) && self.rescue_written(&op_id);
        if written {
            *self.inner.rescue_safe.borrow_mut() = Some((covers, target.clone()));
            self.note_rescued(covers);
            self.note_rescue_origin(&target);
            prune_rescues(&target);
        }
        written
    }

    /// Route a `LongOperation::Completed`: `Some(path)` if it was our rescue copy.
    /// Older copies of the same project are then removed, keeping the last few.
    pub fn on_rescue_completed(&self, event: &Event) -> Option<RescueOutcome> {
        let op_id = event_id(event)?;
        let (_, target) = self
            .inner
            .rescue_running
            .borrow_mut()
            .take_if(|(op, _)| *op == op_id)?;
        if !self.rescue_written(&op_id) {
            // Not "taken": the next tick tries again, under another name.
            self.inner.rescue_last.set(None);
            let folder = target.parent().map(|p| p.to_path_buf()).unwrap_or(target);
            self.note_rescue_failed(&folder);
            return Some(RescueOutcome::NotWritten(folder));
        }
        self.rescue_landed(&target);
        Some(RescueOutcome::Written(target))
    }

    /// The rescue copy at `target` is on disk: credit it with what it covers.
    fn rescue_landed(&self, target: &std::path::Path) {
        // It covers what had been typed when it was asked for, if the editors
        // had handed all of it over; otherwise it is kept and proves nothing.
        if let Some(covers) = self.inner.rescue_covers.take() {
            *self.inner.rescue_safe.borrow_mut() = Some((covers, target.to_path_buf()));
            self.note_rescued(covers);
        } else if let Some((_, seq)) = self.inner.rescue_last.get() {
            // Unannounced until a save reaches past it: it may hold text no
            // save has.
            self.note_rescued(seq);
        }
        self.set_rescue_failed(None);
        self.note_rescue_origin(target);
        prune_rescues(target);
    }

    /// Wait for the rescue copy being written, if one is, and say whether it
    /// was written. `None` when none was in flight. For a quit or a close that
    /// must not leave while the copy keeping the session's text is half done.
    pub fn finish_rescue(&self, budget: Duration) -> Option<bool> {
        let (op_id, target) = self.inner.rescue_running.borrow_mut().take()?;
        let written = matches!(
            wait_for_operation(&self.inner.app_ctx, &op_id, Instant::now() + budget),
            Some(OperationStatus::Completed)
        ) && self.rescue_written(&op_id);
        if written {
            self.rescue_landed(&target);
        } else {
            self.inner.rescue_last.set(None);
            self.inner.rescue_covers.set(None);
            let folder = target.parent().map(|p| p.to_path_buf()).unwrap_or(target);
            self.note_rescue_failed(&folder);
        }
        Some(written)
    }

    /// Note beside the rescue copy at `target` which project it is a copy of, so
    /// the Backups list shows it under that project. Best effort: without the note
    /// the copy is still in its folder, where the failure message points.
    fn note_rescue_origin(&self, target: &std::path::Path) {
        if let Some(held) = self.inner.held.get() {
            let _ = frontend::work_management::disk_baseline::write_origin(
                target,
                std::path::Path::new(&held.path),
            );
        }
    }

    /// Route a `LongOperation::Failed`: `Some(folder)` if it was our rescue copy,
    /// which the caller must tell the writer: their changes are then nowhere but
    /// in memory.
    pub fn on_rescue_failed(&self, event: &Event) -> Option<std::path::PathBuf> {
        let op_id = event_id(event)?;
        let (_, target) = self
            .inner
            .rescue_running
            .borrow_mut()
            .take_if(|(op, _)| *op == op_id)?;
        // Not "taken": the next tick tries again.
        self.inner.rescue_last.set(None);
        let folder = target.parent().map(|p| p.to_path_buf()).unwrap_or(target);
        self.note_rescue_failed(&folder);
        Some(folder)
    }

    /// Where the next rescue copy of the held project goes, in `dir`.
    fn rescue_target(&self, dir: &std::path::Path) -> Option<std::path::PathBuf> {
        let held = self.inner.held.get()?;
        let stem = std::path::Path::new(&held.path)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("project")
            .to_string();
        // On the writer's clock, like every time the app shows: the name is read
        // by a person looking for "the copy from this afternoon".
        let stamp =
            crate::shared::stamps::Zone::writer().format(chrono::Utc::now(), "%Y-%m-%d %H%M%S");
        // Two projects called alike, in two folders, must neither share a name
        // here nor prune each other's copies: the name carries a short mark of
        // the project's own path.
        let mark = rescue_owner_mark(&held.path);
        // And never a name already given: two copies asked for within one second
        // (a quit that rescues several windows) would otherwise be one file.
        (0u32..1000)
            .map(|n| {
                let count = if n == 0 {
                    String::new()
                } else {
                    format!(" {n}")
                };
                dir.join(format!("{stem}{RESCUE_MARK}{stamp}){count} {mark}.skrib"))
            })
            .find(|path| {
                !path.exists() && ISSUED_RESCUES.with(|i| i.borrow_mut().insert(path.clone()))
            })
    }

    /// Whether the rescue copy `op_id` wrote is on disk. The backend only ever
    /// creates one: a name that turned out to be taken is a copy not written.
    fn rescue_written(&self, op_id: &str) -> bool {
        work_management_commands::get_save_work_result(&self.inner.app_ctx, op_id)
            .ok()
            .flatten()
            .is_some_and(|r| r.outcome == frontend::work_management::disk_baseline::OUTCOME_SAVED)
    }

    fn issue_rescue(&self, target: &std::path::Path) -> Option<String> {
        let work_id = self.inner.ids.work_id.get()?;
        if self.inner.rescued_since.get().is_none() {
            self.inner
                .rescued_since
                .set(Some(std::time::SystemTime::now()));
        }
        work_management_commands::save_work(
            &self.inner.app_ctx,
            &SaveWorkDto {
                media_root: crate::media_paths::media_root_string(),
                work_id,
                file_name: target.to_string_lossy().into_owned(),
                replace: String::new(),
                without_history: false,
            },
        )
        .ok()
    }

    /// What the completed save `op_id` did: `Ok(None)` when it wrote the project,
    /// `Ok(Some(held))` when it was stopped and wrote nothing, and `Err(why)` when
    /// its result cannot be read. That last is never taken for a save that landed:
    /// nothing says the project was written.
    fn read_save(&self, op_id: &str) -> Result<Option<Held>, String> {
        match work_management_commands::get_save_work_result(&self.inner.app_ctx, op_id) {
            Ok(Some(result)) => Ok(Held::from_result(&result)),
            Ok(None) => Err("the save ended with no result to read".to_string()),
            Err(e) => Err(format!("{e:#}")),
        }
    }

    /// Whether the work holds edits not yet on disk (`dirty_seq > saved_seq`),
    /// read synchronously (no dependence on a derived-signal effect having
    /// fired yet).
    ///
    /// ⚠ **Two questions, not one.** The second is whether an extension has
    /// reported a change from a thread that could not bump `dirty_seq`. Without
    /// it, state that only an extension knows about is invisible here, which
    /// means Close and Quit take the `Proceed` branch and drop it with no
    /// prompt: the exact failure `WorkHandle` exists to prevent, for the one
    /// class of change `WorkHandle` cannot be told about. See
    /// `work_management::external_changes`.
    pub fn is_unsaved(&self) -> bool {
        self.inner.dirty_seq.get() > self.inner.saved_seq.get()
            || self.external_generation() > self.inner.external_saved.get()
    }

    /// This Work's [`frontend::work_management::external_changes`] generation,
    /// `0` before a project is seeded.
    ///
    /// Keyed by the open Work, never by `unique_id`: two copies of one project
    /// open side by side share that, and closing one used to forget the count
    /// the other was being compared with.
    fn external_generation(&self) -> u64 {
        self.inner
            .ids
            .open_work(&self.inner.app_ctx)
            .map(frontend::work_management::external_changes::generation)
            .unwrap_or(0)
    }

    /// Fold an extension's off-thread change into the edit sequence.
    ///
    /// `work_management::external_changes` is a counter behind a lock, bumped
    /// from threads that cannot touch a `Signal`, so nothing reactive can observe
    /// it: the UI polls. The autosave frame tick calls this, and the first poll
    /// after a bump advances [`Self::dirty_seq`] exactly once — from there the
    /// status glyph, the autosave countdown and every guard see the change the
    /// way they see a keystroke. [`Self::is_unsaved`] compares the generation
    /// itself as well, so a guard asked between two frames is not fooled either.
    /// Returns whether it found something new.
    pub fn poll_external(&self) -> bool {
        let generation = self.external_generation();
        if generation <= self.inner.external_seen.get() {
            return false;
        }
        self.inner.external_seen.set(generation);
        self.bump_dirty();
        true
    }

    /// A mutation happened: this window's typing, or a tree/metadata event any
    /// window's backend call raised. Every window bumps the *same* counter, so
    /// it stays in lock-step across all of them regardless of which window's
    /// subscription actually ran it.
    pub fn bump_dirty(&self) {
        self.inner.dirty_seq.set(self.inner.dirty_seq.get() + 1);
    }

    // ── Save orchestration ───────────────────────────────────────────────────

    /// Ask for a disk write, returning the **edit sequence** the resulting save
    /// will cover — everything mutated up to that point is on disk once
    /// [`Self::saved_seq`] reaches it. The caller must flush its editors into
    /// the store *before* calling this (the sequence recorded here is only
    /// meaningful once the store actually holds everything up to it) — see
    /// `EditorsViewModel::request_save`, this type's only caller.
    ///
    /// **At most one `save_work` runs at a time** ([`SaveQueue`]): if one is
    /// already in flight (started by this window or another one sharing this
    /// object) this queues a follow-up instead of starting a second op.
    pub fn request_save(&self) -> Option<u64> {
        self.request_save_after_flush(false)
    }

    /// [`Self::request_save`], told whether the editor flush before it succeeded.
    ///
    /// A flush that failed left text in an editor that the store does not hold,
    /// so the save about to run cannot cover the sequence it would otherwise
    /// claim. Bumping past that sequence *after* the claim is recorded keeps the
    /// project unsaved once the write lands — the glyph, autosave and every guard
    /// keep saying so — instead of the save being credited with words it never
    /// saw. [`Self::last_flush_failed`] lets a deferred close or switch tell this
    /// apart from typing during the save, which they answer with one more write;
    /// a flush that just failed would only fail again.
    pub fn request_save_after_flush(&self, flush_failed: bool) -> Option<u64> {
        self.take_outside_changes();
        let covers = self.inner.dirty_seq.get();
        // Bind the decision first so the `RefMut` from `borrow_mut` ends *before*
        // `start_save` runs. Matching on `queue.borrow_mut().request(...)` keeps
        // that temporary alive for the whole match (including the `StartNow` arm),
        // and `start_save` re-borrows the queue to record `started`/`start_failed`
        // — which panics with "RefCell already borrowed". That path is what a
        // brand-new Work hits on its first save after create.
        let request = self.inner.queue.borrow_mut().request(Instant::now());
        let issued = match request {
            SaveRequest::Queued => Some(covers),
            SaveRequest::StartNow => self.start_save(covers).then_some(covers),
        };
        self.note_flush_outcome(flush_failed, issued.is_some());
        issued
    }

    /// The policy behind [`Self::request_save_after_flush`], on its own so it can
    /// be exercised against a seeded queue: record the outcome, and if the flush
    /// failed and a save was issued, move the sequence past what that save claims.
    fn note_flush_outcome(&self, flush_failed: bool, issued: bool) {
        self.inner.flush_failed.set(flush_failed);
        if flush_failed && issued {
            self.bump_dirty();
        }
    }

    /// Whether something was changed since the save that is running read the
    /// project: that save will not hold it, and a follow-up is only issued when
    /// one is asked for. `false` when no save is running.
    pub fn typed_since_running_save(&self) -> bool {
        self.poll_external();
        let covers = self.inner.queue.borrow().running_covers();
        covers.is_some_and(|covers| {
            self.inner.dirty_seq.get() > covers
                || self.external_generation() > self.inner.external_in_flight.get()
        })
    }

    /// The save that is running, for a test outside this module to wait on.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn running_save_for_tests(&self) -> Option<String> {
        self.inner.queue.borrow().running_op()
    }

    /// Whether the save last asked for was preceded by a failed editor flush.
    pub fn last_flush_failed(&self) -> bool {
        self.inner.flush_failed.get()
    }

    /// Run `hook` before every save this Work asks for, ahead of the store being read,
    /// and before a close or a quit asks [`Self::is_unsaved_on_leaving`]: for state that
    /// changes outside the store and is brought into it on demand. The hook returns
    /// whether it changed the store; a change it makes reaches the save that follows.
    pub fn on_outside_changes(&self, hook: Rc<dyn Fn() -> bool>) {
        self.inner.outside_changes.borrow_mut().push(hook);
    }

    /// Run the [`Self::on_outside_changes`] hooks, and mark the Work dirty now when one
    /// changed the store: the event its change raises is only delivered later, after a
    /// close has already decided. Returns whether one did.
    pub fn take_outside_changes(&self) -> bool {
        // Cloned out first: a hook is free to read this view-model back.
        let hooks: Vec<Rc<dyn Fn() -> bool>> = self.inner.outside_changes.borrow().clone();
        let mut changed = false;
        for hook in hooks {
            changed |= hook();
        }
        if changed {
            self.bump_dirty();
        }
        changed
    }

    /// [`Self::is_unsaved`], asked by a close, a quit or a switch about to leave the
    /// project: what changed outside the store is brought in first, so a file the
    /// writer edited in another application is saved rather than left behind.
    pub fn is_unsaved_on_leaving(&self) -> bool {
        self.take_outside_changes();
        self.is_unsaved()
    }

    /// An extension-safe view onto this Work's save state — see [`WorkHandle`].
    pub fn handle(&self) -> WorkHandle {
        WorkHandle {
            inner: self.clone(),
        }
    }

    /// Issue `save_work` and record it as the running op. `false` if the
    /// command could not be issued at all.
    ///
    /// `work_id` is read from this view-model's own `AppIds` (mirroring
    /// `SaveAsViewModel`) — the same `AppIds` shared by every other Tier-2
    /// view-model on this Work's `WorkSession` — rather than resolved via
    /// `get_all_work(ctx).next()`, which only answers correctly when exactly
    /// one Work is open: the moment a second `Work` is open in-process, "the
    /// first Work `get_all_work` happens to return" is not necessarily the
    /// Work this session (and the window calling `request_save`) is showing.
    fn start_save(&self, covers: u64) -> bool {
        let work_id = self.inner.ids.work_id.get().unwrap_or_default();
        // The writer's answer to a held project, used by this one save.
        let replace = std::mem::take(&mut *self.inner.replace_next.borrow_mut());
        let without_history = self.inner.without_history_next.replace(false);
        match work_management_commands::save_work(
            &self.inner.app_ctx,
            &SaveWorkDto {
                media_root: crate::media_paths::media_root_string(),
                work_id,
                file_name: String::new(),
                replace: replace.clone(),
                without_history,
            },
        ) {
            Ok(op_id) => {
                self.inner
                    .queue
                    .borrow_mut()
                    .started(op_id, covers, Instant::now());
                // What this save is about to write on the extensions' behalf.
                // Read **here**, at the moment the bundle is collected, so a
                // change that lands while it is in flight compares as still
                // outstanding rather than being called written by a completion
                // that predates it.
                self.inner
                    .external_in_flight
                    .set(self.external_generation());
                self.inner.saving.set(true);
                true
            }
            Err(_) => {
                // The answer was not used: it is still the writer's.
                *self.inner.replace_next.borrow_mut() = replace;
                self.inner.without_history_next.set(without_history);
                self.inner.queue.borrow_mut().start_failed();
                self.inner.saving.set(false);
                false
            }
        }
    }

    /// Write this Work to disk **now** and wait until it is written, for a quit
    /// that nobody is there to answer: a termination signal, the session ending.
    /// `true` once a save covering everything the store holds has landed.
    ///
    /// The caller flushes its editors into the store first, exactly as before
    /// [`Self::request_save`].
    ///
    /// Blocks the UI thread, and has to: such a quit closes the window as soon as
    /// its close guard returns, and no later turn will ever deliver the save's
    /// completion event. A save already in flight is waited for first (its
    /// snapshot may predate the flush, and two saves of one project must never
    /// run at once, see [`SaveQueue`]), then one more is issued and waited for.
    ///
    /// `false` when the write failed or did not end within `budget`. The `.skrib`
    /// on disk is then the one the last finished save wrote, never a torn one:
    /// every save replaces the file atomically.
    pub fn save_before_exit(&self, budget: Duration) -> bool {
        let deadline = Instant::now() + budget;
        let in_flight = self.inner.queue.borrow().running_op();
        if let Some(op_id) = in_flight
            && wait_for_operation(&self.inner.app_ctx, &op_id, deadline).is_none()
        {
            return false;
        }
        // Whatever was running has ended, and its completion will never be routed.
        self.inner.queue.borrow_mut().reset();
        let covers = self.inner.dirty_seq.get();
        if !self.start_save(covers) {
            return false;
        }
        let Some(op_id) = self.inner.queue.borrow().running_op() else {
            return false;
        };
        let completed = matches!(
            wait_for_operation(&self.inner.app_ctx, &op_id, deadline),
            Some(OperationStatus::Completed)
        );
        // A save that completed without writing is not a save that landed: the
        // project changed on disk, nobody is there to ask, and nothing is written
        // over it. The caller puts the session's text in safety instead. Nor is
        // one whose result cannot be read: nothing says it wrote the project.
        let read = if completed {
            self.read_save(&op_id)
        } else {
            Err(String::new())
        };
        let landed = matches!(read, Ok(None));
        let stopped = read.ok().flatten();
        if let Some(held) = stopped {
            self.set_held(Some(held));
        }
        if landed {
            self.set_held(None);
            // Credited the way `on_save_completed` credits a landed save, so a
            // second window on this Work, asked after this one, finds nothing
            // left to write.
            let done = self.inner.queue.borrow_mut().completed(&op_id);
            if let Some(done) = done {
                let saved_seq = self.inner.saved_seq.get().max(done.covers);
                self.inner.saved_seq.set(saved_seq);
                self.settle_rescues(saved_seq);
            }
            self.inner.external_saved.set(
                self.inner
                    .external_saved
                    .get()
                    .max(self.inner.external_in_flight.get()),
            );
        } else {
            self.inner.queue.borrow_mut().reset();
        }
        self.inner.saving.set(false);
        landed
    }

    /// Route a `LongOperation::Completed`. `None` if it wasn't **our** save — a
    /// backup's, an import's or a Save As's completion is left to their own
    /// view-models.
    ///
    /// `flush` is called (at most once — see below) only if edits arrived while
    /// the completing op was running and a follow-up save must be started; the
    /// caller supplies "flush my editors into the store" (`EditorsViewModel`
    /// owns that, not this type).
    ///
    /// **Idempotent.** Every window's `App::build` subscribes to the same
    /// broadcast event and calls this on the same shared object, so this exact
    /// method may run once per window for one real completion. The first call
    /// for a given op id does the real work (advances `saved_seq`, issues the
    /// follow-up if one is due) and caches the [`SaveLanded`] it produced; every
    /// later call for that *same* op id replays the cached answer instead of
    /// re-entering [`SaveQueue::completed`] — which is one-shot-consuming and
    /// would otherwise hand every window but the first a `None`, exactly the bug
    /// this type exists to close.
    /// `flush` returns whether every editor could be flushed; a `false` is
    /// accounted exactly as [`Self::request_save_after_flush`] accounts it.
    pub fn on_save_completed(
        &self,
        event: &Event,
        flush: impl FnOnce() -> bool,
    ) -> Option<SaveLanded> {
        let op_id = event_id(event)?;
        if let Some((last_op, landed)) = self.inner.last_completed.borrow().as_ref()
            && *last_op == op_id
        {
            return Some(landed.clone());
        }
        let done = self.inner.queue.borrow_mut().completed(&op_id)?;
        let read = match self.read_save(&op_id) {
            Ok(read) => read,
            Err(why) => {
                // Completed, but what it did cannot be read. Fail closed: nothing
                // is credited and no follow-up is issued, as after a failed save,
                // and whatever waits on this save is told so.
                eprintln!("skribisto: the save {op_id} completed with no result to read: {why}");
                self.inner.saving.set(false);
                let landed = SaveLanded {
                    saved_seq: self.inner.saved_seq.get(),
                    follow_up_failed: false,
                    stopped: None,
                    unread: Some(Rc::from(why)),
                };
                *self.inner.last_completed.borrow_mut() = Some((op_id, landed.clone()));
                return Some(landed);
            }
        };
        if let Some(held) = read {
            // Nothing was written, so nothing is credited. A queued follow-up is
            // dropped with it (`completed` has already cleared the flag): it
            // would be stopped the same way.
            //
            // Unless the writer answered while this save was running ("Keep my
            // version" on the banner an earlier stop put up): the queued save is
            // then the one carrying that answer, and dropping it would throw the
            // answer away after the writer was told it was taken.
            let reason = held.reason;
            self.set_held(Some(held));
            let answered = done.restart && self.answer_pending();
            if answered {
                let flushed = flush();
                let covers = self.inner.dirty_seq.get();
                let started = self.start_save(covers);
                self.note_flush_outcome(!flushed, started);
            } else {
                self.inner.saving.set(false);
            }
            let landed = SaveLanded {
                saved_seq: self.inner.saved_seq.get(),
                follow_up_failed: false,
                stopped: Some(reason),
                unread: None,
            };
            *self.inner.last_completed.borrow_mut() = Some((op_id, landed.clone()));
            return Some(landed);
        }
        self.set_held(None);
        // Everything up to `covers` is now on disk. `max`, never a blind
        // overwrite: a stale or out-of-order event must never move this back.
        let saved_seq = self.inner.saved_seq.get().max(done.covers);
        self.inner.saved_seq.set(saved_seq);
        self.settle_rescues(saved_seq);
        // The extensions' half, on the same terms: `max`, never a blind
        // overwrite, so a stale or out-of-order completion cannot move it back
        // and call an outstanding change written.
        self.inner.external_saved.set(
            self.inner
                .external_saved
                .get()
                .max(self.inner.external_in_flight.get()),
        );
        let mut follow_up_failed = false;
        if done.restart {
            // Edits landed while that op was in flight, and its snapshot
            // predates them. Save again, covering everything typed since —
            // exactly once, regardless of how many windows are about to ask
            // this same question for this same event.
            let flushed = flush();
            let covers = self.inner.dirty_seq.get();
            follow_up_failed = !self.start_save(covers);
            self.note_flush_outcome(!flushed, !follow_up_failed);
        } else {
            self.inner.saving.set(false);
        }
        let landed = SaveLanded {
            saved_seq: self.inner.saved_seq.get(),
            follow_up_failed,
            stopped: None,
            unread: None,
        };
        *self.inner.last_completed.borrow_mut() = Some((op_id, landed.clone()));
        Some(landed)
    }

    /// Route a `LongOperation::Failed`. `Some(error)` if it was our save: the
    /// queue goes idle and any queued follow-up is dropped. The edits are
    /// untouched — still in the store, still dirty — so nothing is lost by not
    /// retrying behind the user's back; the caller reports it.
    ///
    /// Idempotent for the same reason as [`Self::on_save_completed`]: every
    /// window's subscriber calls this for the one broadcast `Failed` event, and
    /// every one of them must be able to report the failure — not just
    /// whichever got there first and drained [`SaveQueue::failed`].
    pub fn on_save_failed(&self, event: &Event) -> Option<String> {
        let op_id = event_id(event)?;
        if let Some((last_op, error)) = self.inner.last_failed.borrow().as_ref()
            && *last_op == op_id
        {
            return Some(error.clone());
        }
        if !self.inner.queue.borrow_mut().failed(&op_id) {
            return None;
        }
        self.inner.saving.set(false);
        let error = parse_payload(event)
            .and_then(|p| p.get("error").and_then(|e| e.as_str()).map(str::to_string))
            .unwrap_or_default();
        *self.inner.last_failed.borrow_mut() = Some((op_id, error.clone()));
        Some(error)
    }

    // ── Who reports a failed save ────────────────────────────────────────────
    //
    // `on_save_failed` answers every window (each decides what its own deferred
    // close/switch does about the failure), but the *toast* is about the Work —
    // and a Work can have several windows (Work ▸ New Window) — so it needs its
    // own arbitration, or N windows would stack N identical toasts.
    //
    // Two kinds, not equal: **specific** (this window's close/switch was
    // dropped — always speaks, it's the more informative half) and **generic**
    // ("couldn't save" — exactly one speaks, only if nobody spoke specific).
    // Both share one Work-scoped dedup id, so a specific report always ends up
    // the visible one regardless of arrival order — replacing a generic one in
    // place, or suppressing one that would follow.

    /// Record that this window is reporting the failure *specifically* — its own
    /// deferred command was dropped. Always report after calling this; the call
    /// only stops a sibling from adding a redundant generic toast afterwards.
    pub fn note_specific_failure_report(&self, event: &Event) {
        let Some(op_id) = event_id(event) else { return };
        *self.inner.failure_reported.borrow_mut() = Some((op_id, true));
    }

    /// May this window raise the plain "couldn't save" toast? `true` for the
    /// first window to ask about a given failure, and never once a sibling has
    /// made a specific report for it.
    ///
    /// `true` for an event carrying no op id at all: with nothing to key on there
    /// is no way to tell a repeat from a first report, and a failed write the
    /// user is never told about is the worse failure.
    pub fn claim_generic_failure_report(&self, event: &Event) -> bool {
        let Some(op_id) = event_id(event) else {
            return true;
        };
        let mut reported = self.inner.failure_reported.borrow_mut();
        if let Some((last_op, _)) = reported.as_ref()
            && *last_op == op_id
        {
            return false;
        }
        *reported = Some((op_id, false));
        true
    }

    /// Mark everything currently in the store as "on disk" — a project just
    /// loaded, was created, or was closed: nothing is pending against *this*
    /// work.
    ///
    /// Also forgets any save still outstanding: it was a save of the
    /// **outgoing** project. Leaving it in the queue would let its completion
    /// fire the queued follow-up against the store that replaced it. The
    /// idempotency caches are cleared too — an op id from the outgoing project
    /// must not be replayed as if it were this one's answer (op ids are
    /// per-operation strings from the long-operation manager, so a collision
    /// with a future op is not realistically possible, but a new project
    /// starts this object's bookkeeping with a clean slate regardless).
    pub fn mark_clean(&self) {
        self.inner.queue.borrow_mut().reset();
        self.inner.saving.set(false);
        self.inner.saved_seq.set(self.inner.dirty_seq.get());
        // The extensions' half starts clean too, baselined on whatever the
        // *incoming* Work's generation already is — the outgoing project's
        // number must not stay behind as the floor the new one is judged by.
        let generation = self.external_generation();
        self.inner.external_saved.set(generation);
        self.inner.external_in_flight.set(generation);
        self.inner.external_seen.set(generation);
        self.inner.flush_failed.set(false);
        self.set_held(None);
        self.inner.replace_next.borrow_mut().clear();
        *self.inner.rescue_running.borrow_mut() = None;
        self.inner.rescue_last.set(None);
        *self.inner.rescue_safe.borrow_mut() = None;
        self.inner.rescue_covers.set(None);
        *self.inner.rescued_for.borrow_mut() = None;
        self.inner.without_history_next.set(false);
        *self.inner.last_completed.borrow_mut() = None;
        *self.inner.last_failed.borrow_mut() = None;
        *self.inner.failure_reported.borrow_mut() = None;
    }
}

/// Extension-safe view onto this Work's save state, reachable from every
/// UI-facing seam slot ([`DockContext`](crate::docks::DockContext),
/// [`ContentTab`](crate::tabs::ContentTab)).
///
/// ## What it closes
///
/// `unsaved` is derived from `dirty_seq > saved_seq` and nothing else, and
/// `dirty_seq` is bumped only by editor typing and a fixed whitelist of
/// entity events (`App::mutation_origins`). An extension's state — which may
/// have no backend entity at all — is invisible to that list *by construction*.
/// So an extension edit left the project reading clean, and Close/Quit/switch
/// took the `Proceed` branch with no save issued: the edit was gone, silently,
/// with the writer never asked. This is the one door that had to exist before
/// any of the others were worth having.
///
/// ## Why it is narrower than [`SaveStateViewModel`]
///
/// No `request_save` (a per-mutation save request would defeat [`SaveQueue`]
/// coalescing), and no `mark_clean`/`on_save_completed`/`on_save_failed` — those
/// own the *one* save queue and the *one* dirty flag for the whole Work, so an
/// extension calling `mark_clean()` would silently declare every other pending
/// edit written, the manuscript's included.
///
/// Cheap to clone; every clone drives the same Work.
#[derive(Clone)]
pub struct WorkHandle {
    inner: SaveStateViewModel,
}

impl WorkHandle {
    /// A handle wired to a save state nothing polls — for the standalone-tab and
    /// test construction sites that have no `WorkSession` behind them. Marking it
    /// changed is a real state change on a real object; it just has no window
    /// reading it.
    pub(crate) fn detached(app_ctx: Rc<AppContext>, ids: AppIds) -> Self {
        SaveStateViewModel::new(app_ctx, ids).handle()
    }

    /// Record a change — **if there was one**.
    ///
    /// Takes the outcome of the mutation rather than being a bare command, so the
    /// caller cannot forget the check. A bare `mark_dirty()` invites the one
    /// failure this seam cannot afford twice: called from a `build()` or a
    /// segment's view closure, it would mark the project dirty on *every frame*,
    /// so the save queue never drains, autosave never stops re-arming, and the
    /// close guard prompts forever. Every mutating method on a well-built
    /// extension store already returns `bool` for exactly this reason; this makes
    /// that the only shape available.
    ///
    /// ```ignore
    /// cx.work.mark_changed(plan.bind(beat_id, Some(uid)));
    /// ```
    pub fn mark_changed(&self, changed: bool) {
        if changed {
            self.inner.bump_dirty();
        }
    }

    /// The Work's monotonic edit sequence — bind a "you have unsaved work"
    /// affordance to it.
    pub fn dirty_seq(&self) -> crate::read_signal::ReadSignal<u64> {
        crate::read_signal::ReadSignal::new(self.inner.dirty_seq())
    }

    /// The highest edit sequence actually written to disk.
    pub fn saved_seq(&self) -> crate::read_signal::ReadSignal<u64> {
        crate::read_signal::ReadSignal::new(self.inner.saved_seq())
    }

    /// Whether this Work holds edits not yet on disk.
    ///
    /// Includes anything reported through `work_management::external_changes`,
    /// which is how an extension says so from a thread that cannot reach this
    /// type at all. See [`SaveStateViewModel::is_unsaved`].
    pub fn is_unsaved(&self) -> bool {
        self.inner.is_unsaved()
    }
}

/// What became of a rescue copy whose operation completed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RescueOutcome {
    /// It is on disk, here.
    Written(std::path::PathBuf),
    /// The operation ended without writing it; the folder it was meant for. The
    /// caller tells the writer, as for a failure.
    NotWritten(std::path::PathBuf),
}

thread_local! {
    /// Every rescue path this process has handed out, so two asked for within the
    /// same second never share one. The view-models live on the UI thread.
    static ISSUED_RESCUES: RefCell<std::collections::HashSet<std::path::PathBuf>> =
        RefCell::new(Default::default());
}

/// Six hex digits naming the project at `path` among others called alike.
fn rescue_owner_mark(path: &str) -> String {
    blake3::hash(path.as_bytes()).to_hex()[..6].to_string()
}

/// How often a rescue copy is taken while saving is stopped and the writer goes
/// on writing.
const RESCUE_EVERY: Duration = Duration::from_secs(5 * 60);
/// How many rescue copies of one project are kept.
const RESCUES_KEPT: usize = 3;
/// What follows the project's name in a rescue copy's file name.
const RESCUE_MARK: &str = " (rescued ";

/// Whether another rescue copy is due, given how long ago the last one was asked
/// for and the edit sequence it covered: at once when there is none, and otherwise
/// only after [`RESCUE_EVERY`] and only for text typed since.
fn rescue_is_due(last: Option<(Duration, u64)>, dirty_seq: u64) -> bool {
    match last {
        None => true,
        Some((ago, seq)) => ago >= RESCUE_EVERY && dirty_seq > seq,
    }
}

/// Remove the older rescue copies of the project `newest` is one of, keeping the
/// last [`RESCUES_KEPT`]. The names carry the time, so their order is the order
/// they were taken in. Best effort: a copy that cannot be removed stays.
fn prune_rescues(newest: &std::path::Path) {
    let (Some(dir), Some(name)) = (newest.parent(), newest.file_name().and_then(|n| n.to_str()))
    else {
        return;
    };
    let Some(prefix) = name
        .find(RESCUE_MARK)
        .map(|i| &name[..i + RESCUE_MARK.len()])
    else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    // The owner's mark is what stands between the last space and the extension.
    let Some(owner) = name
        .strip_suffix(".skrib")
        .and_then(|n| n.rsplit_once(' '))
        .map(|(_, mark)| format!(" {mark}.skrib"))
    else {
        return;
    };
    let mut copies: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with(prefix) && n.ends_with(&owner))
        .collect();
    copies.sort();
    let extra = copies.len().saturating_sub(RESCUES_KEPT);
    for old in &copies[..extra] {
        let _ = crate::save::kept_copies::remove(&dir.join(old));
    }
}

/// Wait for the long operation `op_id` to end, until `deadline`: its final
/// status, or `None` when it is still running at the deadline or no longer known
/// to the manager.
///
/// Waits on the manager's completion signal, taken out of the manager first so
/// its lock is not held for the length of the wait (see `completion_signal`).
fn wait_for_operation(
    app_ctx: &AppContext,
    op_id: &str,
    deadline: Instant,
) -> Option<OperationStatus> {
    let completion = lock_or_recover(&app_ctx.long_operation_manager).completion_signal();
    let patience = deadline.saturating_duration_since(Instant::now());
    if !completion.wait_for(op_id, Some(patience)) {
        return None;
    }
    long_operation_commands::get_operation_status(app_ctx, op_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vm() -> SaveStateViewModel {
        SaveStateViewModel::new(Rc::new(AppContext::new()), AppIds::new())
    }

    /// A save at exit that cannot write says so, credits nothing, and leaves the
    /// queue idle rather than waiting on an operation that already ended.
    #[test]
    fn a_save_at_exit_that_cannot_write_reports_it() {
        let vm = vm();
        vm.bump_dirty();
        assert!(!vm.save_before_exit(Duration::from_secs(10)));
        assert!(
            vm.is_unsaved(),
            "nothing was written, so nothing is credited"
        );
        assert!(!vm.saving().get());
        assert!(vm.inner.queue.borrow().running_op().is_none());
    }

    fn completed_event(op_id: &str) -> Event {
        use frontend::common::event::{LongOperationEvent, Origin};
        Event {
            origin: Origin::LongOperation(LongOperationEvent::Completed),
            ids: Vec::new(),
            data: Some(format!(r#"{{"id":"{op_id}"}}"#)),
        }
    }

    fn failed_event(op_id: &str, error: &str) -> Event {
        use frontend::common::event::{LongOperationEvent, Origin};
        Event {
            origin: Origin::LongOperation(LongOperationEvent::Failed),
            ids: Vec::new(),
            data: Some(format!(r#"{{"id":"{op_id}","error":"{error}"}}"#)),
        }
    }

    /// Seed a "running" save directly through `SaveQueue`'s own (pure,
    /// backend-free) API, bypassing `request_save`/`start_save` — those call
    /// the real `save_work` command, which is irrelevant to what these tests
    /// exercise (the completion/failure routing once an op is already in
    /// flight). Mirrors `save_queue.rs`'s own test idiom.
    /// A long operation that ends with `result`, as a save of ours would.
    struct Ends<T>(T);

    impl<T: serde::Serialize + Clone + Send + Sync + 'static>
        frontend::common::long_operation::LongOperation for Ends<T>
    {
        type Output = T;

        fn execute(
            &self,
            _progress: Box<dyn Fn(frontend::common::long_operation::OperationProgress) + Send>,
            _cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
        ) -> anyhow::Result<T> {
            Ok(self.0.clone())
        }
    }

    /// Run an operation that ends with `result` on the vm's manager, wait for its
    /// end, and record it as our running save covering `covers`: its id.
    fn seed_ending<T: serde::Serialize + Clone + Send + Sync + 'static>(
        vm: &SaveStateViewModel,
        covers: u64,
        result: T,
    ) -> String {
        let manager = &vm.inner.app_ctx.long_operation_manager;
        let op_id = lock_or_recover(manager).start_operation(Ends(result));
        let completion = lock_or_recover(manager).completion_signal();
        assert!(completion.wait_for(&op_id, Some(Duration::from_secs(60))));
        vm.inner.queue.borrow_mut().request(Instant::now());
        vm.inner
            .queue
            .borrow_mut()
            .started(op_id.clone(), covers, Instant::now());
        vm.inner.saving.set(true);
        op_id
    }

    /// A save of ours covering `covers`, which wrote the project: its id. Its
    /// completion is routed by the test.
    fn seed_running(vm: &SaveStateViewModel, covers: u64) -> String {
        seed_ending(
            vm,
            covers,
            frontend::work_management::SaveResultDto {
                outcome: frontend::work_management::disk_baseline::OUTCOME_SAVED.to_string(),
                ..Default::default()
            },
        )
    }

    // ── The regression: N windows sharing one object ────────────────────────

    /// **The actual bug.** Two windows (modelled here as two clones of the same
    /// `SaveStateViewModel` — exactly how `EditorsViewModel` in window A and in
    /// window B would each hold one) both subscribe to the same broadcast
    /// `LongOperation::Completed` event and both call `on_save_completed` for
    /// it. Before the idempotency cache, the first call's `SaveQueue::completed`
    /// (a one-shot `take_if`) drains `running`, so the second call finds nothing
    /// left to take and returns `None` — the second window's `saved_seq` would
    /// then never advance for this write, while its `dirty_seq` (bumped by the
    /// same global mutation events) kept climbing: permanently "unsaved".
    ///
    /// Verified to fail without the fix: with the `last_completed` cache-check
    /// removed from `on_save_completed`, `landed_b` is `None` here.
    #[test]
    fn two_windows_sharing_one_save_state_both_observe_the_same_completion() {
        let vm = vm();
        let window_a = vm.clone();
        let window_b = vm.clone();

        let op_1 = seed_running(&window_a, 1);
        let event = completed_event(&op_1);

        let landed_a = window_a
            .on_save_completed(&event, || true)
            .expect("window A processes the completion");
        let landed_b = window_b.on_save_completed(&event, || true).expect(
            "window B must ALSO see it — a one-shot queue consumption must not \
             starve every subscriber but the first",
        );

        assert_eq!(
            landed_a, landed_b,
            "every window must agree on what a save landed"
        );
        assert_eq!(landed_a.saved_seq, 1);
        assert_eq!(vm.saved_seq().get(), 1, "saved_seq actually advanced once");
    }

    /// The same idempotency guarantee for a *third* delivery (three windows),
    /// and for a follow-up save: the follow-up must be issued exactly once even
    /// though every window's subscriber runs the restart branch.
    #[test]
    fn a_follow_up_save_is_issued_exactly_once_no_matter_how_many_windows_observe_it() {
        let vm = vm();
        vm.bump_dirty(); // seq 1
        let op_1 = seed_running(&vm, 1);
        vm.bump_dirty(); // seq 2, typed while op-1 was in flight
        // A second `request_save` call while op-1 is still running is what actually
        // marks a follow-up as due (`SaveQueue::request` sets `queued`) — mirroring
        // e.g. the autosave timer firing again before op-1 lands. Seeded directly
        // through the queue for the same reason `seed_running` bypasses the real
        // backend.
        vm.inner.queue.borrow_mut().request(Instant::now());

        let event = completed_event(&op_1);
        let flushes = Rc::new(std::cell::Cell::new(0u32));

        for window in [vm.clone(), vm.clone(), vm.clone()] {
            let flushes = flushes.clone();
            let landed = window
                .on_save_completed(&event, move || {
                    flushes.set(flushes.get() + 1);
                    true
                })
                .expect("every window observes the completion");
            assert_eq!(landed.saved_seq, 1, "only op-1's snapshot is on disk yet");
            assert!(!landed.follow_up_failed);
        }

        assert_eq!(
            flushes.get(),
            1,
            "the follow-up's flush must run exactly once, not once per window"
        );
    }

    /// `on_save_failed` gets the same idempotency treatment: every window must
    /// learn of the failure, but the queue transition happens once.
    #[test]
    fn on_save_failed_is_also_idempotent_across_windows() {
        let vm = vm();
        let op_1 = seed_running(&vm, 1);
        let event = failed_event(&op_1, "disk full");

        let window_a = vm.clone();
        let window_b = vm.clone();
        let error_a = window_a
            .on_save_failed(&event)
            .expect("window A sees the failure");
        let error_b = window_b
            .on_save_failed(&event)
            .expect("window B must ALSO see it");

        assert_eq!(error_a, error_b);
        assert_eq!(error_a, "disk full");
        assert!(!vm.saving().get());
    }

    /// A save that completed with a result that cannot be read is not a save that
    /// landed: nothing is credited, no follow-up is issued, and every window is told
    /// its outcome is not known. Before, it was credited as written, and a close
    /// waiting on it went on as if the project were on disk.
    #[test]
    fn a_completed_save_whose_result_cannot_be_read_is_not_credited() {
        let vm = vm();
        vm.bump_dirty();
        let op = seed_ending(&vm, 1, "not a save's result".to_string());
        vm.bump_dirty();
        vm.inner.queue.borrow_mut().request(Instant::now());

        let flushed = Rc::new(Cell::new(false));
        let flag = flushed.clone();
        let landed = vm
            .on_save_completed(&completed_event(&op), move || {
                flag.set(true);
                true
            })
            .expect("our save");
        assert!(landed.unread.is_some(), "{landed:?}");
        assert_eq!(landed.saved_seq, 0);
        assert_eq!(vm.saved_seq().get(), 0, "nothing is credited");
        assert!(vm.is_unsaved());
        assert!(!vm.saving().get());
        assert!(!flushed.get(), "no follow-up is issued");
        assert_eq!(
            vm.clone().on_save_completed(&completed_event(&op), || true),
            Some(landed),
            "every window reads the same"
        );
    }

    /// The same for a save whose end the manager no longer remembers when its
    /// completion is handled: its outcome is not known, so it is not credited.
    #[test]
    fn a_completed_save_whose_end_is_forgotten_is_not_credited() {
        let vm = vm();
        vm.bump_dirty();
        let op = seed_running(&vm, 1);
        let manager = &vm.inner.app_ctx.long_operation_manager;
        lock_or_recover(manager).set_finished_retention(1);
        let other = lock_or_recover(manager).start_operation(Ends(0_u8));
        let completion = lock_or_recover(manager).completion_signal();
        assert!(completion.wait_for(&other, Some(Duration::from_secs(60))));

        let landed = vm
            .on_save_completed(&completed_event(&op), || true)
            .expect("our save");
        let why = landed.unread.expect("its outcome is not known");
        assert!(why.contains("forgotten"), "{why}");
        assert_eq!(vm.saved_seq().get(), 0, "nothing is credited");
        assert!(vm.is_unsaved());
    }

    // ── Monotonicity ─────────────────────────────────────────────────────────

    #[test]
    fn saved_seq_advances_monotonically_and_never_regresses() {
        let vm = vm();
        let op_1 = seed_running(&vm, 5);
        vm.on_save_completed(&completed_event(&op_1), || true)
            .expect("our op");
        assert_eq!(vm.saved_seq().get(), 5);

        // A hypothetically stale/out-of-order completion covering an earlier
        // sequence must never move `saved_seq` backwards — belt and braces
        // alongside the idempotency cache above.
        let op_0 = seed_running(&vm, 2);
        vm.on_save_completed(&completed_event(&op_0), || true)
            .expect("still a real (if stale) completion of a tracked op");
        assert_eq!(vm.saved_seq().get(), 5, "never regresses");
    }

    // ── Nested-borrow regression ────────────────────────────────────────────

    /// **New Work panic.** `request_save` used to match on
    /// `self.inner.queue.borrow_mut().request(...)` directly, so the temporary
    /// `RefMut` lived for the whole match. The `StartNow` arm then called
    /// `start_save`, which re-borrows the same `RefCell` to record the op —
    /// "RefCell already borrowed" on every first save of a brand-new Work.
    ///
    /// Even when `save_work` fails (no real backend in unit tests), the `Err`
    /// path still does `queue.borrow_mut().start_failed()`, so this test
    /// exercises the re-borrow either way: it must not panic.
    #[test]
    fn request_save_does_not_hold_queue_borrow_across_start_save() {
        let vm = vm();
        let _ = vm.request_save();
    }

    // ── Single-window behaviour is unchanged ────────────────────────────────

    #[test]
    fn a_foreign_op_is_ignored() {
        let vm = vm();
        seed_running(&vm, 1);
        assert_eq!(
            vm.on_save_completed(&completed_event("backup-op"), || true),
            None
        );
        assert_eq!(vm.on_save_failed(&failed_event("import-op", "x")), None);
        assert!(
            vm.saving().get(),
            "our save is untouched by someone else's op"
        );
    }

    #[test]
    fn mark_clean_settles_the_dirty_flag_and_forgets_the_outgoing_save() {
        let vm = vm();
        vm.bump_dirty();
        vm.bump_dirty();
        let op_old = seed_running(&vm, 2);

        vm.mark_clean();

        assert!(
            !vm.is_unsaved(),
            "nothing pending against a freshly loaded work"
        );
        assert_eq!(vm.saved_seq().get(), vm.dirty_seq().get());
        assert!(!vm.saving().get());
        // The outgoing project's completion must not resurrect anything.
        assert_eq!(
            vm.on_save_completed(&completed_event(&op_old), || true),
            None
        );
    }

    #[test]
    fn bump_dirty_and_is_unsaved_track_each_other() {
        let vm = vm();
        assert!(!vm.is_unsaved());
        vm.bump_dirty();
        assert!(vm.is_unsaved());
        let op_1 = seed_running(&vm, 1);
        vm.on_save_completed(&completed_event(&op_1), || true);
        assert!(!vm.is_unsaved(), "the save covered the only edit so far");
        vm.bump_dirty();
        assert!(vm.is_unsaved(), "a later edit is unsaved again");
    }

    // ── Who reports a failed save (Work ▸ New Window) ───────────────────────
    //
    // `on_save_failed` answers EVERY window, by design. Since a Work can have
    // several windows, the *toast* needs its own arbitration — see the section
    // comment above `note_specific_failure_report`.

    /// Two windows, one failed write: exactly one plain "couldn't save" toast.
    #[test]
    fn only_the_first_window_may_raise_the_generic_failure_toast() {
        let window_a = vm();
        let window_b = window_a.clone();
        let failure = failed_event("op-1", "disk full");

        assert!(
            window_a.claim_generic_failure_report(&failure),
            "the first window reports"
        );
        assert!(
            !window_b.claim_generic_failure_report(&failure),
            "a sibling window must not stack a second identical toast"
        );
    }

    /// A specific report (this window's close was dropped) suppresses the
    /// generic one that would otherwise follow it.
    #[test]
    fn a_specific_report_suppresses_a_siblings_generic_one() {
        let window_a = vm();
        let window_b = window_a.clone();
        let failure = failed_event("op-1", "disk full");

        window_a.note_specific_failure_report(&failure);
        assert!(
            !window_b.claim_generic_failure_report(&failure),
            "the specific message already told the user everything the generic one would"
        );
    }

    /// …and the reverse order must reach the same place. The generic toast goes
    /// up first, then the window whose close was dropped speaks anyway — both
    /// carry one Work-scoped dedup id, so its text replaces the generic one in
    /// place rather than adding a second toast. What must NOT happen is the
    /// specific report being suppressed: it carries the only information about
    /// the dropped command.
    #[test]
    fn a_generic_report_never_silences_the_specific_one() {
        let window_a = vm();
        let window_b = window_a.clone();
        let failure = failed_event("op-1", "disk full");

        assert!(window_a.claim_generic_failure_report(&failure));
        window_b.note_specific_failure_report(&failure);
        assert!(
            !window_a.claim_generic_failure_report(&failure),
            "and the generic one still cannot come back afterwards"
        );
    }

    /// A *different* failure is a different report — the claim is per op, not a
    /// latch that silences every later failure for the rest of the session.
    #[test]
    fn a_later_failure_is_reported_again() {
        let vm = vm();
        assert!(vm.claim_generic_failure_report(&failed_event("op-1", "disk full")));
        assert!(
            vm.claim_generic_failure_report(&failed_event("op-2", "disk full")),
            "the next failed write must be reported on its own account"
        );
    }

    /// A project switch clears the arbitration with the rest of the idempotency
    /// caches: an op id from the outgoing project must not silence the incoming
    /// one's first failure.
    #[test]
    fn mark_clean_reopens_the_failure_report() {
        let vm = vm();
        let failure = failed_event("op-1", "disk full");
        assert!(vm.claim_generic_failure_report(&failure));
        vm.mark_clean();
        assert!(
            vm.claim_generic_failure_report(&failure),
            "a freshly loaded project starts with nothing reported"
        );
    }

    /// With no op id there is nothing to key on, and a failed write nobody is
    /// told about is worse than one told about twice.
    #[test]
    fn a_failure_with_no_op_id_is_always_reportable() {
        use frontend::common::event::{LongOperationEvent, Origin};
        let vm = vm();
        let anonymous = Event {
            origin: Origin::LongOperation(LongOperationEvent::Failed),
            ids: Vec::new(),
            data: None,
        };
        assert!(vm.claim_generic_failure_report(&anonymous));
        assert!(vm.claim_generic_failure_report(&anonymous));
    }

    // ── WorkHandle ───────────────────────────────────────────────────────────

    /// The handle must feed the *same* counter a manuscript edit does — a second,
    /// parallel "extension unsaved" flag would have to be learned by every
    /// close/quit/switch/Ctrl+S/autosave site, and the one that forgot it would
    /// be the one that loses the data.
    #[test]
    fn a_marked_change_is_indistinguishable_from_a_manuscript_edit() {
        let vm = vm();
        let handle = vm.handle();
        assert!(!vm.is_unsaved());

        handle.mark_changed(true);
        assert!(
            vm.is_unsaved(),
            "the close guard reads this exact predicate"
        );
        assert_eq!(vm.dirty_seq().get(), 1);
        assert_eq!(handle.dirty_seq().get(), 1);

        // …and a real save covers it, exactly as it covers typing.
        vm.mark_clean();
        assert!(!vm.is_unsaved());
        assert!(!handle.is_unsaved());
    }

    /// `mark_changed(false)` is the shape that makes per-frame misuse
    /// unexpressible: a view closure that calls it every build with "nothing
    /// happened" must leave the project exactly as clean as it found it.
    #[test]
    fn marking_no_change_is_inert_however_often_it_runs() {
        let vm = vm();
        let handle = vm.handle();
        for _ in 0..1000 {
            handle.mark_changed(false);
        }
        assert_eq!(vm.dirty_seq().get(), 0);
        assert!(!vm.is_unsaved());
    }

    /// Every clone drives one Work — a handle taken by a dock and one taken by a
    /// tab must not be two different dirty flags.
    #[test]
    fn clones_of_the_handle_share_one_work() {
        let vm = vm();
        let a = vm.handle();
        let b = a.clone();
        let c = vm.handle();
        a.mark_changed(true);
        assert!(b.is_unsaved());
        assert!(c.is_unsaved());
        assert_eq!(b.dirty_seq().get(), 1);
    }

    /// Nothing an extension is handed may be written back: setting `dirty_seq`
    /// backwards would make a Work with unsaved edits report itself clean.
    #[test]
    fn the_published_sequences_are_read_only() {
        let vm = vm();
        let handle = vm.handle();
        handle.mark_changed(true);
        assert!(handle.dirty_seq().signal().try_set(0).is_err());
        assert!(handle.saved_seq().signal().try_set(99).is_err());
        assert!(handle.is_unsaved(), "…and the Work is still dirty");
    }

    // ── The extensions' half, and a flush that failed ────────────────────────

    /// An extension's off-thread change reaches every surface through the one
    /// counter they all read — folded in by the frame tick's poll, exactly once —
    /// and a guard asked before any frame pumps is not fooled in the meantime.
    #[test]
    fn polling_folds_an_extension_change_into_the_edit_sequence_once() {
        use frontend::work_management::external_changes;
        let ctx = Rc::new(AppContext::new());
        let ids = AppIds::new();
        ids.work_id.set(Some(crate::test_support::work_with_uid(
            &ctx,
            "save-state-test-poll",
        )));
        let work = ids.open_work(&ctx).expect("a seeded Work");
        let vm = SaveStateViewModel::new(ctx, ids);
        vm.mark_clean();
        assert!(!vm.poll_external());
        assert!(!vm.is_unsaved());

        external_changes::mark_changed(work);
        assert!(vm.is_unsaved(), "seen before any frame pumps");
        assert!(vm.poll_external(), "the first poll folds it in");
        assert_eq!(vm.dirty_seq().get(), 1);
        assert!(!vm.poll_external(), "…and only the first");
        assert_eq!(vm.dirty_seq().get(), 1);

        vm.mark_clean();
        assert!(
            !vm.is_unsaved(),
            "a clean slate baselines on the current generation"
        );
        assert!(!vm.poll_external());
        external_changes::forget(work);
    }

    /// A save credited with text an editor could not hand over would read as
    /// "saved" while the words sit only in the buffer. The failed flush keeps the
    /// project unsaved past the write, and says which kind of unsaved it is.
    #[test]
    fn a_failed_flush_keeps_the_project_unsaved_after_its_save_lands() {
        let vm = vm();
        vm.bump_dirty(); // seq 1: the edit whose flush is about to fail
        let covers = vm.dirty_seq().get();
        let op_1 = seed_running(&vm, covers);
        vm.note_flush_outcome(true, true);
        assert!(vm.last_flush_failed());
        assert!(
            vm.dirty_seq().get() > covers,
            "the claim stops short of the text that never reached the store"
        );

        vm.on_save_completed(&completed_event(&op_1), || true)
            .expect("our save");
        assert_eq!(vm.saved_seq().get(), covers);
        assert!(
            vm.is_unsaved(),
            "the write landed; the project is still unsaved"
        );

        // The next save whose flush succeeds clears the mark…
        vm.note_flush_outcome(false, true);
        assert!(!vm.last_flush_failed());
        // …and a follow-up save whose flush fails sets it again.
        let op_2 = seed_running(&vm, vm.dirty_seq().get());
        vm.inner.queue.borrow_mut().request(Instant::now());
        vm.on_save_completed(&completed_event(&op_2), || false)
            .expect("our save");
        assert!(vm.last_flush_failed());
    }

    // ── A project that changed on disk under the session ─────────────────────

    #[cfg(not(feature = "mocks"))]
    mod changed_on_disk {
        use super::*;
        use crate::test_support::RealProject;

        fn wait(app_ctx: &AppContext, op_id: &str) {
            let completion = lock_or_recover(&app_ctx.long_operation_manager).completion_signal();
            assert!(
                completion.wait_for(op_id, Some(Duration::from_secs(60))),
                "the operation never finished"
            );
        }

        /// A project saved once, and its save state.
        fn saved_project() -> (RealProject, SaveStateViewModel) {
            let project = RealProject::empty_novel();
            let vm = SaveStateViewModel::new(project.app_ctx.clone(), project.ids.clone());
            vm.bump_dirty();
            assert!(
                vm.save_before_exit(Duration::from_secs(60)),
                "the first save"
            );
            assert!(!vm.is_unsaved());
            (project, vm)
        }

        /// Ask for a save and route its completion, as a window does.
        fn save_and_route(project: &RealProject, vm: &SaveStateViewModel) -> SaveLanded {
            vm.request_save().expect("the save is issued");
            let op_id = vm.inner.queue.borrow().running_op().expect("a save runs");
            wait(&project.app_ctx, &op_id);
            vm.on_save_completed(&completed_event(&op_id), || true)
                .expect("it was our save")
        }

        #[test]
        fn a_stopped_save_is_not_credited_and_holds_the_work() {
            let (project, vm) = saved_project();
            // The other computer's version arrives.
            std::fs::write(&project.path, b"the other computer's version").unwrap();

            vm.bump_dirty();
            let landed = save_and_route(&project, &vm);

            assert_eq!(landed.stopped, Some(StopReason::ChangedOnDisk));
            assert!(vm.is_unsaved(), "nothing was written, nothing is credited");
            assert!(!vm.saving().get());
            let held = vm.held().get().expect("the work is held");
            assert_eq!(held.reason, StopReason::ChangedOnDisk);
            assert_eq!(held.path, project.path.to_string_lossy());
            assert!(held.disk_digest.is_some());
            assert_eq!(
                std::fs::read(&project.path).unwrap(),
                b"the other computer's version",
                "and the other version is untouched"
            );
        }

        /// Every window routes the same completion: each must learn it was
        /// stopped, not only the first.
        #[test]
        fn a_stopped_completion_reads_the_same_for_every_window() {
            let (project, vm) = saved_project();
            std::fs::write(&project.path, b"theirs").unwrap();
            vm.bump_dirty();
            vm.request_save().expect("issued");
            let op_id = vm.inner.queue.borrow().running_op().unwrap();
            wait(&project.app_ctx, &op_id);
            let event = completed_event(&op_id);
            let first = vm.on_save_completed(&event, || true).unwrap();
            let second = vm.clone().on_save_completed(&event, || true).unwrap();
            assert_eq!(first, second);
            assert!(second.stopped.is_some());
        }

        #[test]
        fn keeping_mine_sets_the_other_version_aside_then_saves_over_it() {
            let (project, vm) = saved_project();
            std::fs::write(&project.path, b"theirs").unwrap();
            vm.bump_dirty();
            assert!(save_and_route(&project, &vm).stopped.is_some());

            let aside = tempfile::tempdir().unwrap();
            let kept = vm.keep_mine(aside.path()).expect("set aside");
            assert_eq!(std::fs::read(&kept).unwrap(), b"theirs");

            let landed = save_and_route(&project, &vm);
            assert_eq!(landed.stopped, None);
            assert!(!vm.is_unsaved());
            assert_eq!(vm.held().get(), None, "the banner goes");
            // The project on disk is ours again, and opens.
            project.reopened();
            // And the answer was used once: the next save is an ordinary one.
            assert!(vm.inner.replace_next.borrow().is_empty());
        }

        #[test]
        fn a_project_gone_from_its_path_is_saved_back_only_when_the_writer_says() {
            let (project, vm) = saved_project();
            std::fs::remove_file(&project.path).unwrap();
            vm.bump_dirty();
            assert_eq!(
                save_and_route(&project, &vm).stopped,
                Some(StopReason::MissingOnDisk)
            );
            assert!(!project.path.exists());

            vm.save_here_again();
            assert_eq!(save_and_route(&project, &vm).stopped, None);
            assert!(project.path.exists());
        }

        /// A quit nobody can answer does not write over the other version, and
        /// does not report a save that did not happen.
        #[test]
        fn a_save_at_exit_does_not_replace_the_other_version() {
            let (project, vm) = saved_project();
            std::fs::write(&project.path, b"theirs").unwrap();
            vm.bump_dirty();

            assert!(!vm.save_before_exit(Duration::from_secs(60)));
            assert!(vm.is_unsaved());
            assert!(vm.is_held());
            assert_eq!(std::fs::read(&project.path).unwrap(), b"theirs");

            // The session's version goes into a rescue copy instead, which is a
            // whole project of its own.
            let rescue = tempfile::tempdir().unwrap();
            assert!(vm.rescue_before_exit(rescue.path(), Duration::from_secs(60)));
            let copies: Vec<_> = std::fs::read_dir(rescue.path())
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|e| e == "skrib"))
                .collect();
            assert_eq!(copies.len(), 1, "{copies:?}");
            skrib_format::read_bundle(copies[0].to_str().unwrap()).expect("the rescue copy opens");
            // It names the project it is a copy of, and keeps the session's text.
            assert_eq!(
                crate::save::kept_copies::origin_of(&copies[0]).as_deref(),
                project.path.to_str()
            );
            assert!(vm.changes_are_safe());
            vm.bump_dirty();
            assert!(!vm.changes_are_safe(), "typed since the copy");
            // And the project is still held: the rescue did not become "the
            // project" in the check's eyes.
            assert_eq!(std::fs::read(&project.path).unwrap(), b"theirs");
        }

        #[test]
        fn a_rescue_copy_is_due_once_then_only_for_new_text_after_a_while() {
            let (project, vm) = saved_project();
            assert!(!vm.rescue_due(), "nothing is held");
            std::fs::write(&project.path, b"theirs").unwrap();
            vm.bump_dirty();
            save_and_route(&project, &vm);
            assert!(vm.rescue_due());

            let rescue = tempfile::tempdir().unwrap();
            assert!(vm.start_rescue(rescue.path(), true));
            assert!(!vm.rescue_due(), "one is being written");
            let op_id = vm.inner.rescue_running.borrow().as_ref().unwrap().0.clone();
            wait(&project.app_ctx, &op_id);
            // Its completion is the rescue's, not a save of the project's.
            let event = completed_event(&op_id);
            assert!(vm.on_rescue_completed(&event).is_some());
            assert_eq!(vm.on_save_completed(&event, || true), None);
            assert!(vm.is_held() && vm.is_unsaved());
            assert!(
                !vm.rescue_due(),
                "taken a moment ago, and nothing new since"
            );
        }

        /// Start a rescue copy and route its completion, as a window does.
        fn rescue_and_route(
            project: &RealProject,
            vm: &SaveStateViewModel,
            dir: &std::path::Path,
            flushed: bool,
        ) {
            assert!(vm.start_rescue(dir, flushed));
            let op_id = vm.inner.rescue_running.borrow().as_ref().unwrap().0.clone();
            wait(&project.app_ctx, &op_id);
            assert!(matches!(
                vm.on_rescue_completed(&completed_event(&op_id)),
                Some(RescueOutcome::Written(_))
            ));
        }

        /// A flush that failed left text in an editor: the copy is written, and
        /// is not what lets the session be closed.
        #[test]
        fn a_copy_taken_after_a_failed_flush_keeps_nothing_in_the_check_s_eyes() {
            let (project, vm) = saved_project();
            std::fs::write(&project.path, b"theirs").unwrap();
            vm.bump_dirty();
            assert!(save_and_route(&project, &vm).stopped.is_some());
            let rescue = tempfile::tempdir().unwrap();

            rescue_and_route(&project, &vm, rescue.path(), false);
            assert!(!vm.changes_are_safe(), "an editor still held text");
            assert_eq!(vm.safe_rescue_copy(), None);

            rescue_and_route(&project, &vm, rescue.path(), true);
            assert!(vm.changes_are_safe());
            assert!(vm.safe_rescue_copy().is_some());
        }

        /// Nothing unsaved, and the file replaced: the session's version is no
        /// longer on disk, so it is kept before it is let go.
        #[test]
        fn a_clean_session_whose_file_was_replaced_is_kept_before_it_is_given_up() {
            let (project, vm) = saved_project();
            std::fs::write(&project.path, b"theirs").unwrap();
            // File > Save with nothing to save: stopped all the same.
            vm.request_save_after_flush(false);
            let op_id = vm.inner.queue.borrow().running_op().expect("a save runs");
            wait(&project.app_ctx, &op_id);
            let landed = vm.on_save_completed(&completed_event(&op_id), || true);
            assert_eq!(
                landed.and_then(|l| l.stopped),
                Some(StopReason::ChangedOnDisk)
            );
            assert!(!vm.is_unsaved());
            assert!(
                !vm.changes_are_safe(),
                "this version is now nowhere on disk"
            );

            let rescue = tempfile::tempdir().unwrap();
            rescue_and_route(&project, &vm, rescue.path(), true);
            assert!(vm.changes_are_safe());
        }

        /// The answer "save without the history" is for the project it was given
        /// about, never for the next one this window opens.
        #[test]
        fn an_unused_answer_does_not_follow_the_window_to_another_project() {
            let (_project, vm) = saved_project();
            vm.inner.without_history_next.set(true);
            *vm.inner.replace_next.borrow_mut() = "a digest".to_string();
            vm.mark_clean();
            assert!(!vm.inner.without_history_next.get());
            assert!(vm.inner.replace_next.borrow().is_empty());
            assert!(!vm.answer_pending());
        }

        /// A rescue copy stops being announced only once a save has written
        /// everything it holds.
        #[test]
        fn a_rescue_copy_is_settled_only_by_a_save_that_reaches_it() {
            let (project, vm) = saved_project();
            std::fs::write(&project.path, b"theirs").unwrap();
            vm.bump_dirty();
            assert!(save_and_route(&project, &vm).stopped.is_some());
            let rescue = tempfile::tempdir().unwrap();
            rescue_and_route(&project, &vm, rescue.path(), true);
            let covers = vm.inner.dirty_seq.get();
            assert_eq!(
                vm.inner.rescued_for.borrow().as_ref().map(|(_, c)| *c),
                Some(covers)
            );

            // A save that wrote less than the copy holds settles nothing.
            vm.settle_rescues(covers - 1);
            assert!(vm.inner.rescued_for.borrow().is_some());
            // One that reached it does.
            vm.settle_rescues(covers);
            assert!(vm.inner.rescued_for.borrow().is_none());
        }

        #[test]
        fn another_rescue_copy_waits_for_both_time_and_new_text() {
            let long = RESCUE_EVERY + Duration::from_secs(1);
            let short = Duration::from_secs(10);
            assert!(rescue_is_due(None, 0));
            assert!(!rescue_is_due(Some((short, 5)), 9), "too soon");
            assert!(!rescue_is_due(Some((long, 5)), 5), "nothing new to keep");
            assert!(rescue_is_due(Some((long, 5)), 6));
        }

        /// The writer answers while a save that will be stopped is still running.
        /// The save queued behind it carries the answer and must run.
        #[test]
        fn an_answer_given_while_a_save_runs_is_not_thrown_away() {
            let (project, vm) = saved_project();
            std::fs::write(&project.path, b"theirs").unwrap();
            vm.bump_dirty();
            assert!(save_and_route(&project, &vm).stopped.is_some());

            // Ctrl+S: a save starts and will be stopped like the first.
            vm.request_save().expect("issued");
            let stopped_again = vm.inner.queue.borrow().running_op().unwrap();
            // Before its completion is routed, the writer answers the banner.
            let aside = tempfile::tempdir().unwrap();
            vm.keep_mine(aside.path()).expect("set aside");
            vm.request_save().expect("queued behind the running save");

            wait(&project.app_ctx, &stopped_again);
            let landed = vm
                .on_save_completed(&completed_event(&stopped_again), || true)
                .unwrap();
            assert!(landed.stopped.is_some(), "that save wrote nothing");
            assert!(vm.saving().get(), "and the answer's save is running");

            let answer = vm.inner.queue.borrow().running_op().expect("it runs");
            assert_ne!(answer, stopped_again);
            wait(&project.app_ctx, &answer);
            let landed = vm
                .on_save_completed(&completed_event(&answer), || true)
                .unwrap();
            assert_eq!(landed.stopped, None);
            assert!(!vm.is_held() && !vm.is_unsaved());
            project.reopened();
        }

        /// Two rescue copies asked for within one second, and two projects called
        /// alike in two folders, never share a file.
        #[test]
        fn no_two_rescue_copies_share_a_name() {
            let (project, vm) = saved_project();
            std::fs::write(&project.path, b"theirs").unwrap();
            vm.bump_dirty();
            save_and_route(&project, &vm);
            let dir = tempfile::tempdir().unwrap();

            let first = vm.rescue_target(dir.path()).unwrap();
            let second = vm.rescue_target(dir.path()).unwrap();
            assert_ne!(first, second);

            assert_ne!(
                rescue_owner_mark("/home/tav/a/Novel.skrib"),
                rescue_owner_mark("/home/tav/b/Novel.skrib")
            );
        }

        /// A rescue copy whose name turned out to be taken is not written over the
        /// file that has it, and is not reported as written.
        #[test]
        fn a_rescue_copy_that_could_not_be_written_is_said() {
            let (project, vm) = saved_project();
            std::fs::write(&project.path, b"theirs").unwrap();
            vm.bump_dirty();
            save_and_route(&project, &vm);
            let dir = tempfile::tempdir().unwrap();
            let target = vm.rescue_target(dir.path()).unwrap();
            // Something else takes the name before the copy is written.
            std::fs::write(&target, b"another project's rescue copy").unwrap();

            let op_id = vm.issue_rescue(&target).expect("issued");
            *vm.inner.rescue_running.borrow_mut() = Some((op_id.clone(), target.clone()));
            wait(&project.app_ctx, &op_id);
            assert_eq!(
                vm.on_rescue_completed(&completed_event(&op_id)),
                Some(RescueOutcome::NotWritten(dir.path().to_path_buf()))
            );
            assert_eq!(
                std::fs::read(&target).unwrap(),
                b"another project's rescue copy"
            );
        }

        #[test]
        fn only_the_last_few_rescue_copies_are_kept() {
            let dir = tempfile::tempdir().unwrap();
            let name = |n: u32| format!("Novel{RESCUE_MARK}2026-12-07 10000{n}) a1b2c3.skrib");
            for n in 0..5 {
                std::fs::write(dir.path().join(name(n)), b"x").unwrap();
            }
            // Another project's copies are not this one's to remove: one called
            // otherwise, and one called alike that lives in another folder.
            let others = [
                "Other (rescued 2020-01-01 000000) a1b2c3.skrib".to_string(),
                format!("Novel{RESCUE_MARK}2020-01-01 000000) ffffff.skrib"),
            ];
            for other in &others {
                std::fs::write(dir.path().join(other), b"x").unwrap();
            }
            prune_rescues(&dir.path().join(name(4)));
            let mut left: Vec<String> = std::fs::read_dir(dir.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            left.sort();
            let mut expected = vec![name(2), name(3), name(4)];
            expected.extend(others);
            expected.sort();
            assert_eq!(left, expected);
        }
    }
}
