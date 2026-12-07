// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! "Use the version on disk": the answer to a save stopped because the project
//! changed on disk that gives up this session's version and reopens the project
//! as it is there now.
//!
//! It is the one answer that closes a session without saving it, so it does
//! nothing until this session's text is kept elsewhere:
//!
//! 1. the editors are flushed, and a flush that fails stops everything (the text
//!    is then in an editor only, and no copy of the store would hold it);
//! 2. unless a rescue copy already covers everything typed, one is written, and
//!    the reopen is parked on it, in this window (`parked`): another window's
//!    handler seeing the copy land must not take the answer for its own;
//! 3. when that copy has landed ([`ReopenFromDisk::on_rescue_written`]), the
//!    steps run again from the top, since typing may have gone on meanwhile;
//! 4. the file on disk is checked to be a project this build can read before
//!    anything is closed: a version still arriving from another computer is no
//!    reason to close the one that is whole;
//! 5. the project is replaced in place through `ProjectSwitchViewModel`, and the
//!    notice a project gives on opening (`save::rescue_notice`) says where the
//!    session's own text went.
//!
//! A window that may not replace its project in place (the Work is open in
//! several windows) is told to close the others first: reloading one window of
//! several would leave the rest on a Work that is gone.

use teksilo::prelude::*;
use teksilo::widgets::Toast;

use frontend::work_management::disk_baseline::{self, FolderDecision};

use super::WindowRole;
use crate::app_ids::AppIds;
use crate::editors::EditorsViewModel;
use crate::project::ProjectSwitchViewModel;
use crate::save::{FolderAnswer, SaveStateViewModel, StopReason};
use crate::sessions::WorkRegistry;
use crate::toast_scope::ToastWorkExt;

/// Dedup id (Work-scoped) of what this flow has to say.
const REOPEN_TOAST_ID: &str = "save.reopen_from_disk";

/// What the flow needs of this window. Cheap to clone (handles).
#[derive(Clone)]
pub(crate) struct ReopenFromDisk {
    pub editors: EditorsViewModel,
    pub save_state: SaveStateViewModel,
    pub switch: ProjectSwitchViewModel,
    pub registry: WorkRegistry,
    pub ids: AppIds,
    pub role: WindowRole,
    /// This window asked for the version on disk and waits for the rescue copy.
    /// One cell per window, shared by the banner and the completion handler.
    pub parked: std::rc::Rc<std::cell::Cell<Parked>>,
    /// This window's Save As: one being written is a save running too.
    pub save_as: crate::save::SaveAsViewModel,
    /// What the writer answered about a folder open for reading, kept beside
    /// `parked` while the rescue copy is written. Told to the open only when
    /// the open runs (see [`Self::tell_the_open`]).
    pub answer: std::rc::Rc<std::cell::RefCell<FolderAnswer>>,
}

/// Whether this window waits for a rescue copy before reopening, and who asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Parked {
    #[default]
    No,
    /// The writer chose "Use the version on disk".
    Asked,
    /// The setting did (`sync.catch_up_when_clean`): the reopen is said in a
    /// toast, since nobody asked for it.
    CatchingUp,
}

/// What stands between the answer and the reopen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Nothing: reopen now.
    Reopen,
    /// A rescue copy of what was typed comes first.
    RescueFirst,
    /// The Work is open in other windows.
    OtherWindows,
    /// The editors could not hand over their text.
    FlushFailed,
    /// A save of the project is running: it may yet replace the file on disk.
    SaveRunning,
}

/// Decide the next step. Pure, so the order of the checks is a unit test: other
/// windows first (nothing is even flushed for an answer that cannot be taken),
/// then the flush, then whether the text is kept.
pub(crate) fn next_step(
    may_switch_in_place: bool,
    saving: bool,
    flushed: bool,
    changes_are_safe: bool,
) -> Step {
    if !may_switch_in_place {
        Step::OtherWindows
    } else if saving {
        // "Keep my version" was answered a moment ago and its save has passed
        // its check: reopening now would show a file that save then replaces.
        Step::SaveRunning
    } else if !flushed {
        Step::FlushFailed
    } else if changes_are_safe {
        Step::Reopen
    } else {
        Step::RescueFirst
    }
}

impl ReopenFromDisk {
    /// The banner's answer, and each later step of it, with what the writer
    /// said of a folder open for reading ([`FolderAnswer::Judged`] for any
    /// other project).
    pub fn ask_with(&self, c: &mut EventContext, answer: FolderAnswer) {
        *self.answer.borrow_mut() = answer;
        self.run(c, false);
    }

    /// Tell the open that is about to run what the writer answered, and
    /// nothing an earlier answer left behind.
    ///
    /// Only here, with every other step passed: an answer recorded when the
    /// button was pressed would outlive a reopen that then did not happen
    /// (other windows, a save still running, a rescue copy that failed) and be
    /// taken by the next open of that folder, whoever asked for it.
    fn tell_the_open(path: &std::path::Path, answer: &FolderAnswer) {
        disk_baseline::forget_folder_decision(path);
        match answer {
            FolderAnswer::Judged => {}
            FolderAnswer::AsItIs {
                decision,
                seen,
                mark,
            } => {
                disk_baseline::answer_folder(path, *decision, seen, mark.as_deref());
            }
            FolderAnswer::NeverCheck => {
                disk_baseline::decide_folder(path, FolderDecision::Trust);
            }
        }
    }

    /// The steps. `unasked`: the setting started this, not the writer.
    fn run(&self, c: &mut EventContext, unasked: bool) {
        let Some(held) = self.save_state.held().get() else {
            return;
        };
        if held.reason != StopReason::ChangedOnDisk {
            return;
        }
        let work = self.ids.work_id.get();
        let may_switch = super::may_switch_project_in_place(&self.registry, &self.ids, self.role);
        let saving = self.save_state.saving().get() || self.save_as.is_running();
        // Whether the session held anything unsaved, asked before the copy is
        // taken: a copy of a session with nothing unsaved is kept without being
        // announced as changes that were lost.
        let nothing_unsaved = !self.save_state.is_unsaved();
        // Nothing is flushed for an answer that cannot be taken.
        let flushed = may_switch && !saving && self.editors.flush_all();
        self.parked.set(Parked::No);
        // The answer goes with the step that follows: kept while a rescue copy
        // is written, used by the reopen, dropped by anything else.
        let answer = self.answer.take();
        match next_step(
            may_switch,
            saving,
            flushed,
            self.save_state.changes_are_safe(),
        ) {
            Step::SaveRunning => {
                c.show_toast(
                    Toast::warning(tr!(disk_reopen_save_running()))
                        .scoped_id(REOPEN_TOAST_ID, work)
                        .target_work(work),
                );
            }
            Step::OtherWindows => {
                c.show_toast(
                    Toast::warning(tr!(disk_reopen_other_windows()))
                        .scoped_id(REOPEN_TOAST_ID, work)
                        .target_work(work),
                );
            }
            Step::FlushFailed => {
                c.show_toast(
                    Toast::error(tr!(disk_reopen_flush_failed()))
                        .scoped_id(REOPEN_TOAST_ID, work)
                        .target_work(work),
                );
            }
            Step::RescueFirst => match self.editors.rescue_now() {
                Ok(()) => {
                    *self.answer.borrow_mut() = answer;
                    self.parked.set(if unasked {
                        Parked::CatchingUp
                    } else {
                        Parked::Asked
                    });
                }
                Err(folder) => {
                    c.show_toast(
                        Toast::error(tr!(save_rescue_failed(
                            folder = folder.display().to_string()
                        )))
                        .scoped_id(REOPEN_TOAST_ID, work)
                        .target_work(work),
                    );
                }
            },
            Step::Reopen => {
                // Before anything is closed: what is there must open.
                if let Err(error) = skrib_format::peek_manifest(&held.path) {
                    c.show_toast(
                        Toast::error(tr!(disk_reopen_unopenable(error = format!("{error:#}"))))
                            .scoped_id(REOPEN_TOAST_ID, work)
                            .target_work(work),
                    );
                    return;
                }
                let project = std::path::Path::new(&held.path);
                Self::tell_the_open(project, &answer);
                let opened = self.switch.reopen_from_disk(c, held.path.clone(), work);
                if !opened {
                    // Nothing was opened: nothing is left for another open.
                    disk_baseline::forget_folder_decision(project);
                } else if answer == FolderAnswer::NeverCheck {
                    crate::sync::trusted::trust(project);
                }
                // Only once the project on disk is open: until then the copy of
                // a session that held nothing unsaved may be all that is left
                // of it, and must still be offered. And only the copies this
                // session wrote: one an earlier session left is still to be
                // told of.
                if opened && nothing_unsaved {
                    self.save_state.mark_own_rescues_seen(project);
                }
                if opened && unasked {
                    // To the window, the Work it was about being gone: the
                    // writer's undo history went with it, and they should know
                    // why the page moved.
                    c.show_toast(Toast::info(tr!(sync_caught_up())));
                }
            }
        }
    }

    /// The project changed on disk while nothing here was unsaved, and the
    /// writer asked for that case to be caught up with unasked
    /// (`sync.catch_up_when_clean`): reopen it as it is on disk now.
    ///
    /// It is the banner's own answer, taken for the writer: saving is stopped
    /// first, exactly as if the banner had come up, and the steps of
    /// [`Self::ask_with`] run from there, the rescue copy of this session included.
    /// A session with nothing unsaved still holds the version this computer
    /// last saved, which the file on disk no longer does. So if any step
    /// fails, what is left is the banner, with every answer on it.
    ///
    /// `false` when it cannot even start, and then nothing was touched: the
    /// Work has other windows, a save is running, an editor could not hand over
    /// its text, something turned out unsaved after all (text still in an
    /// editor, a file edited in another application), or what is on disk does
    /// not open yet. The caller then stops saving and lets the banner ask.
    pub fn catch_up(&self, c: &mut EventContext, held: &crate::save::Held) -> bool {
        if held.reason != StopReason::ChangedOnDisk || self.save_state.is_held() {
            return false;
        }
        let may_switch = super::may_switch_project_in_place(&self.registry, &self.ids, self.role);
        if !may_switch || self.save_state.saving().get() || self.save_as.is_running() {
            return false;
        }
        // Text still in an editor is unsaved text, and so is what changed
        // outside the store: both are brought in first, and counted.
        if !self.editors.flush_all() || self.save_state.is_unsaved_on_leaving() {
            return false;
        }
        if skrib_format::peek_manifest(&held.path).is_err() {
            // Still arriving, perhaps. The banner offers to try when it is whole.
            return false;
        }
        if !self.save_state.hold_from_look(held.clone()) {
            return false;
        }
        self.answer.take();
        self.run(c, true);
        true
    }

    /// A rescue copy of this Work landed. If the reopen was waiting on it, go on.
    pub fn on_rescue_written(&self, c: &mut EventContext) {
        match self.parked.replace(Parked::No) {
            Parked::No => {}
            Parked::Asked => self.run(c, false),
            Parked::CatchingUp => self.run(c, true),
        }
    }

    /// A rescue copy of this Work could not be written: a reopen waiting on it
    /// is dropped, since it would close a session whose text is nowhere else.
    pub fn on_rescue_failed(&self) {
        self.parked.set(Parked::No);
        self.answer.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_given_up_before_it_is_kept() {
        // Several windows: refused before anything else is looked at.
        assert_eq!(next_step(false, false, true, true), Step::OtherWindows);
        assert_eq!(next_step(false, true, false, false), Step::OtherWindows);
        // A save that may still replace the file comes before everything else.
        assert_eq!(next_step(true, true, true, true), Step::SaveRunning);
        // Text an editor could not hand over is in no copy.
        assert_eq!(next_step(true, false, false, true), Step::FlushFailed);
        // Unkept text gets its rescue copy first; only kept text is let go.
        assert_eq!(next_step(true, false, true, false), Step::RescueFirst);
        assert_eq!(next_step(true, false, true, true), Step::Reopen);
    }
}
