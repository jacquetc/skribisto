// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! A copy of the project for another device, and bringing one back:
//! *Work ▸ Save a copy for another device…* and *Work ▸ Bring in a copy…*.
//!
//! A writer carries their project to another computer as a file, works there,
//! and brings the file back. What this module adds to copying a file by hand is
//! the question asked before anything is opened or replaced: how do the two
//! stand? The answer comes from the record each file keeps of the states it
//! went through (`skrib_format::lineage`), never from two dates.
//!
//! [`CopiesViewModel`] is one per window, bound to that window's project. It
//! drives the three long operations of `copy_management` and words what they
//! answer:
//!
//! - **the copy** is written from the window as it is, text still in an editor
//!   included, and the project stays where it is;
//! - **the comparison** is of two files, so it is asked only when nothing here
//!   is unsaved, and its answer is a message box whose buttons depend on the
//!   relation ([`answer`]);
//! - **the replacement** is offered for one relation only, the copy being a
//!   later state of the project. The file replaced is first kept with the
//!   versions set aside, and the window then reopens the project from disk.
//!
//! - **bringing two together** is offered when both changed, or when nothing
//!   on record says which is newer. The two files are read into a plan the
//!   writer reviews (`merge`, `merge_view`): what merged by itself, what is
//!   taken from the copy, and one question wherever both changed the same
//!   thing. Nothing is written before they agree; both files are then kept
//!   with the versions set aside, the project's file is replaced by the merged
//!   one, and the window reopens it (`merge_flow`).
//!
//! A project kept as a folder is replaced, or merged into, as a whole: the
//! folder in place is swapped for the new one and kept with the versions set
//! aside. One that is not whole on this computer is refused when the files are
//! read, with the reason.
//!
//! The notices about another version (the project changed on disk, a sync
//! service kept a second version beside it) start the same comparison through
//! [`CopiesViewModel::bring_together_once_saved`]: everything that would refuse
//! it is asked before anything is done, and the two files are compared only
//! once this window's state is in the project's file.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use teksilo::i18n::localized;
use teksilo::prelude::*;
use teksilo::widgets::message_box::EventContextMessageBoxExt;
use teksilo::widgets::{MessageBox, MessageBoxButton, MessageBoxButtons, StandardButton, Toast};

use frontend::AppContext;
use frontend::commands::copy_management_commands as commands;
use frontend::common::event::Event;
use frontend::copy_management::{
    COPY_NO_FOLDER_TAG, COPY_NOT_SAVED_TAG, COPY_NOT_WRITTEN_TAG, COPY_ONTO_FOLDER_TAG,
    COPY_ONTO_PROJECT_TAG, COPY_SOURCE_NOT_SAVED_TAG, COPY_TARGET_CHANGED_TAG, CompareCopiesDto,
    CopyComparisonDto, CopyMergeOutcome, CopyRelation, ReplaceWithCopyDto, ReplaceWithCopyOutcome,
    WriteSharedCopyDto,
};

use crate::app::WindowRole;
use crate::app_ids::AppIds;
use crate::project::ProjectSwitchViewModel;
use crate::save::{SaveAsViewModel, SaveStateViewModel};
use crate::sessions::WorkRegistry;
use crate::shared::long_op::{TrackedOp, event_id, parse_payload};
use crate::shared::progress_toast::ProgressToast;
use crate::toast_scope::ToastWorkExt;

pub(crate) mod merge;
mod merge_flow;
mod merge_view;
pub mod open_offer;

/// Dedup id (Work-scoped) of the toast that follows one of these operations.
const COPIES_TOAST_ID: &str = "copies.work";

/// What a running operation needs when it ends, pinned when it started.
enum Pending {
    Share {
        tracked: TrackedOp,
    },
    Compare {
        tracked: TrackedOp,
        mine: String,
        other: String,
        /// The "Comparing…" notice, taken away when the answer is shown.
        shown: ProgressToast,
    },
    Replace {
        tracked: TrackedOp,
        target: String,
        /// The copy put in its place.
        other: String,
        aside: std::path::PathBuf,
    },
    /// Reading what bringing the two together would do.
    Analyze {
        tracked: TrackedOp,
        mine: String,
        other: String,
        /// The "Reading…" notice, taken away when the review opens.
        shown: ProgressToast,
    },
    /// Reading one text of a review, for the writer who opened it.
    Texts {
        tracked: TrackedOp,
        session: merge_flow::ReviewSession,
        row_key: String,
        /// The answer the result was asked for.
        choice: Option<merge::Answer>,
    },
    /// Bringing the two together, with the answers of `session`.
    Merge {
        tracked: TrackedOp,
        target: String,
        other: String,
        aside: std::path::PathBuf,
        session: merge_flow::ReviewSession,
    },
}

impl Pending {
    fn tracked(&self) -> &TrackedOp {
        match self {
            Pending::Share { tracked }
            | Pending::Compare { tracked, .. }
            | Pending::Replace { tracked, .. }
            | Pending::Analyze { tracked, .. }
            | Pending::Texts { tracked, .. }
            | Pending::Merge { tracked, .. } => tracked,
        }
    }
}

/// What stands between "Replace my project" and the replacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReplaceStep {
    Go,
    /// The Work is open in other windows: reopening one of several would leave
    /// the rest on a Work that is gone.
    OtherWindows,
    /// A save of the project is running: it may yet replace the file compared.
    SaveRunning,
    /// The editors could not hand over their text.
    FlushFailed,
    /// Something here is not in the file that was compared.
    Unsaved,
}

/// Decide the step. Pure, so the order of the checks is a unit test: other
/// windows first (nothing is flushed for an answer that cannot be taken), then
/// a running save, then the flush, then whether anything is unsaved.
pub(crate) fn replace_step(
    may_switch_in_place: bool,
    saving: bool,
    flushed: bool,
    unsaved: bool,
) -> ReplaceStep {
    if !may_switch_in_place {
        ReplaceStep::OtherWindows
    } else if saving {
        ReplaceStep::SaveRunning
    } else if !flushed {
        ReplaceStep::FlushFailed
    } else if unsaved {
        ReplaceStep::Unsaved
    } else {
        ReplaceStep::Go
    }
}

/// What the writer can choose in answer to a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    /// Put the copy in place of the project.
    Replace,
    /// Bring the copy and the project together, after a review.
    Merge,
    /// Open the copy in a window of its own, as the file it is.
    OpenCopy,
    /// Nothing.
    Close,
}

/// Which message a comparison is answered with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wording {
    Identical,
    OtherNewer,
    MineNewer,
    BothChanged,
    NoCommonState,
    Different,
    Unreadable,
    NeedsNewerVersion,
}

/// What a comparison is answered with, and what is offered. Pure.
///
/// Replacing is offered for one relation only: the copy holds everything the
/// project does. In every other case replacing would lose something, or bring
/// nothing, so it is not on offer at all.
///
/// Bringing the two together is offered when both changed, and when nothing on
/// record says how they stand. A project kept as a folder is offered the same:
/// it is replaced as a whole, and one that is not whole on this computer is
/// refused when the files are read, with the reason.
///
/// When nothing on record says how they stand, opening the copy, which keeps
/// the two as they are, comes first, and bringing them together second: with
/// nothing to measure them against, every difference may be a question, and
/// the writer is told so before choosing.
pub(crate) fn answer(relation: &CopyRelation) -> (Wording, Vec<Choice>) {
    match relation {
        CopyRelation::Identical => (Wording::Identical, vec![Choice::Close]),
        CopyRelation::OtherIsNewer => (
            Wording::OtherNewer,
            vec![Choice::Replace, Choice::OpenCopy, Choice::Close],
        ),
        CopyRelation::MineIsNewer => (Wording::MineNewer, vec![Choice::OpenCopy, Choice::Close]),
        CopyRelation::BothChanged => (
            Wording::BothChanged,
            vec![Choice::Merge, Choice::OpenCopy, Choice::Close],
        ),
        CopyRelation::NoCommonState => (
            Wording::NoCommonState,
            vec![Choice::OpenCopy, Choice::Merge, Choice::Close],
        ),
        CopyRelation::DifferentProject => {
            (Wording::Different, vec![Choice::OpenCopy, Choice::Close])
        }
        CopyRelation::OtherUnreadable => (Wording::Unreadable, vec![Choice::Close]),
        CopyRelation::OtherNeedsNewerVersion => (Wording::NeedsNewerVersion, vec![Choice::Close]),
    }
}

/// A file's name, as the writer knows it.
fn file_name(path: &str) -> String {
    let p = Path::new(path);
    // A project kept as a folder is named by its folder.
    let named = if p.file_name().and_then(|n| n.to_str()) == Some("project.skrib") {
        p.parent().unwrap_or(p)
    } else {
        p
    };
    named
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

/// A moment a file gave, in the writer's own time; a dash when it gave none.
fn moment(rfc3339: &str) -> String {
    crate::shared::stamps::iso_stamp_from_rfc3339(rfc3339).unwrap_or_else(|| "–".to_string())
}

/// The path that follows `tag` in `error`, when `error` is that refusal: the tag opening
/// the text, then the path as a JSON string (`frontend::common::refusal_tags`).
fn tagged(error: &str, tag: &str) -> Option<String> {
    frontend::common::refusal_tags::path_after(error, tag)
}

/// Whether `error` is the refusal told by `tag`, followed by a path or by nothing.
fn says(error: &str, tag: &str) -> bool {
    frontend::common::refusal_tags::opens(error, tag)
}

/// What is said when the window asked for something that cannot be acted on as it was
/// asked (no place given, answers that do not pair up, an answer that is not one): the
/// writer did nothing wrong, and no tag is shown to them. `now`: see [`CopyNow`].
pub(crate) fn request_refused(error: &str, now: CopyNow) -> Option<LocalizedString> {
    use frontend::copy_management::copies::{
        NO_PLACE_TAG, NOT_AN_ANSWER_TAG, UNPAIRED_ANSWERS_TAG,
    };
    [NO_PLACE_TAG, UNPAIRED_ANSWERS_TAG, NOT_AN_ANSWER_TAG]
        .iter()
        .any(|tag| says(error, tag))
        .then(|| match now {
            CopyNow::Here => tr!(copies_request_refused()),
            CopyNow::Gone => tr!(copies_request_refused_gone()),
        })
}

/// What is said when an operation of the copies failed in a way a writer can act
/// on, said by its tag (`frontend::copy_management::copies`): the project's own
/// file does not read, its version could not be kept before anything was
/// replaced, the new project could not be written with nothing changed, this
/// computer's working folder could not be written, or it was cancelled after an
/// earlier interrupted replacement had been put right.
pub(crate) fn failure_said(error: &str) -> Option<LocalizedString> {
    use frontend::copy_management::copies::{
        CANCELLED_AFTER_RECOVERY_TAG, NOT_WRITTEN_TAG, PROJECT_UNREADABLE_TAG, SCRATCH_FAILED_TAG,
        SET_ASIDE_FAILED_TAG,
    };
    if let Some(path) = tagged(
        error,
        frontend::copy_management::copies::CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG,
    ) {
        return Some(tr!(copies_cancelled_after_recovery_kept_at(path = path)));
    }
    if let Some(path) = tagged(error, CANCELLED_AFTER_RECOVERY_TAG) {
        return Some(tr!(copies_cancelled_after_recovery(path = path)));
    }
    if let Some(path) = tagged(error, PROJECT_UNREADABLE_TAG) {
        return Some(tr!(copies_project_unreadable(path = path)));
    }
    if let Some(path) = tagged(error, SET_ASIDE_FAILED_TAG) {
        return Some(tr!(copies_set_aside_failed(path = path)));
    }
    if let Some(path) = tagged(error, NOT_WRITTEN_TAG) {
        return Some(tr!(copies_not_written(path = path)));
    }
    if let Some(path) = tagged(error, SCRATCH_FAILED_TAG) {
        return Some(tr!(copies_scratch_failed(path = path)));
    }
    None
}

/// What is said when a project kept as a folder is not whole on this computer,
/// and nothing was written.
pub(crate) fn folder_not_whole(now: CopyNow) -> LocalizedString {
    match now {
        CopyNow::Here => tr!(copies_folder_not_whole()),
        CopyNow::Gone => tr!(copies_folder_not_whole_gone()),
    }
}

/// What is said when a replacement ended with nothing replaced. `kept` is where
/// the file that was the project is kept, when the project's file was replaced
/// by somebody else meanwhile and that copy is the only one left of it: the
/// writer has to be told where it is. `now`: see [`CopyNow`].
fn not_replaced(kept: &str, now: CopyNow) -> LocalizedString {
    match (kept.is_empty(), now) {
        (true, CopyNow::Here) => tr!(copies_replace_moved()),
        (true, CopyNow::Gone) => tr!(copies_replace_moved_gone()),
        (false, CopyNow::Here) => tr!(copies_replace_moved_kept(path = kept.to_string())),
        (false, CopyNow::Gone) => tr!(copies_replace_moved_kept_gone(path = kept.to_string())),
    }
}

/// `error` as the writer reads it after "could not be …": a copy whose tags or other links
/// may be wrong is said as the notice of a folder open for reading says it, anything else
/// as it came.
pub(crate) fn reason_shown(error: &str) -> String {
    let doubts = frontend::copy_management::copies::COPY_DOUBTFUL_TAG;
    match tagged(error, doubts) {
        Some(reasons) => crate::save::disk_changed_banner::reading_sentences(&reasons)
            .iter()
            .map(|sentence| sentence.resolve_now())
            .collect::<Vec<_>>()
            .join(" "),
        None => error.to_string(),
    }
}

/// What is said when a replacement failed: with the place of the file that was
/// the project, when the error names one
/// (`frontend::copy_management::copies::KEPT_AT_TAG`). `now`: see [`CopyNow`].
fn replace_failed(error: &str, now: CopyNow) -> LocalizedString {
    match tagged(error, frontend::copy_management::copies::KEPT_AT_TAG) {
        Some(kept) if !kept.is_empty() => tr!(copies_replace_failed_kept(path = kept)),
        _ => folder_refusal(error, now)
            .or_else(|| failure_said(error))
            .or_else(|| request_refused(error, now))
            .unwrap_or_else(|| tr!(copies_replace_failed(error = reason_shown(error)))),
    }
}

/// What is said when a project kept as a folder could not be replaced as a
/// whole, and nothing was done: another replacement of it was under way, an
/// earlier one was interrupted and cannot be put right without guessing, the
/// folder cannot be replaced where it is, or the copy lies inside it; or the project
/// is not on this computer yet. The error names each by a tag
/// (`frontend::copy_management::copies`). `now`: see [`CopyNow`].
pub(crate) fn folder_refusal(error: &str, now: CopyNow) -> Option<LocalizedString> {
    use frontend::copy_management::copies::{
        BUSY_TAG, CANNOT_SWAP_TAG, IN_DOUBT_TAG, INSIDE_TAG, KEEP_FAILED_TAG,
        NOT_ON_THIS_COMPUTER_TAG,
    };
    let gone = now == CopyNow::Gone;
    if let Some(path) = tagged(error, NOT_ON_THIS_COMPUTER_TAG) {
        return Some(if gone {
            tr!(copies_folder_not_here_gone(path = path))
        } else {
            tr!(copies_folder_not_here(path = path))
        });
    }
    if let Some(path) = tagged(error, BUSY_TAG) {
        return Some(if gone {
            tr!(copies_folder_busy_gone(path = path))
        } else {
            tr!(copies_folder_busy(path = path))
        });
    }
    if let Some(path) = tagged(error, IN_DOUBT_TAG) {
        return Some(if gone {
            tr!(copies_folder_in_doubt_gone(path = path))
        } else {
            tr!(copies_folder_in_doubt(path = path))
        });
    }
    if let Some(path) = tagged(error, CANNOT_SWAP_TAG) {
        return Some(if gone {
            tr!(copies_folder_cannot_swap_gone(path = path))
        } else {
            tr!(copies_folder_cannot_swap(path = path))
        });
    }
    if let Some(path) = tagged(error, INSIDE_TAG) {
        return Some(if gone {
            tr!(copies_folder_copy_inside_gone(path = path))
        } else {
            tr!(copies_folder_copy_inside(path = path))
        });
    }
    if let Some(path) = tagged(error, KEEP_FAILED_TAG) {
        return Some(tr!(copies_folder_keep_failed(path = path)));
    }
    None
}

/// How many saves a comparison asked for by a notice waits through while the
/// writer keeps typing during them, before they are told to save first.
const FOLLOW_UP_SAVES: u32 = 3;

/// A comparison waiting for the save that puts this window's state in the
/// project's file ([`CopiesViewModel::bring_together_once_saved`]).
#[derive(Clone)]
pub(crate) struct Waiting {
    /// The file to compare with the project.
    pub(crate) other: String,
    /// The project's file, and the Work, the request was made for.
    pub(crate) mine: String,
    pub(crate) work: Option<u64>,
    /// Flush the editors and ask for a save, for what is typed while waiting.
    request_save: Rc<dyn Fn()>,
    /// How many saves were asked for since, for what was typed meanwhile.
    rounds: u32,
}

/// What stands between a notice's "bring the two together" and fetching the
/// other version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BringStep {
    Go,
    /// The editors could not hand over their text.
    FlushFailed,
    /// Save As is running: the window is about to follow another file.
    SaveAsRunning,
    /// Saving is stopped, and the request is not its answer.
    Stopped,
}

/// Decide the step. Pure, so the order of the checks is a unit test. Every
/// one of them is asked before anything is done.
pub(crate) fn bring_step(flushed: bool, save_as_running: bool, stopped: bool) -> BringStep {
    if !flushed {
        BringStep::FlushFailed
    } else if save_as_running {
        BringStep::SaveAsRunning
    } else if stopped {
        BringStep::Stopped
    } else {
        BringStep::Go
    }
}

/// What a notice's "bring the two together" calls: `answers_stop`, and
/// `fetch`, as [`CopiesViewModel::bring_together_once_saved`] takes them.
pub type BringTogether =
    Rc<dyn Fn(&mut EventContext, bool, &dyn Fn(&mut EventContext) -> Option<String>)>;

/// The action of the notices' "bring the two together" in a window: this
/// window's `copies`, saving with `request_save` (the editors' flush and
/// save, `EditorsViewModel::request_save`).
pub(crate) fn bring_together_action(
    copies: CopiesViewModel,
    request_save: Rc<dyn Fn()>,
) -> BringTogether {
    Rc::new(move |c: &mut EventContext, answers_stop: bool, fetch| {
        copies.bring_together_once_saved(c, answers_stop, fetch, request_save.clone())
    })
}

/// What the copies feature tells an exchange about the merge it waits for
/// ([`CopiesViewModel::watch_merge`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MergeNews {
    /// The merge is being written.
    Started,
    /// It ended: brought together, or not.
    Ended(crate::exchange::state::MergeEnd),
}

/// What the copies tell the exchange about a copy it handed over
/// ([`CopiesViewModel::compare_received`]).
#[derive(Clone)]
pub(crate) enum ReceivedNews {
    /// The comparison started: its answer will be shown over the window.
    Started,
    /// The comparison did not start, for this reason (as said).
    Refused(LocalizedString),
    /// The copy replaced the project, was brought together with it, or was kept
    /// as a project of its own.
    Used,
}

/// What keeps the folder of a copy that came (the exchange's scratch folder):
/// the folder is deleted with the last one.
pub(crate) type Guard = Rc<dyn std::any::Any>;

/// Where the copy a notice is about stands once the writer reads the notice.
/// Every sentence that names a next step has two wordings, one for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CopyNow {
    /// It is where it was: the notice may say what to do before trying again.
    Here,
    /// It came from another device, the writer left it in the exchange, and it
    /// went with what the notice is about (the answer that was on screen, or the
    /// operation that ended). The notice says only why nothing was written;
    /// what is said under it ([`CopiesViewModel::told`]) names the one step
    /// left, exchanging again.
    Gone,
}

impl CopyNow {
    /// Where the copy stands for what is said *under* a notice
    /// ([`CopiesViewModel::told`]), when what ended may have kept the copy
    /// aside (`kept`: [`keeps_the_copy`], or a merge's result naming where).
    /// Such a copy is on this computer, whatever became of the file the
    /// exchange had: "it is no longer on this computer" is never said of it.
    /// The sentence over it keeps the wording for `self`: the file that was
    /// brought in is not where it was, and nothing sends the writer back to it.
    pub(crate) fn unless_kept(self, kept: bool) -> Self {
        if kept { CopyNow::Here } else { self }
    }
}

/// Whether the failure `error` says the copy that was brought in is kept on
/// this computer, by its tag (`frontend::copy_management::copies`):
///
/// - a merge that replaced nothing and kept the copy aside because it was no
///   longer where it had been (`INCOMING_KEPT_AT_TAG`), and the same after an
///   earlier replacement was put right and a cancel
///   (`CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG`): the notice names the place;
/// - for a merge (`merge`), a failure that says where the file that was the
///   project is kept (`KEPT_AT_TAG`). No tag says it of the copy here, and it
///   is still so: such a merge is past its point of no return, where it lets
///   go of nothing it kept, and it kept the copy brought in with the project's
///   own version before it wrote anything.
///
/// A replacement keeps no copy of what is brought in: its `KEPT_AT_TAG` says
/// nothing of the copy.
pub(crate) fn keeps_the_copy(error: &str, merge: bool) -> bool {
    use frontend::copy_management::copies::{
        CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG, INCOMING_KEPT_AT_TAG, KEPT_AT_TAG,
    };
    says(error, CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG)
        || tagged(error, INCOMING_KEPT_AT_TAG).is_some_and(|kept| !kept.is_empty())
        || (merge && tagged(error, KEPT_AT_TAG).is_some_and(|kept| !kept.is_empty()))
}

/// What is said when the gate of a replacement ([`replace_step`]) stands in the
/// way, and whether it is an error; `None` when nothing does.
pub(crate) fn gate_said(step: ReplaceStep, now: CopyNow) -> Option<(bool, LocalizedString)> {
    let gone = now == CopyNow::Gone;
    Some(match step {
        ReplaceStep::Go => return None,
        ReplaceStep::OtherWindows if gone => (false, tr!(copies_other_windows_gone())),
        ReplaceStep::OtherWindows => (false, tr!(disk_reopen_other_windows())),
        ReplaceStep::SaveRunning if gone => (false, tr!(copies_save_running_gone())),
        ReplaceStep::SaveRunning => (false, tr!(disk_reopen_save_running())),
        // Names no next step: one wording.
        ReplaceStep::FlushFailed => (true, tr!(copies_flush_failed())),
        ReplaceStep::Unsaved if gone => (false, tr!(copies_save_first_gone())),
        ReplaceStep::Unsaved => (false, tr!(copies_save_first())),
    })
}

/// What is said when a copy that came was not kept at `path`, for the reason
/// `why`.
pub(crate) fn not_kept(why: &KeepFailed, path: &str, now: CopyNow) -> LocalizedString {
    let path = path.to_string();
    match (why, now) {
        (KeepFailed::Changed, CopyNow::Here) => tr!(copies_keep_received_changed(path = path)),
        (KeepFailed::Changed, CopyNow::Gone) => {
            tr!(copies_keep_received_changed_gone(path = path))
        }
        (KeepFailed::Open, CopyNow::Here) => tr!(copies_keep_received_open(path = path)),
        (KeepFailed::Open, CopyNow::Gone) => tr!(copies_keep_received_open_gone(path = path)),
        (KeepFailed::OntoFolder, now) => onto_folder(path, now),
        // Names no next step: one wording.
        (KeepFailed::Io(error), _) => tr!(copies_keep_received_failed(
            path = path,
            error = error.clone()
        )),
    }
}

/// What is said of one file not written at `path`, a folder or the name of the list
/// inside a folder project. Of that name, that one file cannot have it: what is there
/// may be a whole project in one file as well as such a list.
fn onto_folder(path: String, now: CopyNow) -> LocalizedString {
    let place = Path::new(&path);
    if skrib_format::is_manifest_in_any_case(place) && !place.is_dir() {
        let file = place
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        return match now {
            CopyNow::Here => tr!(save_as_name_kept_for_list(file = file)),
            CopyNow::Gone => tr!(save_as_name_kept_for_list_gone(file = file)),
        };
    }
    match now {
        CopyNow::Here => tr!(copies_share_onto_folder(path = path)),
        CopyNow::Gone => tr!(copies_share_onto_folder_gone(path = path)),
    }
}

/// Who is told about a copy that came, and what keeps its folder.
type TellReceived = Rc<dyn Fn(ReceivedNews, &mut EventContext)>;

/// A copy another device sent, while the copies have it: `guard` keeps its
/// folder (the exchange's scratch folder) from being deleted, `tell` is the
/// exchange that handed it over.
#[derive(Clone)]
struct Received {
    guard: Rc<dyn std::any::Any>,
    tell: TellReceived,
}

/// The exchange waiting for a merge of the copy at `other`.
#[derive(Clone)]
struct MergeWatch {
    other: String,
    tell: Rc<dyn Fn(MergeNews)>,
}

#[derive(Clone)]
pub struct CopiesViewModel {
    app_ctx: Rc<AppContext>,
    ids: AppIds,
    /// Hands the text still in the editors to the store; `false` when some of
    /// it could not be. The operations here read the store and the disk.
    flush: Rc<dyn Fn() -> bool>,
    /// Where a replaced project's file is kept: the app's folder of versions
    /// set aside. `None` when the platform offers no data directory.
    aside_dir: Option<std::path::PathBuf>,
    save_state: SaveStateViewModel,
    save_as: SaveAsViewModel,
    switch: ProjectSwitchViewModel,
    registry: WorkRegistry,
    role: WindowRole,
    /// In-flight operations by long-operation id.
    pending: Rc<RefCell<HashMap<String, Pending>>>,
    /// The file a comparison waits to be made with, while the save that puts
    /// this window's state in the project's file is running
    /// ([`Self::compare_once_saved`]).
    waiting: Rc<RefCell<Option<Waiting>>>,
    /// The copies another device sent through an exchange (`crate::exchange`),
    /// by path, until the exchange lets them go ([`Self::forget_received`]).
    /// They sit in the exchange's scratch folder, which goes with the last
    /// holder: a writer who keeps one as a project of its own first chooses
    /// where it goes ([`Self::keep_received`]).
    received: Rc<RefCell<HashMap<String, Received>>>,
    /// The copies another device sent that were used (put in place of the
    /// project, brought together with it, or kept as a project of their own),
    /// by path: one the exchange let go because it was used was not left.
    used: Rc<RefCell<HashSet<String>>>,
    /// What keeps the folder of a copy that came while an operation reads it,
    /// by operation id: held from its start to its end, whoever else lets go.
    op_guards: Rc<RefCell<HashMap<String, Rc<dyn std::any::Any>>>>,
    /// The exchange whose other device waits for what this window brings
    /// together, and the copy it waits about.
    merge_watch: Rc<RefCell<Option<MergeWatch>>>,
}

impl CopiesViewModel {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        app_ctx: Rc<AppContext>,
        ids: AppIds,
        flush: Rc<dyn Fn() -> bool>,
        save_state: SaveStateViewModel,
        save_as: SaveAsViewModel,
        switch: ProjectSwitchViewModel,
        registry: WorkRegistry,
        role: WindowRole,
    ) -> Self {
        Self {
            app_ctx,
            ids,
            flush,
            aside_dir: crate::backup_paths::set_aside_dir(),
            save_state,
            save_as,
            switch,
            registry,
            role,
            pending: Rc::new(RefCell::new(HashMap::new())),
            waiting: Rc::new(RefCell::new(None)),
            received: Rc::new(RefCell::new(HashMap::new())),
            used: Rc::new(RefCell::new(HashSet::new())),
            op_guards: Rc::new(RefCell::new(HashMap::new())),
            merge_watch: Rc::new(RefCell::new(None)),
        }
    }

    /// For tests: keep the versions set aside in `dir`, never in the
    /// installation's own folder.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn set_aside_in(&mut self, dir: &Path) {
        self.aside_dir = Some(dir.to_path_buf());
    }

    /// For tests: the operations running, by id.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn running_ops(&self) -> Vec<String> {
        self.pending.borrow().keys().cloned().collect()
    }

    /// For tests: the window's Save As.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn save_as_for_tests(&self) -> SaveAsViewModel {
        self.save_as.clone()
    }

    /// For tests: whether a comparison waits for the window's save to end.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn waits_for_a_save(&self) -> bool {
        self.waiting.borrow().is_some()
    }

    // ── A copy another device sent ──────────────────────────────────────────

    /// Compare the copy at `incoming`, which another device sent through an
    /// exchange, with the window's project, and answer as for a copy brought
    /// in: replace, bring together, or keep both. What the window holds and its
    /// file does not is saved first (`request_save`, the editors' flush and save),
    /// as for the notices' comparisons ([`Self::compare_once_saved`]): the writer
    /// may have typed before the exchange began.
    ///
    /// `guard` keeps the copy's folder while the copies have it; `tell` hears
    /// whether the comparison started or why not, and when the copy was used.
    pub(crate) fn compare_received(
        &self,
        ctx: &mut EventContext,
        incoming: String,
        request_save: Rc<dyn Fn()>,
        guard: Rc<dyn std::any::Any>,
        tell: TellReceived,
    ) {
        self.received
            .borrow_mut()
            .insert(incoming.clone(), Received { guard, tell });
        self.bring_together_about(
            ctx,
            false,
            &|_| Some(incoming.clone()),
            request_save,
            Some(&incoming),
        );
    }

    /// The exchange lets go of the copy at `incoming`: the copies no longer
    /// offer to keep it, and its folder goes once no operation reads it.
    pub(crate) fn forget_received(&self, incoming: &str) {
        self.received.borrow_mut().remove(incoming);
    }

    /// Whether the copies have the copy at `path`, which another device sent.
    pub(crate) fn has_received(&self, path: &str) -> bool {
        self.received.borrow().contains_key(path)
    }

    /// Tell the exchange that handed over the copy at `path`, if one did.
    fn tell_received(&self, ctx: &mut EventContext, path: &str, news: ReceivedNews) {
        if matches!(news, ReceivedNews::Used) {
            self.used.borrow_mut().insert(path.to_string());
        }
        let tell = self.received.borrow().get(path).map(|r| r.tell.clone());
        if let Some(tell) = tell {
            tell(news, ctx);
        }
    }

    /// What keeps the folder of the copy at `path`, while the exchange that
    /// handed it over has not let it go.
    fn guard_of(&self, path: &str) -> Option<Guard> {
        self.received.borrow().get(path).map(|r| r.guard.clone())
    }

    /// Keep the folder of each of `paths` that came from another device while the
    /// operation `op_id` reads it.
    fn hold_for_op(&self, op_id: &str, paths: &[&str]) {
        for path in paths {
            self.hold_guard(op_id, self.guard_of(path));
        }
    }

    /// Keep `guard` (a copy's folder) while the operation `op_id` runs.
    fn hold_guard(&self, op_id: &str, guard: Option<Guard>) {
        if let Some(guard) = guard {
            self.op_guards.borrow_mut().insert(op_id.to_string(), guard);
        }
    }

    /// A refusal of a comparison, said in a notice and to the exchange that
    /// handed over `other`, if one did.
    fn refuse_comparison(
        &self,
        ctx: &mut EventContext,
        other: Option<&str>,
        said: LocalizedString,
        error: bool,
    ) {
        self.refuse(
            ctx,
            if error {
                Toast::error(said.clone())
            } else {
                Toast::warning(said.clone())
            },
        );
        if let Some(other) = other {
            self.tell_received(ctx, other, ReceivedNews::Refused(said));
        }
    }

    /// Tell `tell` how bringing the copy at `other` together with the project
    /// goes, until [`Self::unwatch_merge`]: the exchange that waits sends the
    /// result back. One watch at a time; a new one replaces it.
    pub(crate) fn watch_merge(&self, other: String, tell: Rc<dyn Fn(MergeNews)>) {
        *self.merge_watch.borrow_mut() = Some(MergeWatch { other, tell });
    }

    /// No exchange waits for a merge any more.
    pub(crate) fn unwatch_merge(&self) {
        self.merge_watch.borrow_mut().take();
    }

    /// Tell the exchange waiting about the copy at `other`, if one does.
    fn tell_merge(&self, other: &str, news: MergeNews) {
        let watch = self.merge_watch.borrow().clone();
        if let Some(watch) = watch
            && watch.other == other
        {
            (watch.tell)(news);
        }
    }

    /// Keep the copy at `other`, which another device sent, as a project of its
    /// own: the writer chooses where, it is copied there, and opened in a window
    /// of its own. Its place in the scratch folder is not one to work in.
    /// `guard` keeps its folder while the writer chooses.
    fn keep_received(&self, ctx: &mut EventContext, other: String, guard: Option<Guard>) {
        #[cfg(all(test, not(feature = "mocks")))]
        if let Some(answer) = KEEP_DIALOG.with(|k| k.borrow_mut().pop_front()) {
            if let Some(path) = answer {
                let agreed = agreed_to_replace(Path::new(&path));
                self.keep_received_held(ctx, &other, &path, &agreed, guard);
            }
            return;
        }
        let req = crate::models::dialog_start_in(
            ctx,
            crate::models::FolderPurpose::SaveAs,
            FileDialogRequest::save_file()
                .title(tr!(dialog_keep_received_title()).resolve_now())
                .default_file_name(file_name(&other))
                .add_filter(tr!(dialog_filter_skrib()).resolve_now(), &["skrib"]),
        );
        let vm = self.clone();
        let _ = ctx.save_file(req, move |res, ectx| {
            if let FileDialogResult::Saved(Some(path)) = res {
                crate::models::remember_dialog_file(
                    ectx,
                    crate::models::FolderPurpose::SaveAs,
                    &path,
                );
                // The file the writer agreed to replace, if one was there when they
                // chose the place: the dialog asked them. Only that file is replaced.
                let agreed = agreed_to_replace(&path);
                vm.keep_received_held(ectx, &other, &path.to_string_lossy(), &agreed, guard);
            }
        });
    }

    /// For tests: [`Self::keep_received_held`], with what keeps the copy's folder
    /// for the exchange that handed it over.
    #[cfg(all(test, not(feature = "mocks")))]
    pub(crate) fn keep_received_at(
        &self,
        ctx: &mut EventContext,
        other: &str,
        target: &str,
        agreed: &str,
    ) {
        let guard = self.guard_of(other);
        self.keep_received_held(ctx, other, target, agreed, guard);
    }

    /// [`Self::keep_received`], once the place is chosen and `agreed` is the
    /// digest of the file the writer agreed to replace there (empty when nothing
    /// was there).
    ///
    /// Refused, before anything is written, onto a project open in any window of
    /// any instance (this one's included) and onto a folder, or the manifest of a
    /// project kept as one. The copy is then made
    /// off the window's thread, into a temporary file beside the target, which is
    /// put in its place: the target is the old file or the whole copy, never a
    /// part of it. Just before that last step, [`keep_copy`] asks again whether a
    /// project is open there and whether the place is still what the writer
    /// agreed to; what changes after that check and before the rename (a project
    /// opened, a file rewritten in that instant) is not caught for a file agreed
    /// to, and is for an empty place (see there).
    ///
    /// `guard` keeps the copy's folder until the copy is made, whoever else lets
    /// go of it meanwhile.
    fn keep_received_held(
        &self,
        ctx: &mut EventContext,
        other: &str,
        target: &str,
        agreed: &str,
        guard: Option<Guard>,
    ) {
        // Beside the name a folder project's list has, which one file cannot take.
        let (place, agreed) =
            crate::shared::import_destination::picked_file(target, |_| agreed.to_string());
        let (target, agreed) = (place.as_str(), agreed.as_str());
        let mine = self.project_path();
        let early = if open_at(Path::new(target), mine.as_deref()) {
            Some(KeepFailed::Open)
        } else if skrib_format::is_folder_or_its_manifest(Path::new(target)) {
            Some(KeepFailed::OntoFolder)
        } else {
            None
        };
        if let Some(why) = early {
            let now = self.left_behind(other, &guard);
            self.refuse(
                ctx,
                Self::told(false, now, None, not_kept(&why, target, now)),
            );
            return;
        }
        let (from, to, agreed) = (
            std::path::PathBuf::from(other),
            std::path::PathBuf::from(target),
            agreed.to_string(),
        );
        let job = move || keep_copy(&from, &to, &agreed, mine.as_deref());
        let vm = self.clone();
        let target = target.to_string();
        let other = other.to_string();
        // The copy's folder stays until the copy is made, whoever else lets go of
        // it meanwhile (the dialog of the exchange opened again, its ending left).
        let done = move |result: Result<(), KeepFailed>, c: &mut EventContext| {
            match result {
                Ok(()) => {
                    vm.tell_received(c, &other, ReceivedNews::Used);
                    let _ = crate::shell::windows::open_or_focus_project(c, &target);
                }
                Err(why) => {
                    // Left in the exchange meanwhile: this holds the last of it,
                    // and it goes once this has run. The refusal says so.
                    let now = vm.left_behind(&other, &guard);
                    let error = matches!(why, KeepFailed::Io(_));
                    vm.refuse(
                        c,
                        Self::told(error, now, None, not_kept(&why, &target, now)),
                    );
                }
            }
        };
        #[cfg(all(test, not(feature = "mocks")))]
        if KEEPS_HELD.with(|k| k.borrow().is_some()) {
            KEEPS_HELD.with(|k| {
                if let Some(held) = k.borrow_mut().as_mut() {
                    held.push(Box::new(move |c: &mut EventContext| done(job(), c)));
                }
            });
            return;
        }
        if ctx.app_state::<AsyncRuntimeHandle>().is_some() {
            ctx.spawn_local_with(
                async move {
                    spawn_blocking(job)
                        .await
                        .unwrap_or_else(|e| Err(KeepFailed::Io(e.to_string())))
                },
                done,
            )
            .detach();
        } else {
            // No executor (a headless tree): in place.
            done(job(), ctx);
        }
    }

    /// Route the long operations' endings to this window's view-model.
    pub(crate) fn wire(&self, ctx: &mut BuildContext) {
        use frontend::common::event::{LongOperationEvent, Origin};
        let vm = self.clone();
        ctx.subscribe_event_with_ctx(
            Origin::LongOperation(LongOperationEvent::Completed),
            move |e: &Event, c| vm.on_long_op_completed(c, e),
        );
        let vm = self.clone();
        ctx.subscribe_event_with_ctx(
            Origin::LongOperation(LongOperationEvent::Failed),
            move |e: &Event, c| vm.on_long_op_failed(c, e),
        );
        let vm = self.clone();
        ctx.subscribe_event_with_ctx(
            Origin::LongOperation(LongOperationEvent::Cancelled),
            move |e: &Event, _| vm.on_long_op_cancelled(e),
        );
    }

    /// A merge stopped before it wrote anything: an exchange waiting for it is
    /// told nothing was brought together. Nothing in this window cancels the
    /// other operations of the copies.
    pub(crate) fn on_long_op_cancelled(&self, event: &Event) {
        let Some(op_id) = event_id(event) else {
            return;
        };
        self.op_guards.borrow_mut().remove(&op_id);
        // Only a merge is ever cancelled under these copies. A save the comparison
        // waits on is never cancelled: nothing in the program asks a save to stop
        // (the save's own view-model has no cancel), and a comparison that waits
        // hears of the save's end through `resume_waiting` or `on_long_op_failed`.
        let is_merge = matches!(
            self.pending.borrow().get(&op_id),
            Some(Pending::Merge { .. })
        );
        if !is_merge {
            return;
        }
        // Taken out first, and the borrow let go, before anyone is told.
        let removed = self.pending.borrow_mut().remove(&op_id);
        if let Some(Pending::Merge { other, .. }) = removed {
            self.tell_merge(
                &other,
                MergeNews::Ended(crate::exchange::state::MergeEnd::NotMerged),
            );
        }
    }

    /// Where this window's project is kept, when it has a place on disk.
    pub(crate) fn project_path(&self) -> Option<String> {
        crate::current_project_path(&self.app_ctx, &self.ids)
    }

    /// The notice that an operation has started.
    fn info(
        &self,
        ctx: &mut EventContext,
        tracked: &TrackedOp,
        text: LocalizedString,
    ) -> ProgressToast {
        let shown = ProgressToast::default();
        shown.show(
            ctx,
            Toast::info(text)
                .scoped_op_id(COPIES_TOAST_ID, tracked.work_id(), tracked.op_id())
                .target_work(tracked.work_id()),
        );
        shown
    }

    /// A toast about something that did not start: scoped to the window's Work.
    fn refuse(&self, ctx: &mut EventContext, toast: Toast) {
        let work = self.ids.work_id.get();
        self.show(
            ctx,
            toast.scoped_id(COPIES_TOAST_ID, work).target_work(work),
        );
    }

    /// Show `toast`: every notice of something refused, or ended with nothing
    /// written, goes through here.
    pub(super) fn show(&self, ctx: &mut EventContext, toast: Toast) {
        #[cfg(all(test, not(feature = "mocks")))]
        REFUSALS.with(|r| r.borrow_mut().push(format!("{toast:?}")));
        ctx.show_toast(toast);
    }

    /// Where the copy at `other` stands when something chosen in the answer about
    /// it is refused. `guard` is what the answer held. [`CopyNow::Gone`] when it
    /// came from another device and the writer left it in the exchange while the
    /// answer was still on screen: `guard` is then what keeps its folder, and it
    /// goes with the answer. A copy the exchange let go because it was used was
    /// not left.
    pub(super) fn left_behind(&self, other: &str, guard: &Option<Guard>) -> CopyNow {
        if guard.is_some() && !self.has_received(other) && !self.used.borrow().contains(other) {
            CopyNow::Gone
        } else {
            CopyNow::Here
        }
    }

    /// Where the copy at `other` stands once an operation that read it has ended
    /// with nothing written. `held` is what kept its folder for the operation; it
    /// is let go here, before anything is said, so that what is said is what is
    /// seen: [`CopyNow::Gone`] when the copy came from another device, the
    /// exchange no longer has it, it was not used, and its file is no longer
    /// there. While anything else still keeps the folder (another answer, another
    /// operation), the file is there and the copy is [`CopyNow::Here`].
    pub(super) fn copy_after(&self, other: &str, held: Option<Guard>) -> CopyNow {
        if held.is_none() {
            return CopyNow::Here;
        }
        drop(held);
        if !self.has_received(other)
            && !self.used.borrow().contains(other)
            && !Path::new(other).exists()
        {
            CopyNow::Gone
        } else {
            CopyNow::Here
        }
    }

    /// The notice of something that wrote nothing. `said` says why, in the
    /// wording for where the copy stands (`now`); `reason` is what the failure
    /// itself gave, shown under the sentence.
    ///
    /// When the copy went with it ([`CopyNow::Gone`]), `said` is the wording that
    /// names no next step, and what is said under it is that the copy is no
    /// longer on this computer and that exchanging again brings it back: the
    /// one step left.
    pub(super) fn told(
        error: bool,
        now: CopyNow,
        reason: Option<String>,
        said: LocalizedString,
    ) -> Toast {
        let toast = if error {
            Toast::error(said)
        } else {
            Toast::warning(said)
        };
        match (reason, now) {
            (None, CopyNow::Here) => toast,
            (Some(reason), CopyNow::Here) => toast.body(lit!(reason)),
            (None, CopyNow::Gone) => toast.body(tr!(copies_received_left())),
            (Some(reason), CopyNow::Gone) => toast.body(localized(move || {
                format!("{reason} {}", tr!(copies_received_left()).resolve_now())
            })),
        }
    }

    // ── Save a copy for another device ──────────────────────────────────────

    /// Ask where the copy goes, then write it.
    pub fn share(&self, ctx: &mut EventContext) {
        // A project never saved has no file a copy could be a copy of: said
        // before a place is asked for, not after.
        let Some(mine) = self.project_path() else {
            self.refuse(ctx, Toast::warning(tr!(copies_share_not_saved())));
            return;
        };
        // Not offered over a backup or a kept copy (the menu hides it): the
        // operation saves the project first, and such a window never saves.
        if crate::backup::is_backup_path(&mine) {
            return;
        }
        let stem = crate::project_stem(&self.app_ctx, &self.ids);
        let req = crate::models::dialog_start_in(
            ctx,
            crate::models::FolderPurpose::SaveAs,
            FileDialogRequest::save_file()
                .title(tr!(dialog_share_copy_title()).resolve_now())
                .default_file_name(format!(
                    "{}.skrib",
                    tr!(copies_share_default_name(name = stem)).resolve_now()
                ))
                .add_filter(tr!(dialog_filter_skrib()).resolve_now(), &["skrib"]),
        );
        let vm = self.clone();
        let _ = ctx.save_file(req, move |res, ectx| {
            if let FileDialogResult::Saved(Some(path)) = res {
                crate::models::remember_dialog_file(
                    ectx,
                    crate::models::FolderPurpose::SaveAs,
                    &path,
                );
                vm.begin_share(ectx, path.to_string_lossy().into_owned());
            }
        });
    }

    /// Write a copy of the window's project at `target`.
    ///
    /// The editors are flushed first: the operation reads the store, and a copy
    /// without the text still in an editor is not the project the writer sees.
    /// The operation then saves what it read into the project's own file, writes
    /// the copy of that state, and marks the state as copied out. The writer may
    /// go on typing meanwhile, and a save may land between these steps: the
    /// operation's saves never write over a save that came in between (they go
    /// ahead only over what this session last left there), and a mark that could
    /// not be put down then is put down by the project's next save.
    ///
    /// Under the name a folder project's list has, where nothing is, the copy goes
    /// beside it ([`skrib_format::free_place_for_one_file`]); the toasts name it.
    fn begin_share(&self, ctx: &mut EventContext, target: String) {
        use crate::shared::import_destination::{
            TARGET_IMPORTING, picked_file, refuse_if_importing,
        };
        // The one file the copy may replace: the one that was there when the
        // writer picked the place and agreed.
        let (target, replace) = picked_file(&target, agreed_to_replace);
        if refuse_if_importing(ctx, &target, &TARGET_IMPORTING) {
            return;
        }
        if !(self.flush)() {
            self.refuse(ctx, Toast::error(tr!(copies_flush_failed())));
            return;
        }
        // What the writer called the copy: the name they gave its file.
        let label = Path::new(&target)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let started = commands::write_shared_copy(
            &self.app_ctx,
            &WriteSharedCopyDto {
                work_id: self.ids.work_id.get().unwrap_or_default(),
                file_name: target.clone(),
                replace,
                media_root: crate::media_paths::media_root_string(),
                label,
            },
        );
        match started {
            Ok(op_id) => {
                let tracked = TrackedOp::start(&self.ids, op_id.clone());
                let _ = self.info(ctx, &tracked, tr!(copies_share_writing(target = target)));
                self.pending
                    .borrow_mut()
                    .insert(op_id, Pending::Share { tracked });
            }
            Err(e) => self.refuse(ctx, Toast::error(tr!(save_error(error = e.to_string())))),
        }
    }

    // ── Bring in a copy ─────────────────────────────────────────────────────

    /// Ask which file, then compare it with the window's project.
    pub fn bring_in(&self, ctx: &mut EventContext) {
        let req = crate::models::dialog_start_in(
            ctx,
            crate::models::FolderPurpose::OpenProject,
            FileDialogRequest::pick_file()
                .title(tr!(dialog_bring_in_copy_title()).resolve_now())
                .add_filter(tr!(dialog_filter_skrib()).resolve_now(), &["skrib"]),
        );
        let vm = self.clone();
        let _ = ctx.pick_file(req, move |res, ectx| {
            if let FileDialogResult::File(Some(path)) = res {
                crate::models::remember_dialog_file(
                    ectx,
                    crate::models::FolderPurpose::OpenProject,
                    &path,
                );
                // A dialog picks files, so a project kept as a folder arrives as
                // its `project.skrib`.
                let other = skrib_format::canonical_project_path(&path.to_string_lossy());
                vm.compare_with(ectx, other);
            }
        });
    }

    /// Compare the file at `other` with the window's project, and answer.
    ///
    /// Two files are compared, so everything here has to be in the project's
    /// file first: with anything unsaved the answer would be about a state the
    /// writer has already left.
    pub fn compare_with(&self, ctx: &mut EventContext, other: String) {
        let received = self.has_received(&other).then(|| other.clone());
        let about = received.as_deref();
        let Some(mine) = self.project_path() else {
            self.refuse_comparison(ctx, about, tr!(copies_compare_not_saved()), false);
            return;
        };
        if frontend::copy_management::copies::same_place(Path::new(&mine), Path::new(&other)) {
            self.refuse_comparison(ctx, about, tr!(copies_same_file()), false);
            return;
        }
        if !(self.flush)() {
            self.refuse_comparison(ctx, about, tr!(copies_flush_failed()), true);
            return;
        }
        if self.save_state.saving().get()
            || self.save_as.is_running()
            || self.save_state.is_unsaved()
        {
            self.refuse_comparison(ctx, about, tr!(copies_save_first()), false);
            return;
        }
        let started = commands::compare_copies(
            &self.app_ctx,
            &CompareCopiesDto {
                mine_path: mine.clone(),
                other_path: other.clone(),
            },
        );
        match started {
            Ok(op_id) => {
                self.hold_for_op(&op_id, &[&other]);
                let tracked = TrackedOp::start(&self.ids, op_id.clone());
                let shown = self.info(
                    ctx,
                    &tracked,
                    tr!(copies_comparing(name = file_name(&other))),
                );
                self.pending.borrow_mut().insert(
                    op_id,
                    Pending::Compare {
                        tracked,
                        mine,
                        other,
                        shown,
                    },
                );
                if let Some(about) = about {
                    self.tell_received(ctx, about, ReceivedNews::Started);
                }
            }
            Err(e) => self.refuse_comparison(
                ctx,
                about,
                tr!(copies_compare_failed(error = e.to_string())),
                true,
            ),
        }
    }

    /// [`Self::compare_with`], for a notice that offers to bring another
    /// version together with this project while the window may hold something
    /// its file does not: the window's state is saved into the project first,
    /// and the comparison is made when that save has landed.
    ///
    /// `request_save` flushes the editors and asks for a save
    /// (`EditorsViewModel::request_save`). Nothing typed here is dropped on any
    /// path: the comparison reads two files, and it is not made unless the
    /// project's file holds everything this window does. When the save is
    /// stopped or fails, the request is forgotten and what stopped the save
    /// says so in its own words (the banner, with this window's state in a
    /// rescue copy, or the failure's notice).
    pub fn compare_once_saved(
        &self,
        ctx: &mut EventContext,
        other: String,
        request_save: Rc<dyn Fn()>,
    ) {
        self.bring_together_once_saved(ctx, false, &|_| Some(other.clone()), request_save);
    }

    /// [`Self::compare_once_saved`], with the other version not yet where it
    /// can be read: `fetch` puts it there and says where, or says itself why
    /// it could not and answers `None`.
    ///
    /// Everything that would refuse the comparison is asked **before** `fetch`
    /// runs: fetching does something (a copy of the other version is made, or,
    /// from the notice about a version found on disk, this session's version
    /// is kept over it), and a refusal after it would say nothing was done when
    /// something was.
    ///
    /// `answers_stop`: fetching is the answer to a stopped save (the notice
    /// about the version found on disk keeps this session's version and asks
    /// for the save itself). Otherwise a stopped save with no answer on its way
    /// refuses the comparison, since the save it needs would be stopped too.
    pub fn bring_together_once_saved(
        &self,
        ctx: &mut EventContext,
        answers_stop: bool,
        fetch: &dyn Fn(&mut EventContext) -> Option<String>,
        request_save: Rc<dyn Fn()>,
    ) {
        self.bring_together_about(ctx, answers_stop, fetch, request_save, None);
    }

    /// [`Self::bring_together_once_saved`]; `about`, a copy another device sent,
    /// is the one the exchange that handed it over hears about.
    fn bring_together_about(
        &self,
        ctx: &mut EventContext,
        answers_stop: bool,
        fetch: &dyn Fn(&mut EventContext) -> Option<String>,
        request_save: Rc<dyn Fn()>,
        about: Option<&str>,
    ) {
        let Some(mine) = self.project_path() else {
            self.refuse_comparison(ctx, about, tr!(copies_compare_not_saved()), false);
            return;
        };
        let refusal = bring_step(
            (self.flush)(),
            self.save_as.is_running(),
            !answers_stop && !self.save_state.saving().get() && self.save_state.is_held(),
        );
        match refusal {
            BringStep::FlushFailed => {
                self.refuse_comparison(ctx, about, tr!(copies_flush_failed()), true);
                return;
            }
            BringStep::SaveAsRunning => {
                self.refuse_comparison(ctx, about, tr!(copies_save_first()), false);
                return;
            }
            BringStep::Stopped => {
                // Saving is stopped and no answer to it is on its way: a save
                // asked for here would be stopped the same way.
                self.refuse_comparison(ctx, about, tr!(copies_answer_disk_first()), false);
                return;
            }
            BringStep::Go => {}
        }
        let Some(other) = fetch(ctx) else {
            return;
        };
        if frontend::copy_management::copies::same_place(Path::new(&mine), Path::new(&other)) {
            self.refuse_comparison(ctx, about, tr!(copies_same_file()), false);
            return;
        }
        let saving = self.save_state.saving().get();
        if !saving && !self.save_state.is_held() && !self.save_state.is_unsaved() {
            self.compare_with(ctx, other);
            return;
        }
        if !saving && !self.save_state.is_held() {
            request_save();
        } else if saving && self.save_state.typed_since_running_save() {
            // The save running does not hold what was typed since it started,
            // and nothing would save it before the comparison: a save after it
            // is asked for now, and the comparison waits for that one.
            request_save();
        }
        if !self.save_state.saving().get() {
            // No save started. Whoever starts saves has said why; from the
            // notice about the version found on disk, that version is already
            // kept, which is said here, with where.
            if answers_stop {
                self.refuse(
                    ctx,
                    Toast::warning(tr!(copies_kept_not_saved(path = other))),
                );
            }
            if let Some(about) = about {
                self.tell_received(
                    ctx,
                    about,
                    ReceivedNews::Refused(tr!(copies_compare_not_saved())),
                );
            }
            return;
        }
        *self.waiting.borrow_mut() = Some(Waiting {
            other,
            mine,
            work: self.ids.work_id.get(),
            request_save,
            rounds: 0,
        });
    }

    /// A save ended while a comparison waited on it: compare if the project's
    /// file now holds everything this window does, keep waiting while a
    /// follow-up save runs, and forget the request otherwise.
    ///
    /// Forgotten, too, when the window no longer shows the project the request
    /// was made for (another one was opened in it, or it was closed): the
    /// other version is never compared with a project it was not brought to.
    fn resume_waiting(&self, ctx: &mut EventContext, event: &Event) {
        if self.waiting.borrow().is_none() {
            return;
        }
        let flush = self.flush.clone();
        // Idempotent per save: every window asks this of the same completion.
        let Some(landed) = self.save_state.on_save_completed(event, move || flush()) else {
            return;
        };
        // A save that follows this one carries what is waited for: an answer
        // given to the banner while a save was running, or what was typed
        // during the save.
        if !landed.follow_up_failed && self.save_state.saving().get() {
            return;
        }
        let Some(mut waiting) = self.waiting.borrow_mut().take() else {
            return;
        };
        // A save that wrote nothing, or whose outcome is not known, is not the save
        // waited for: the comparison is forgotten, and the save's own handler says
        // why.
        if landed.stopped.is_some() || landed.follow_up_failed || landed.unread.is_some() {
            self.tell_received(
                ctx,
                &waiting.other,
                ReceivedNews::Refused(tr!(copies_compare_not_saved())),
            );
            return;
        }
        if self.project_path().as_deref() != Some(waiting.mine.as_str())
            || self.ids.work_id.get() != waiting.work
        {
            // The save may well have landed: what stops the comparison is that
            // this window no longer shows the project it was asked for.
            self.tell_received(
                ctx,
                &waiting.other,
                ReceivedNews::Refused(tr!(copies_compare_project_changed())),
            );
            return;
        }
        // Typed after the last save was asked for, with nothing to save it:
        // one more save, a few times over, before the writer is told to save.
        if self.save_state.is_unsaved() && waiting.rounds < FOLLOW_UP_SAVES {
            (waiting.request_save)();
            if self.save_state.saving().get() {
                waiting.rounds += 1;
                *self.waiting.borrow_mut() = Some(waiting);
                return;
            }
        }
        // Anything typed since and not saved is refused there, in words.
        self.compare_with(ctx, waiting.other);
    }

    /// The answer to a comparison, as a message box.
    ///
    /// `guard` keeps the folder of a copy that came while the answer is shown and
    /// while what it starts (a replacement, the review of a merge, a keep) reads
    /// it, even once the exchange that handed it over has let it go.
    fn present_answer(
        &self,
        ctx: &mut EventContext,
        seen: CopyComparisonDto,
        mine: String,
        other: String,
        guard: Option<Guard>,
    ) {
        let guard = guard.or_else(|| self.guard_of(&other));
        let (wording, choices) = answer(&seen.relation);
        let name = file_name(&other);
        let (title, text, informative) = match wording {
            Wording::Identical => (
                tr!(copies_identical_title()),
                tr!(copies_identical_text(name = name)),
                None,
            ),
            Wording::OtherNewer => (
                tr!(copies_other_newer_title()),
                tr!(copies_other_newer_text(name = name)),
                // Where the replaced file is kept decides what can be said of
                // it: Backups lists the app's own folder, not the project's.
                Some(if self.aside_dir.is_some() {
                    tr!(copies_other_newer_replace_info())
                } else {
                    tr!(copies_other_newer_replace_info_beside())
                }),
            ),
            Wording::MineNewer => (
                tr!(copies_mine_newer_title()),
                tr!(copies_mine_newer_text(name = name)),
                None,
            ),
            Wording::BothChanged => (
                tr!(copies_both_changed_title()),
                if seen.since.is_empty() {
                    tr!(copies_both_changed_text_undated(name = name))
                } else {
                    tr!(copies_both_changed_text(
                        name = name,
                        date = moment(&seen.since)
                    ))
                },
                Some(self.merge_offer_info()),
            ),
            Wording::NoCommonState => (
                tr!(copies_no_common_title()),
                tr!(copies_no_common_text(name = name)),
                Some(if self.aside_dir.is_some() {
                    tr!(copies_no_common_offer_info())
                } else {
                    tr!(copies_no_common_offer_info_beside())
                }),
            ),
            Wording::Different => (
                tr!(copies_different_title()),
                tr!(copies_different_text(name = name)),
                None,
            ),
            Wording::Unreadable => (
                tr!(copies_unreadable_title()),
                // A sound project under a name that keeps it from being read.
                match skrib_format::one_file_named_as_a_manifest(&other) {
                    Some(file) => crate::project::one_file_named_as_list(&file),
                    None => tr!(copies_unreadable_text(name = name)),
                },
                None,
            ),
            // The one answer whose text names a next step ("update, then bring
            // the copy in again") and offers nothing but Close. A copy left in
            // the exchange goes with this box: it is told why, and no more.
            Wording::NeedsNewerVersion => (
                tr!(copies_newer_version_title()),
                match self.left_behind(&other, &guard) {
                    CopyNow::Here => tr!(copies_newer_version_text(name = name)),
                    CopyNow::Gone => tr!(copies_newer_version_text_gone(name = name)),
                },
                None,
            ),
        };
        let mut buttons = Vec::new();
        for choice in &choices {
            buttons.push(match choice {
                Choice::Replace => MessageBoxButton::standard(StandardButton::Yes)
                    .label(tr!(copies_button_replace())),
                Choice::Merge => {
                    MessageBoxButton::standard(StandardButton::Ok).label(tr!(copies_button_merge()))
                }
                Choice::OpenCopy => MessageBoxButton::standard(StandardButton::No)
                    .label(tr!(copies_button_open_copy())),
                Choice::Close => MessageBoxButton::standard(StandardButton::Close),
            });
        }
        let mut message = if choices.len() > 1 {
            MessageBox::question(title)
        } else {
            MessageBox::information(title)
        }
        .text(text)
        .buttons(MessageBoxButtons::Custom(buttons))
        // Closing is the default everywhere: nothing here happens on an
        // accidental Enter.
        .default_button(StandardButton::Close)
        .escape_button(StandardButton::Close);
        if let Some(informative) = informative {
            message = message.informative_text(informative);
        }
        // The two sides in figures, for every answer that read both files.
        if !seen.other_fp.is_empty() && seen.relation != CopyRelation::DifferentProject {
            message = message.detailed_text(tr!(copies_details(
                mine_date = moment(&seen.mine_saved_at),
                mine_texts = seen.mine_texts_changed as i64,
                mine_items = seen.mine_items_changed as i64,
                other_date = moment(&seen.other_saved_at),
                other_texts = seen.other_texts_changed as i64,
                other_items = seen.other_items_changed as i64
            )));
        }
        let vm = self.clone();
        ctx.present_message_box(message.on_result(move |r, c| match r.button {
            StandardButton::Yes if choices.contains(&Choice::Replace) => {
                vm.begin_replace(c, &seen, &mine, &other, guard.clone());
            }
            StandardButton::Ok if choices.contains(&Choice::Merge) => {
                vm.begin_analyze_held(c, &mine, &other, guard.clone());
            }
            StandardButton::No if choices.contains(&Choice::OpenCopy) => {
                // A copy that came (it has a guard): kept where the writer
                // chooses, never opened where it lies.
                if guard.is_some() || vm.has_received(&other) {
                    vm.keep_received(c, other.clone(), guard.clone());
                } else {
                    crate::shell::windows::open_or_focus_project(c, &other);
                }
            }
            _ => {}
        }));
    }

    // ── Replace the project with the copy ───────────────────────────────────

    /// Whether the project's file may be replaced under this window now: the
    /// steps of [`replace_step`], asked of the window as it is. When one
    /// stands in the way, the writer is told which, and nothing is done.
    ///
    /// `now`: where the copy the replacement would read stands if this refuses
    /// ([`Self::left_behind`]); a copy left in the exchange goes with the
    /// refusal, which then says so and names no other step ([`Self::told`]).
    pub(super) fn may_replace_now(&self, ctx: &mut EventContext, now: CopyNow) -> bool {
        let may_switch =
            crate::app::may_switch_project_in_place(&self.registry, &self.ids, self.role);
        let saving = self.save_state.saving().get() || self.save_as.is_running();
        let flushed = may_switch && !saving && (self.flush)();
        let unsaved = flushed && self.save_state.is_unsaved();
        let step = replace_step(may_switch, saving, flushed, unsaved);
        let Some((error, said)) = gate_said(step, now) else {
            return true;
        };
        self.refuse(ctx, Self::told(error, now, None, said));
        false
    }

    /// Where a file about to be replaced is kept: with the versions set aside,
    /// under the app's own data. Beside the project only when the platform
    /// offers no data directory.
    fn aside_for(&self, mine: &str) -> std::path::PathBuf {
        self.aside_dir.clone().unwrap_or_else(|| {
            Path::new(mine)
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf()
        })
    }

    /// What is said under an answer that both changed: what bringing them
    /// together does and where the two files are kept first.
    fn merge_offer_info(&self) -> LocalizedString {
        if self.aside_dir.is_some() {
            tr!(copies_merge_offer_info())
        } else {
            tr!(copies_merge_offer_info_beside())
        }
    }

    /// Put the copy at `other` in place of the window's project, as the
    /// comparison `seen` left them.
    fn begin_replace(
        &self,
        ctx: &mut EventContext,
        seen: &CopyComparisonDto,
        mine: &str,
        other: &str,
        guard: Option<Guard>,
    ) {
        // The message box stayed open for a while: this is still the project
        // that was compared, or nothing is done.
        if self.project_path().as_deref() != Some(mine) {
            return;
        }
        let now = self.left_behind(other, &guard);
        if !self.may_replace_now(ctx, now) {
            return;
        }
        let aside = self.aside_for(mine);
        let started = commands::replace_with_copy(
            &self.app_ctx,
            &ReplaceWithCopyDto {
                target_path: mine.to_string(),
                incoming_path: other.to_string(),
                mine_fp: seen.mine_fp.clone(),
                other_fp: seen.other_fp.clone(),
                aside_dir: aside.to_string_lossy().into_owned(),
                replace: String::new(),
            },
        );
        match started {
            Ok(op_id) => {
                self.hold_guard(&op_id, guard.or_else(|| self.guard_of(other)));
                let tracked = TrackedOp::start(&self.ids, op_id.clone());
                let _ = self.info(ctx, &tracked, tr!(copies_replacing()));
                self.pending.borrow_mut().insert(
                    op_id,
                    Pending::Replace {
                        tracked,
                        target: mine.to_string(),
                        other: other.to_string(),
                        aside,
                    },
                );
            }
            // Nothing started: a copy left in the exchange goes with the answer
            // that asked for this, and the notice says so.
            //
            // No test reaches this: the start of a long operation only queues
            // its use case and answers `Ok` with the operation's id
            // (`copy_management_controller::replace_with_copy`), and every
            // refusal comes later, as the operation's own ending. The branch
            // stands for a start that would one day refuse.
            Err(e) => self.refuse(
                ctx,
                Self::told(
                    true,
                    now,
                    None,
                    tr!(copies_replace_failed(error = e.to_string())),
                ),
            ),
        }
    }

    /// The project's file was replaced on disk: drop the versions set aside
    /// that are beyond what is kept, then show the project as it is there now.
    /// Returns whether the window shows it.
    ///
    /// It does when this is still the window's project, with nothing typed
    /// since the replacement started. Otherwise the window keeps what it has;
    /// its next save finds another file on disk, stops, and asks which version
    /// to keep.
    fn show_from_disk(
        &self,
        ctx: &mut EventContext,
        tracked: &TrackedOp,
        target: &str,
        aside: &Path,
    ) -> bool {
        crate::save::kept_copies::prune_set_aside(Path::new(target), aside);
        let same_project = self.project_path().as_deref() == Some(target)
            && Option::<u64>::from(tracked.work_id()) == self.ids.work_id.get();
        let clean = same_project
            && crate::app::may_switch_project_in_place(&self.registry, &self.ids, self.role)
            && (self.flush)()
            && !self.save_state.is_unsaved();
        clean
            && self
                .switch
                .reopen_from_disk(ctx, target.to_string(), self.ids.work_id.get())
    }

    /// The copy is in place on disk: show it, unless the window has moved on.
    fn after_replaced(
        &self,
        ctx: &mut EventContext,
        tracked: &TrackedOp,
        target: &str,
        aside: &Path,
        kept: &str,
    ) {
        let toast = |toast: Toast| {
            toast
                .scoped_op_id(COPIES_TOAST_ID, tracked.work_id(), tracked.op_id())
                .target_work(tracked.work_id())
        };
        if self.show_from_disk(ctx, tracked, target, aside) {
            ctx.show_toast(toast(Toast::success(tr!(copies_replace_done(
                path = kept.to_string()
            )))));
        } else {
            ctx.show_toast(toast(Toast::warning(tr!(copies_replace_done_unsaved(
                path = kept.to_string()
            )))));
        }
    }

    // ── The operations' endings ─────────────────────────────────────────────

    pub(crate) fn on_long_op_completed(&self, ctx: &mut EventContext, event: &Event) {
        let Some(op_id) = event_id(event) else {
            return;
        };
        // The operation is over. What kept the folder it read goes on to its
        // answer (the comparison's, the review's), which may read it again; else
        // it lets go here.
        let op_guard = self.op_guards.borrow_mut().remove(&op_id);
        let Some(pending) = self.pending.borrow_mut().remove(&op_id) else {
            self.resume_waiting(ctx, event);
            return;
        };
        let toast = |toast: Toast, tracked: &TrackedOp| {
            toast
                .scoped_op_id(COPIES_TOAST_ID, tracked.work_id(), tracked.op_id())
                .target_work(tracked.work_id())
        };
        match pending {
            Pending::Share { tracked } => {
                if let Ok(Some(done)) =
                    commands::get_write_shared_copy_result(&self.app_ctx, &op_id)
                {
                    ctx.show_toast(toast(
                        Toast::success(tr!(copies_share_done(target = done.output_path))),
                        &tracked,
                    ));
                }
            }
            Pending::Compare {
                tracked,
                mine,
                other,
                shown,
            } => match commands::get_compare_copies_result(&self.app_ctx, &op_id) {
                Ok(Some(seen)) => {
                    // The message box says how it ended: a notice left under it
                    // would say the comparison is still going on.
                    shown.dismiss(ctx);
                    // Unless the window shows another project by now: the
                    // answer is about one it no longer holds.
                    if self.project_path().as_deref() == Some(mine.as_str()) {
                        self.present_answer(ctx, seen, mine, other, op_guard);
                    }
                }
                Ok(None) => shown.dismiss(ctx),
                Err(e) => {
                    shown.dismiss(ctx);
                    let now = self.copy_after(&other, op_guard);
                    let error = e.to_string();
                    self.show(
                        ctx,
                        toast(
                            Self::told(
                                true,
                                now.unless_kept(keeps_the_copy(&error, false)),
                                None,
                                tr!(copies_compare_failed(error = error)),
                            ),
                            &tracked,
                        ),
                    );
                }
            },
            Pending::Replace {
                tracked,
                target,
                other,
                aside,
            } => match commands::get_replace_with_copy_result(&self.app_ctx, &op_id) {
                Ok(Some(done)) if done.outcome == ReplaceWithCopyOutcome::Replaced => {
                    self.after_replaced(ctx, &tracked, &target, &aside, &done.set_aside_path);
                    self.tell_received(ctx, &other, ReceivedNews::Used);
                }
                // Nothing was replaced. What kept the copy's folder for this lets
                // go before anything is said: a copy the writer left in the
                // exchange meanwhile is gone by then, and the notice says that,
                // not what to do before bringing it in again.
                //
                // The project is kept as a folder, and the folder is not whole
                // on this computer: nothing was written, and the writer is told
                // what to wait for.
                Ok(Some(done)) if done.outcome == ReplaceWithCopyOutcome::TargetFolderNotWhole => {
                    let now = self.copy_after(&other, op_guard);
                    self.show(
                        ctx,
                        toast(
                            Self::told(false, now, None, folder_not_whole(now)),
                            &tracked,
                        ),
                    );
                }
                // Every other outcome is one of the two files no longer being
                // what the comparison saw. Nothing was written by this.
                Ok(Some(done)) => {
                    let now = self.copy_after(&other, op_guard);
                    self.show(
                        ctx,
                        toast(
                            Self::told(false, now, None, not_replaced(&done.set_aside_path, now)),
                            &tracked,
                        ),
                    );
                }
                Ok(None) => {}
                Err(e) => {
                    let now = self.copy_after(&other, op_guard);
                    let error = e.to_string();
                    self.show(
                        ctx,
                        toast(
                            Self::told(
                                true,
                                now.unless_kept(keeps_the_copy(&error, false)),
                                None,
                                replace_failed(&error, now),
                            ),
                            &tracked,
                        ),
                    );
                }
            },
            Pending::Analyze {
                tracked,
                mine,
                other,
                shown,
            } => {
                // The review, or a notice, says how it ended.
                shown.dismiss(ctx);
                match commands::get_analyze_copy_merge_result(&self.app_ctx, &op_id) {
                    Ok(Some(plan)) => {
                        self.after_analyzed(ctx, &tracked, plan, &mine, &other, op_guard)
                    }
                    Ok(None) => {}
                    Err(e) => {
                        let now = self.copy_after(&other, op_guard);
                        let error = e.to_string();
                        self.show(
                            ctx,
                            toast(
                                Self::told(
                                    true,
                                    now.unless_kept(keeps_the_copy(&error, false)),
                                    None,
                                    tr!(copies_merge_analyze_failed(error = error)),
                                ),
                                &tracked,
                            ),
                        );
                    }
                }
            }
            Pending::Texts {
                session,
                row_key,
                choice,
                ..
            } => {
                let read = commands::get_merge_row_texts_result(&self.app_ctx, &op_id)
                    .ok()
                    .flatten();
                session.texts_read(&row_key, choice, read);
            }
            Pending::Merge {
                tracked,
                target,
                other,
                aside,
                session,
            } => match commands::get_apply_copy_merge_result(&self.app_ctx, &op_id) {
                Ok(Some(done)) if done.outcome == CopyMergeOutcome::Merged => {
                    let shown = self.after_merged(ctx, &tracked, &target, &aside, &done, &session);
                    self.tell_received(ctx, &other, ReceivedNews::Used);
                    self.tell_merge(
                        &other,
                        MergeNews::Ended(crate::exchange::state::MergeEnd::Merged {
                            target: target.clone(),
                            shown,
                        }),
                    );
                }
                Ok(Some(done)) => {
                    // The review has gone: what it held is all the merge holds.
                    let held = session.guard().or(op_guard);
                    drop(session);
                    self.not_merged(ctx, &tracked, &done, &target, &other, held);
                    self.tell_merge(
                        &other,
                        MergeNews::Ended(crate::exchange::state::MergeEnd::NotMerged),
                    );
                }
                Ok(None) => self.tell_merge(
                    &other,
                    MergeNews::Ended(crate::exchange::state::MergeEnd::NotMerged),
                ),
                Err(e) => {
                    let held = session.guard().or(op_guard);
                    drop(session);
                    let now = self.copy_after(&other, held);
                    let error = e.to_string();
                    self.show(
                        ctx,
                        toast(
                            Self::told(
                                true,
                                now.unless_kept(keeps_the_copy(&error, true)),
                                None,
                                merge_flow::merge_failed(&error, now),
                            ),
                            &tracked,
                        ),
                    );
                    self.tell_merge(
                        &other,
                        MergeNews::Ended(crate::exchange::state::MergeEnd::NotMerged),
                    );
                }
            },
        }
    }

    pub(crate) fn on_long_op_failed(&self, ctx: &mut EventContext, event: &Event) {
        let Some(op_id) = event_id(event) else {
            return;
        };
        // The operation is over: what kept the folder it read lets go, before
        // anything is said of a copy that may have gone with it.
        let op_guard = self.op_guards.borrow_mut().remove(&op_id);
        let Some(pending) = self.pending.borrow_mut().remove(&op_id) else {
            if self.waiting.borrow().is_some() && self.save_state.on_save_failed(event).is_some() {
                let waited = self.waiting.borrow_mut().take();
                if let Some(waited) = waited {
                    self.tell_received(
                        ctx,
                        &waited.other,
                        ReceivedNews::Refused(tr!(copies_compare_not_saved())),
                    );
                }
            }
            return;
        };
        let payload = parse_payload(event);
        let error = payload
            .as_ref()
            .and_then(|p| p.get("error").and_then(|e| e.as_str()).map(str::to_string))
            .unwrap_or_default();
        let detail = payload
            .as_ref()
            .and_then(|p| p.get("detail").and_then(|e| e.as_str()).map(str::to_string))
            .unwrap_or_default();
        let reason = reason_said(&error, &detail);
        if let Pending::Compare { shown, .. } | Pending::Analyze { shown, .. } = &pending {
            shown.dismiss(ctx);
        }
        // A text that could not be read is said where it was asked for, in
        // the review.
        if let Pending::Texts {
            session,
            row_key,
            choice,
            ..
        } = &pending
        {
            session.texts_failed(
                row_key,
                *choice,
                failure_said(&error).map(|said| said.resolve_now()),
            );
            return;
        }
        if let Pending::Merge { other, .. } = &pending {
            self.tell_merge(
                other,
                MergeNews::Ended(crate::exchange::state::MergeEnd::NotMerged),
            );
        }
        let tracked = pending.tracked().clone();
        // What the operation read, and what kept its folder: let go here, so
        // that a copy the writer left in the exchange meanwhile is seen gone.
        enum Failed {
            Share,
            Compare,
            Replace,
            Analyze,
            Merge,
        }
        let (kind, other, held) = match pending {
            Pending::Share { .. } => (Failed::Share, None, None),
            Pending::Texts { .. } => return,
            Pending::Compare { other, .. } => (Failed::Compare, Some(other), op_guard),
            Pending::Replace { other, .. } => (Failed::Replace, Some(other), op_guard),
            Pending::Analyze { other, .. } => (Failed::Analyze, Some(other), op_guard),
            // The review has gone: what it held is all the merge holds.
            Pending::Merge { other, session, .. } => {
                (Failed::Merge, Some(other), session.guard().or(op_guard))
            }
        };
        let now = other
            .as_deref()
            .map_or(CopyNow::Here, |other| self.copy_after(other, held));
        // A failure that says the copy brought in is kept on this computer is
        // not followed by "it is no longer on this computer".
        let under = now.unless_kept(keeps_the_copy(&error, matches!(kind, Failed::Merge)));
        let message = match kind {
            Failed::Share => share_failed(&error),
            Failed::Compare => {
                failure_said(&error).unwrap_or_else(|| tr!(copies_compare_failed(error = error)))
            }
            Failed::Replace => replace_failed(&error, now),
            Failed::Analyze => folder_refusal(&error, now)
                .or_else(|| failure_said(&error))
                .unwrap_or_else(|| tr!(copies_merge_analyze_failed(error = reason_shown(&error)))),
            Failed::Merge => merge_flow::merge_failed(&error, now),
        };
        self.show(
            ctx,
            Self::told(true, under, reason, message)
                .scoped_op_id(COPIES_TOAST_ID, tracked.work_id(), tracked.op_id())
                .target_work(tracked.work_id()),
        );
    }
}

/// Why keeping a copy that came failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum KeepFailed {
    /// The file at the place chosen is not the one the writer agreed to replace
    /// (it changed, or one appeared): nothing was written.
    Changed,
    /// The place chosen is a project open in a window (now, as the copy is put
    /// there): nothing was written.
    Open,
    /// The place chosen is a folder, a project kept as one: nothing was written.
    OntoFolder,
    /// Reading the copy or writing the new file failed, with this error; the
    /// place holds what it held.
    Io(String),
}

/// Whether `target` is a project open in a window: this window's (`mine`) or
/// any window of any instance (the registry of open projects).
fn open_at(target: &Path, mine: Option<&str>) -> bool {
    let target_str = target.to_string_lossy();
    mine.map(str::to_string)
        .into_iter()
        .chain(
            crate::shell::open_registry::scan_open()
                .into_iter()
                .map(|entry| entry.path),
        )
        .any(|open| {
            crate::shell::open_registry::same_project(&open, &target_str)
                || frontend::copy_management::copies::same_place(Path::new(&open), target)
        })
}

/// For tests: a keep held unfinished, run when the test says.
#[cfg(all(test, not(feature = "mocks")))]
pub(crate) type HeldKeep = Box<dyn FnOnce(&mut EventContext)>;

/// For tests: what changes the place chosen while the copy is written.
#[cfg(all(test, not(feature = "mocks")))]
pub(crate) type PlaceChange = Box<dyn Fn(&Path)>;

#[cfg(all(test, not(feature = "mocks")))]
thread_local! {
    /// For tests: the answers of the dialog that asks where a copy that came is
    /// kept, in order (`None`: cancelled). Empty: the real dialog.
    pub(crate) static KEEP_DIALOG: RefCell<std::collections::VecDeque<Option<String>>> =
        const { RefCell::new(std::collections::VecDeque::new()) };
    /// For tests: when set, a keep is held here, unfinished, until the test runs it.
    pub(crate) static KEEPS_HELD: RefCell<Option<Vec<HeldKeep>>> =
        const { RefCell::new(None) };
    /// For tests: every notice of something refused, or ended with nothing
    /// written, as it was handed to the window ([`CopiesViewModel::show`]).
    pub(crate) static REFUSALS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// For tests: what happens to the place chosen once the copy is written
    /// beside it and before it is put there.
    pub(crate) static WHILE_KEEPING: RefCell<Option<PlaceChange>> =
        const { RefCell::new(None) };
}

/// The digest of the file at `target` the writer agrees to replace by choosing
/// it in a save dialog; empty when no file is there.
pub(crate) fn agreed_to_replace(target: &Path) -> String {
    match skrib_format::disk_state::probe(target) {
        Ok(skrib_format::disk_state::DiskState::File { digest, .. }) => digest,
        _ => String::new(),
    }
}

/// Whether the place `to` is still what the writer agreed to replace: the file
/// of digest `agreed`, or no file when `agreed` is empty.
fn as_agreed(to: &Path, agreed: &str) -> Result<bool, KeepFailed> {
    let there = skrib_format::disk_state::probe(to).map_err(|e| KeepFailed::Io(e.to_string()))?;
    Ok(match there {
        skrib_format::disk_state::DiskState::Missing => agreed.is_empty(),
        skrib_format::disk_state::DiskState::File { digest, .. } => digest == agreed,
        _ => false,
    })
}

/// Copy `from` to `to` whole or not at all: into a temporary file beside `to`,
/// written and synced, then put at `to` only while `to` is still what the writer
/// agreed to (the file of digest `agreed`, or no file when `agreed` is empty) and
/// no window has a project open there (`mine`, this window's, and the registry).
///
/// Both are asked again once the copy is written, immediately before it is put
/// in place: the copy takes a while, and the place may change meanwhile.
///
/// - **Nothing was there:** the copy is put there only if nothing is there still,
///   in one step of the file system (`persist_noclobber`: `renameat2` with
///   `RENAME_NOREPLACE` on Linux, `renamex_np` with `RENAME_EXCL` on macOS,
///   `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING` on Windows, and a hard
///   link where the first is missing). A file that appears, at any moment, is
///   never replaced.
/// - **A file was agreed to:** no system offers to rename only over a file of a
///   given content. Its digest is read again, then the rename replaces whatever
///   is at that name. A file rewritten, or a project opened there, between that
///   last read and the rename is replaced all the same: that instant is not
///   caught. The window is one rename wide; it is not closed.
///
/// On any refusal the place is left as it is and the temporary file goes.
pub(crate) fn keep_copy(
    from: &Path,
    to: &Path,
    agreed: &str,
    mine: Option<&str>,
) -> Result<(), KeepFailed> {
    if !as_agreed(to, agreed)? {
        return Err(KeepFailed::Changed);
    }
    let folder = to
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let io = |e: std::io::Error| KeepFailed::Io(e.to_string());
    let mut temp = tempfile::Builder::new()
        .prefix(".skribisto-keep-")
        .suffix(".part")
        .tempfile_in(folder)
        .map_err(io)?;
    let mut source = std::fs::File::open(from).map_err(io)?;
    std::io::copy(&mut source, temp.as_file_mut()).map_err(io)?;
    temp.as_file().sync_all().map_err(io)?;
    #[cfg(all(test, not(feature = "mocks")))]
    WHILE_KEEPING.with(|w| {
        if let Some(hook) = w.borrow().as_ref() {
            hook(to);
        }
    });
    if open_at(to, mine) {
        return Err(KeepFailed::Open);
    }
    if agreed.is_empty() {
        return match temp.persist_noclobber(to) {
            Ok(_) => Ok(()),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
                Err(KeepFailed::Changed)
            }
            Err(e) => Err(io(e.error)),
        };
    }
    if !as_agreed(to, agreed)? {
        return Err(KeepFailed::Changed);
    }
    temp.persist(to).map_err(|e| io(e.error))?;
    Ok(())
}

/// What is said when a copy of the project for another device could not be
/// written (`write_shared_copy`), said by its tag.
pub(crate) fn share_failed(error: &str) -> LocalizedString {
    if let Some(path) = tagged(error, COPY_TARGET_CHANGED_TAG) {
        tr!(save_as_target_changed(path = path))
    } else if says(error, COPY_ONTO_PROJECT_TAG) {
        tr!(copies_share_onto_project())
    } else if let Some(path) = tagged(error, COPY_ONTO_FOLDER_TAG) {
        onto_folder(path, CopyNow::Here)
    } else if says(error, COPY_NOT_SAVED_TAG) {
        tr!(copies_share_not_saved())
    } else if says(error, COPY_SOURCE_NOT_SAVED_TAG) {
        tr!(copies_share_source_not_saved())
    } else if let Some(path) = tagged(error, COPY_NOT_WRITTEN_TAG) {
        tr!(copies_share_not_written(path = path))
    } else if let Some(path) = tagged(error, COPY_NO_FOLDER_TAG) {
        tr!(copies_share_no_folder(path = path))
    } else if let Some(said) = request_refused(error, CopyNow::Here) {
        said
    } else {
        tr!(save_error(error = error.to_string()))
    }
}

/// What led to a failure the window words by its tag, as the failure itself said
/// it (`detail`, the error with its causes): shown under the sentence, which says
/// only what is known, never a guess at why. `None` for an error that is not one
/// of those, or that says nothing more.
pub(crate) fn reason_said(error: &str, detail: &str) -> Option<String> {
    use frontend::copy_management::copies::{
        NOT_WRITTEN_TAG, PROJECT_UNREADABLE_TAG, SCRATCH_FAILED_TAG, SET_ASIDE_FAILED_TAG,
    };
    [
        PROJECT_UNREADABLE_TAG,
        SET_ASIDE_FAILED_TAG,
        NOT_WRITTEN_TAG,
        SCRATCH_FAILED_TAG,
        COPY_NOT_WRITTEN_TAG,
    ]
    .into_iter()
    .find(|tag| says(error, tag))
    .and_then(|tag| frontend::common::refusal_tags::reason_after(detail, tag))
}

#[cfg(all(test, not(feature = "mocks")))]
mod flow_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// Only these failures say the copy that was brought in is kept on this
    /// computer: the two that name where (a merge that replaced nothing, and
    /// the cancel after an earlier replacement was put right), for any
    /// operation, and a merge's "kept at". A replacement's "kept at" is the
    /// file that was the project, and no other tag says anything is kept.
    #[test]
    fn only_a_failure_that_keeps_the_copy_is_read_as_keeping_it() {
        use frontend::common::refusal_tags::with_path;
        use frontend::copy_management::copies::*;
        let kept = "/home/tav/set-aside/Novel (Laptop).skrib";
        for tag in [
            CANCELLED_TAG,
            CANCELLED_AFTER_RECOVERY_TAG,
            CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG,
            INCOMING_KEPT_AT_TAG,
            KEPT_AT_TAG,
            SAME_FILE_TAG,
            BUSY_TAG,
            IN_DOUBT_TAG,
            CANNOT_SWAP_TAG,
            INSIDE_TAG,
            KEEP_FAILED_TAG,
            NOT_ON_THIS_COMPUTER_TAG,
            NO_PLACE_TAG,
            UNPAIRED_ANSWERS_TAG,
            NOT_AN_ANSWER_TAG,
            PROJECT_UNREADABLE_TAG,
            SET_ASIDE_FAILED_TAG,
            NOT_WRITTEN_TAG,
            SCRATCH_FAILED_TAG,
        ] {
            let error = format!("{}: the cause", with_path(tag, kept));
            let says_so =
                tag == CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG || tag == INCOMING_KEPT_AT_TAG;
            assert_eq!(keeps_the_copy(&error, false), says_so, "{tag}");
            assert_eq!(
                keeps_the_copy(&error, true),
                says_so || tag == KEPT_AT_TAG,
                "{tag}, a merge"
            );
        }
        assert!(!keeps_the_copy("disk full", true));
        // A "kept at" that names no place keeps nothing.
        assert!(!keeps_the_copy(&with_path(KEPT_AT_TAG, ""), true));
        assert_eq!(CopyNow::Gone.unless_kept(true), CopyNow::Here);
        assert_eq!(CopyNow::Gone.unless_kept(false), CopyNow::Gone);
        assert_eq!(CopyNow::Here.unless_kept(false), CopyNow::Here);
    }

    const ALL: [CopyRelation; 8] = [
        CopyRelation::OtherUnreadable,
        CopyRelation::Identical,
        CopyRelation::OtherIsNewer,
        CopyRelation::MineIsNewer,
        CopyRelation::BothChanged,
        CopyRelation::NoCommonState,
        CopyRelation::DifferentProject,
        CopyRelation::OtherNeedsNewerVersion,
    ];

    /// Replacing loses nothing in one case only, and is offered in no other.
    #[test]
    fn replacing_is_offered_only_for_a_copy_that_is_a_later_state() {
        for relation in ALL {
            let (_, choices) = answer(&relation);
            assert_eq!(
                choices.contains(&Choice::Replace),
                relation == CopyRelation::OtherIsNewer,
                "{relation:?}"
            );
            assert_eq!(choices.last(), Some(&Choice::Close), "{relation:?}");
        }
    }

    /// Two copies that both changed, or with nothing in common on record, can
    /// be brought together or kept as two projects. With nothing in common on
    /// record, keeping both comes first. Closing stays last.
    #[test]
    fn copies_that_both_changed_can_be_brought_together() {
        assert_eq!(
            answer(&CopyRelation::BothChanged),
            (
                Wording::BothChanged,
                vec![Choice::Merge, Choice::OpenCopy, Choice::Close]
            )
        );
        assert_eq!(
            answer(&CopyRelation::NoCommonState),
            (
                Wording::NoCommonState,
                vec![Choice::OpenCopy, Choice::Merge, Choice::Close]
            )
        );
    }

    /// Nothing is brought together where one side holds everything the other
    /// does, where the two are not one project, or where the copy gave none.
    #[test]
    fn bringing_together_is_offered_only_when_neither_holds_the_other() {
        for relation in ALL {
            let (_, choices) = answer(&relation);
            assert_eq!(
                choices.contains(&Choice::Merge),
                matches!(
                    relation,
                    CopyRelation::BothChanged | CopyRelation::NoCommonState
                ),
                "{relation:?}"
            );
        }
    }

    #[test]
    fn a_file_that_gave_no_project_offers_nothing() {
        for relation in [
            CopyRelation::OtherUnreadable,
            CopyRelation::OtherNeedsNewerVersion,
            CopyRelation::Identical,
        ] {
            assert_eq!(answer(&relation).1, vec![Choice::Close]);
        }
    }

    #[test]
    fn nothing_is_replaced_under_a_session_that_holds_something_else() {
        assert_eq!(
            replace_step(false, true, false, true),
            ReplaceStep::OtherWindows
        );
        assert_eq!(
            replace_step(true, true, true, false),
            ReplaceStep::SaveRunning
        );
        assert_eq!(
            replace_step(true, false, false, false),
            ReplaceStep::FlushFailed
        );
        assert_eq!(replace_step(true, false, true, true), ReplaceStep::Unsaved);
        assert_eq!(replace_step(true, false, true, false), ReplaceStep::Go);
    }

    /// A notice's "bring the two together" is refused for the editors first,
    /// then for Save As, then for a stopped save it does not answer.
    #[test]
    fn a_notice_is_refused_in_order_before_anything_is_done() {
        assert_eq!(bring_step(false, true, true), BringStep::FlushFailed);
        assert_eq!(bring_step(true, true, true), BringStep::SaveAsRunning);
        assert_eq!(bring_step(true, false, true), BringStep::Stopped);
        assert_eq!(bring_step(true, false, false), BringStep::Go);
    }

    #[test]
    fn a_project_kept_as_a_folder_is_named_by_its_folder() {
        assert_eq!(file_name("/home/tav/Novel.skrib"), "Novel.skrib");
        assert_eq!(file_name("/home/tav/Novel/project.skrib"), "Novel");
        assert_eq!(file_name("/home/tav/Novel"), "Novel");
    }

    #[test]
    fn a_refusal_names_the_path_it_is_about() {
        assert_eq!(
            tagged(
                &frontend::common::refusal_tags::with_path(
                    COPY_ONTO_FOLDER_TAG,
                    "/home/tav/Copies"
                ),
                COPY_ONTO_FOLDER_TAG
            )
            .as_deref(),
            Some("/home/tav/Copies")
        );
        assert_eq!(tagged("disk full", COPY_ONTO_FOLDER_TAG), None);
    }

    /// One file refused under the name of a folder project's list says that of the name,
    /// not that the file there is a project kept as a folder; a folder is still said to
    /// be one. With the copy gone, no other name is asked for.
    #[test]
    fn a_copy_refused_under_the_name_of_a_list_says_so() {
        crate::test_support::with_real_messages(|| {
            let kept = |path: &str, now| not_kept(&KeepFailed::OntoFolder, path, now).resolve_now();
            let shared = share_failed(&frontend::common::refusal_tags::with_path(
                COPY_ONTO_FOLDER_TAG,
                "/home/tav/Books/project.skrib",
            ))
            .resolve_now();
            let here = kept("/home/tav/Books/project.skrib", CopyNow::Here);
            assert_eq!(shared, here);
            assert!(here.contains("a single file cannot be called"), "{here}");
            assert!(here.ends_with("Choose another name."), "{here}");
            let gone = kept("/home/tav/Books/project.skrib", CopyNow::Gone);
            assert!(gone.contains("a single file cannot be called"), "{gone}");
            assert!(!gone.contains("Choose"), "{gone}");
            assert!(
                kept("/home/tav/Books", CopyNow::Here).contains("is a project kept as a folder")
            );
        });
    }

    /// The failures a writer can act on are worded with the path they name,
    /// never shown as a tag, whichever operation said them.
    #[test]
    fn a_failure_a_writer_can_act_on_is_worded_with_its_path() {
        use frontend::copy_management::copies::{
            NOT_WRITTEN_TAG, PROJECT_UNREADABLE_TAG, SCRATCH_FAILED_TAG, SET_ASIDE_FAILED_TAG,
        };
        for tag in [
            PROJECT_UNREADABLE_TAG,
            SET_ASIDE_FAILED_TAG,
            NOT_WRITTEN_TAG,
            SCRATCH_FAILED_TAG,
        ] {
            let error = format!(
                "{}: the cause",
                frontend::common::refusal_tags::with_path(tag, "/home/tav/Novel.skrib")
            );
            for said in [
                failure_said(&error).expect("worded"),
                replace_failed(&error, CopyNow::Here),
                merge_flow::merge_failed(&error, CopyNow::Here),
            ] {
                let said = said.resolve_now();
                assert!(said.contains("/home/tav/Novel.skrib"), "{said}");
                assert!(!said.contains('['), "{said}");
            }
        }
        assert!(failure_said("disk full").is_none());
    }

    /// A copy whose tags may be wrong is refused with the words of the notice of a folder
    /// open for reading, never with the JSON that carries them.
    #[test]
    fn a_doubtful_copy_is_refused_with_what_may_be_wrong() {
        let error = frontend::common::refusal_tags::with_path(
            frontend::copy_management::copies::COPY_DOUBTFUL_TAG,
            r#"[{"kind":"doubtful","links":["tags","covers"]}]"#,
        );
        crate::test_support::with_real_messages(|| {
            for said in [
                replace_failed(&error, CopyNow::Here),
                merge_flow::merge_failed(&error, CopyNow::Here),
            ] {
                let said = said.resolve_now();
                assert!(
                    said.contains("May be wrong or missing on some items, so check them: tags"),
                    "{said}"
                );
                assert!(!said.contains(['[', '{']), "{said}");
            }
        });
        assert_eq!(reason_shown("disk full"), "disk full");
    }

    /// The reason a failure gave is shown as it gave it, and only for the
    /// failures worded by their tag.
    #[test]
    fn a_failure_shows_the_reason_it_gave() {
        use frontend::copy_management::copies::NOT_WRITTEN_TAG;
        let own = frontend::common::refusal_tags::with_path(NOT_WRITTEN_TAG, "/books/Novel");
        let detail = format!("{own}: writing the copy in place: No space left on device");
        assert_eq!(
            reason_said(&own, &detail).as_deref(),
            Some("writing the copy in place: No space left on device")
        );
        assert_eq!(reason_said(&own, &own), None);
        assert_eq!(reason_said("disk full", "disk full: why"), None);
    }

    /// A folder's name that spells a tag is a path like any other: read after the
    /// real tag, it is part of the path, and said inside a cause it is no tag.
    #[test]
    fn a_folder_named_like_a_tag_does_not_forge_a_refusal() {
        use frontend::copy_management::copies::{BUSY_TAG, KEPT_AT_TAG};
        let path = "/home/tav/x: [copies-kept-at] /tmp/elsewhere";
        let said = frontend::common::refusal_tags::with_path(BUSY_TAG, path);
        assert_eq!(tagged(&said, BUSY_TAG).as_deref(), Some(path));
        assert_eq!(tagged(&said, KEPT_AT_TAG), None);
        assert_eq!(
            tagged("the folder '/a [copies-busy] b' is gone", BUSY_TAG),
            None
        );
    }
}
