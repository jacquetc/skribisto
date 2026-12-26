// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Two project files side by side: how they stand to each other
//! ([`compare`]), and putting one in place of the other ([`replace`]).
//!
//! Both work on files and nothing else. No project needs to be open, and none
//! of an open project's rows is read: what is compared is what was saved. The
//! file that comes from elsewhere is not trusted. It is read by
//! [`skrib_format::read_bundle`], under the limits every project opened from
//! elsewhere is read under (the version gate first, then the archive guard),
//! and a file this build cannot read is an answer, never a failure.
//!
//! A comparison names the two states it saw. A replacement is handed those
//! names back, and goes ahead only while each file still holds its own: the
//! writer answered a question about two particular states, and a save or a
//! sync service may have changed either file since.
//!
//! # How a refusal is told
//!
//! A replacement or a merge that ends without doing what it was asked fails
//! with an error whose text says which way, by a tag: [`CANCELLED_TAG`],
//! [`SAME_FILE_TAG`], [`KEPT_AT_TAG`], [`INCOMING_KEPT_AT_TAG`], [`BUSY_TAG`], [`IN_DOUBT_TAG`],
//! [`CANNOT_SWAP_TAG`], [`INSIDE_TAG`], [`KEEP_FAILED_TAG`],
//! [`NOT_ON_THIS_COMPUTER_TAG`], [`PROJECT_UNREADABLE_TAG`],
//! [`SET_ASIDE_FAILED_TAG`], [`NOT_WRITTEN_TAG`], [`CANCELLED_AFTER_RECOVERY_TAG`],
//! [`COPY_DOUBTFUL_TAG`].
//! What a caller sent that cannot be acted on is told
//! the same way, apart from a failure: [`NO_PLACE_TAG`], [`UNPAIRED_ANSWERS_TAG`],
//! [`NOT_AN_ANSWER_TAG`], and for a presence file (`crate::staged`)
//! [`NOT_A_DEVICE_TAG`]. Each is a name in
//! square brackets, as every tag is (`common::refusal_tags`, which lists them
//! all and says how one is read). The error's own text is the tag, a space and
//! the path it is about written as a JSON string: a path can hold any character,
//! a closing bracket and `": "` included, so it is neither put inside the brackets
//! nor left bare. What led to the refusal is the error's cause. The text read is
//! the error's own (`{error}`) or the error with its causes (`{error:#}`), which
//! read alike: the tag starts it, or starts a cause after the names a caller
//! writes in front of it, and the path ends at its closing quote. The tags are
//! for programs: the window words each refusal in the writer's language.
//!
//! # Cancelling
//!
//! A replacement and a merge each have a point of no return: the moment just
//! before the project's place is written to, with every file it sets aside
//! already kept. A cancel asked for before it stops the operation there, with
//! the project as it was and nothing kept, and the operation ends
//! [`CANCELLED_TAG`], whatever answer it had reached (a file that changed meanwhile
//! included). From that point on a cancel changes nothing: the operation runs to its
//! end and says what it did, the project replaced or merged, or the refusal or the
//! failure that ended it. Such an error is marked so
//! (`common::long_operation::past_no_return`): a long operation that ends with it
//! is a failure, never a cancellation, cancel or not.

use crate::{
    CompareCopiesDto, CopyBaseKind, CopyComparisonDto, CopyRelation, ReplaceWithCopyDto,
    ReplaceWithCopyOutcome, ReplaceWithCopyResultDto,
};
use anyhow::{Context, Result, anyhow};
use common::long_operation::OperationProgress;
use skrib_format::disk_state::{DiskState, probe};
use skrib_format::lineage::{self, BaseKind, Outline, Relation};
use skrib_format::{SkribFormatError, SkribShape, WorkBundle};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use work_management::disk_baseline;
use work_management::folder_swap;

/// The phase reported while the two files are read.
pub const PHASE_READING: &str = "copies.reading";
/// The phase reported while the two states are compared.
pub const PHASE_COMPARING: &str = "copies.comparing";
/// The phase reported while the file about to be replaced is copied to safety.
pub const PHASE_SETTING_ASIDE: &str = "copies.setting_aside";
/// The phase reported while the incoming copy is put in place.
pub const PHASE_REPLACING: &str = "copies.replacing";

/// What the text of an error is when a replacement or a merge was cancelled before
/// its point of no return (see "Cancelling" above): nothing was written, and
/// nothing is kept. Also what an operation that only reads (a comparison, the
/// inspection of a staged copy) ends with when it was cancelled.
pub const CANCELLED_TAG: &str = "[copies-cancelled]";

/// What the text of an error of a replacement or a merge starts with when it was
/// cancelled before its point of no return, but an earlier replacement of the
/// project, interrupted, had been finished or undone first: this, then the
/// project's path. That earlier one is put right and stays so; nothing of this
/// one was done. The project is as the earlier replacement left it, which may
/// not be what it was when this one was asked for.
pub const CANCELLED_AFTER_RECOVERY_TAG: &str = "[copies-cancelled-after-recovery]";

/// [`CANCELLED_AFTER_RECOVERY_TAG`] when the cancel also left a copy kept aside that
/// is the only one left of the copy brought in (it is no longer where it was): this,
/// then the path of that copy. Both are true: the earlier replacement is put right,
/// and the copy is kept there.
pub const CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG: &str = "[copies-cancelled-after-recovery-kept-at]";

/// What the text of an error of [`replace`] or of a merge starts with when the file
/// (or folder) that was the project is no longer the one in place and the copy kept
/// of it is the only one left: this, then the path of that copy. The interface has
/// to name that file to the writer. It is always about the project's own previous
/// version, never about the copy brought in ([`INCOMING_KEPT_AT_TAG`]).
pub const KEPT_AT_TAG: &str = "[copies-kept-at]";

/// What the text of an error of a merge starts with when nothing was replaced (the
/// project is as it was) but the copy brought in is no longer where it came from, so
/// that the copy the merge kept of it before writing is the only one left: this, then
/// the path of that kept copy. Whatever stopped the merge (a cancel, a write that
/// failed, a folder held by another replacement) is the error's cause. The interface
/// has to name that file to the writer, and must not say the project changed.
pub const INCOMING_KEPT_AT_TAG: &str = "[copies-incoming-kept-at]";

/// What the text of an error starts with when the copy to bring in is the project's
/// own file: this, then its path.
pub const SAME_FILE_TAG: &str = "[copies-same-file]";

/// What the text of an error starts with when the copy to bring in is a folder an earlier
/// build left half written, where tags, statuses or other things may be attached to the
/// wrong items (`skrib_format::doubtful_links`): this, then, in the place of a path, the
/// reasons as the JSON a session holds of a folder open for reading
/// (`skrib_format::seal::Reason`), which the window words for both alike. Nothing was
/// done. Opened as a project, the copy can be checked, accepted and saved, then brought in.
pub const COPY_DOUBTFUL_TAG: &str = "[copies-doubtful]";

/// What the text of an error starts with when another replacement of the same project
/// folder, in this process or another, held it for longer than a replacement
/// waits: this, then the project's path. Nothing was done.
pub const BUSY_TAG: &str = "[copies-busy]";

/// What the text of an error starts with when an earlier replacement of the project folder
/// was interrupted and what it left cannot be put right without guessing:
/// this, then the path of the note it left. Nothing was done.
pub const IN_DOUBT_TAG: &str = "[copies-in-doubt]";

/// What the text of an error starts with when the project folder cannot be replaced as a
/// whole where it is (the place to keep the old version lies inside it, or
/// the folder cannot be renamed): this, then the project's path. Nothing was
/// done.
pub const CANNOT_SWAP_TAG: &str = "[copies-cannot-swap]";

/// What the text of an error starts with when the file to bring in lies inside the project
/// folder, which is replaced as a whole: this, then the file's path. Nothing
/// was done. Also what writing or removing a presence file says of a project path
/// that lies inside a project kept as a folder (`crate::staged`), where a presence
/// file never stands: this, then that path.
pub const INSIDE_TAG: &str = "[copies-inside-project]";

/// What the text of an error of bringing two together starts with when the copy brought
/// in could not be kept as it is with the versions set aside (a file in it
/// that cannot be read or copied, a full disk): this, then the copy's path.
/// Nothing was replaced.
pub const KEEP_FAILED_TAG: &str = "[copies-keep-failed]";

/// What the text of an error starts with when the caller gave no place where one is
/// required: where to keep the files a replacement or a merge sets aside, where to
/// write a copy, or the project a presence file stands beside (none, or a path with
/// no name to name it after). Nothing is followed; nothing was done.
pub const NO_PLACE_TAG: &str = "[copies-no-place]";

/// What the text of an error of bringing two together starts with when the caller's
/// answers do not pair up: `choice_keys` and `choices` are not as long as each
/// other. Nothing was done.
pub const UNPAIRED_ANSWERS_TAG: &str = "[copies-unpaired-answers]";

/// What the text of an error of bringing two together starts with when an answer the
/// caller sent is not one: not mine, other or both, or not one that conflict allows.
/// The conflict's key follows, as a JSON string. Nothing was done.
pub const NOT_AN_ANSWER_TAG: &str = "[copies-not-an-answer]";

/// What the text of an error of writing or removing a presence file starts with when
/// the device id the caller gave is not one (`skrib_format::presence::is_device_id`):
/// this, then what was given, as a JSON string. Nothing was done.
pub const NOT_A_DEVICE_TAG: &str = "[copies-not-a-device-id]";

/// What the text of an error starts with when the project is a file a sync service
/// keeps elsewhere and has not brought onto this computer: it cannot be read or
/// replaced until it is. The project's path follows. Nothing was done.
pub const NOT_ON_THIS_COMPUTER_TAG: &str = "[copies-not-on-this-computer]";

/// What the text of an error starts with when the project's own file (or folder)
/// cannot be read as a project: this, then the project's path. Said by a
/// comparison, a reading of what bringing two together would do, a reading of
/// one of its texts, a replacement and a merge. Nothing was done.
pub const PROJECT_UNREADABLE_TAG: &str = "[copies-project-unreadable]";

/// What the text of an error of a replacement or a merge starts with when the
/// project's file could not be kept, before anything was replaced, in the folder
/// versions are set aside in (a full disk, a folder nobody may write in): this,
/// then that folder's path. Nothing was replaced, and nothing is kept.
pub const SET_ASIDE_FAILED_TAG: &str = "[copies-set-aside-failed]";

/// What the text of an error of a replacement or a merge starts with when the
/// new project could not be written at the project's place (a full disk, a
/// folder nobody may write in) and nothing there changed: the write stopped
/// before its rename, or, for a project kept as a folder, the folder moved aside
/// was moved back whole once the new one could not take its place. This, then
/// the project's path. What was kept for it is let go.
pub const NOT_WRITTEN_TAG: &str = "[copies-not-written]";

/// What the text of an error starts with when this computer's working folder (the
/// scratch folder a project is unpacked into to be read, `skrib_format::scratch`)
/// could not be written: it could not be made, or what was unpacked into it could
/// not be (a full disk or quota, a folder nobody may write in). This, then the
/// folder scratch folders are made in. Said by a comparison, a reading of what
/// bringing two together would do, a reading of one of its texts, a replacement and
/// a merge, of either file. Neither file is at fault, and nothing was done.
pub const SCRATCH_FAILED_TAG: &str = "[copies-scratch-failed]";

/// What the text of an error starts with when a copy looked at in a staging folder
/// (`crate::staged::inspect`) holds more than a project is read up to
/// (`skrib_format::MAX_PROJECT_BYTES`): it is not copied to be looked at, and nothing
/// is said of it. This, then the path given.
pub const TOO_LARGE_TAG: &str = "[copies-too-large]";

/// The project at `path` cannot be read: [`PROJECT_UNREADABLE_TAG`], with what
/// the reading said as its cause.
pub(crate) fn read_project(path: &str) -> Result<WorkBundle> {
    read_project_until(path, &|| false)
}

/// [`read_project`], looking at `stop` while it reads (`read_bundle_until`). A read
/// that `stop` ended, or that this computer's scratch folder failed, is said as
/// such, never as a project that does not read.
pub(crate) fn read_project_until(path: &str, stop: &dyn Fn() -> bool) -> Result<WorkBundle> {
    skrib_format::read_bundle_until(path, stop).map_err(|e| {
        if stop() {
            return anyhow!("{CANCELLED_TAG}");
        }
        match e {
            SkribFormatError::Unreadable(inner) if is_scratch_failure(&inner) => {
                scratch_error(inner)
            }
            e => refused(
                PROJECT_UNREADABLE_TAG,
                path,
                format!("reading the project at '{path}': {e}"),
            ),
        }
    })
}

/// A failure of this computer's scratch folder: [`SCRATCH_FAILED_TAG`] with the
/// folder scratch folders are made in, what failed and what the system said as its
/// cause, and still told apart by its type ([`is_scratch_failure`]).
pub(crate) fn scratch_error(inner: anyhow::Error) -> anyhow::Error {
    let root = skrib_format::scratch::root();
    inner.context(common::refusal_tags::with_path(
        SCRATCH_FAILED_TAG,
        &root.to_string_lossy(),
    ))
}

/// A refusal told by `tag` alone, with nothing after it; `why` is its cause.
pub(crate) fn refused_alone(tag: &str, why: &str) -> anyhow::Error {
    anyhow::Error::msg(why.to_string()).context(tag.to_string())
}

/// A refusal told by `tag` about `path`, in the layout every tag here has: its text is
/// the tag, a space and the path as a JSON string (`common::refusal_tags::with_path`),
/// which nothing after it is read into; `why`, what led to
/// it, is its cause, said after it in `{error:#}`. The text read for the tag and the
/// path is the error's own (`{error}`), as a failed operation reports it
/// (`common::refusal_tags`).
pub(crate) fn refused(tag: &str, path: impl std::fmt::Display, why: String) -> anyhow::Error {
    anyhow::Error::msg(why).context(common::refusal_tags::with_path(tag, &path.to_string()))
}

/// A replacement of a project folder that could not begin, said by its tag
/// ([`BUSY_TAG`], [`IN_DOUBT_TAG`]) so the interface words it; any other
/// error as it is.
pub(crate) fn tag_swap(e: anyhow::Error) -> anyhow::Error {
    if let Some(busy) = e.downcast_ref::<folder_swap::Busy>() {
        return crate::copies::refused(BUSY_TAG, busy.project.display(), format!("{e:#}"));
    }
    // Its lock file was taken away while it was held: another program may be
    // replacing the same folder. Nothing was replaced; said as for a busy one.
    if let Some(lost) = e.downcast_ref::<folder_swap::LockLost>() {
        return crate::copies::refused(BUSY_TAG, lost.project.display(), format!("{e:#}"));
    }
    if let Some(doubt) = e.downcast_ref::<folder_swap::InDoubt>() {
        return crate::copies::refused(IN_DOUBT_TAG, doubt.note.display(), format!("{e:#}"));
    }
    e
}

/// Put right a replacement of the project at `target` that was interrupted,
/// before anything of it is read. One that cannot be put right without
/// guessing stops here, with nothing done ([`IN_DOUBT_TAG`]). One finished or
/// undone is a write at the project's place, told to `reach`: a cancel of this
/// operation does not undo it, and does not end it as if nothing had changed.
pub(crate) fn recover_first(target: &Path, reach: &NoReturn) -> Result<()> {
    let recovered = folder_swap::recover(target)
        .with_context(|| {
            format!(
                "putting right a replacement of '{}' that was interrupted",
                target.display()
            )
        })
        .map_err(tag_swap)?;
    match recovered {
        folder_swap::Recovered::InDoubt { note } => Err(crate::copies::refused(
            IN_DOUBT_TAG,
            note.display(),
            format!(
                "an earlier replacement of '{}' was interrupted and cannot be put right without guessing",
                target.display()
            ),
        )),
        folder_swap::Recovered::RolledBack | folder_swap::Recovered::Finished { .. } => {
            reach.put_right_at(target);
            Ok(())
        }
        folder_swap::Recovered::Nothing => Ok(()),
    }
}

/// Whether `a` and `b` name the same place on disk: a project's folder and its
/// `project.skrib` are one place, and links are resolved. Two paths of which
/// one does not exist are two places.
pub fn same_place(a: &Path, b: &Path) -> bool {
    let canonical = |p: &Path| {
        let project = skrib_format::canonical_project_path(&p.to_string_lossy());
        Path::new(&project).canonicalize()
    };
    match (canonical(a), canonical(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Why the other file gave no bundle.
pub(crate) enum Unread {
    NeedsNewerVersion,
    Unreadable,
    /// Not the file's doing: this computer's scratch folder failed, or the read was
    /// stopped. Or what it holds is doubtful ([`COPY_DOUBTFUL_TAG`]). An error, never an
    /// answer.
    Local(anyhow::Error),
}

/// Whether `e` is a failure of this computer's scratch folder
/// (`skrib_format::scratch::ScratchFailed`), not of the file read.
pub fn is_scratch_failure(e: &anyhow::Error) -> bool {
    e.chain()
        .any(|c| c.is::<skrib_format::scratch::ScratchFailed>())
}

/// The file that came from elsewhere, read as any project opened from elsewhere, to be
/// merged or put in place of the project: one with anything doubtful is refused.
pub(crate) fn read_other(path: &str) -> std::result::Result<WorkBundle, Unread> {
    let other = read_other_until(path, &|| false)?;
    if !matches!(
        skrib_format::detect_shape(path),
        Ok(SkribShape::ExplodedFolder)
    ) {
        return Ok(other);
    }
    let root = disk_baseline::folder_root(Path::new(path));
    let links = skrib_format::doubtful_links(&root, skrib_format::seal::read(&root).as_ref());
    if links.is_empty() {
        return Ok(other);
    }
    let reasons = serde_json::to_string(&[skrib_format::seal::Reason::Doubtful { links }]);
    Err(Unread::Local(refused(
        COPY_DOUBTFUL_TAG,
        reasons.unwrap_or_default(),
        format!("the folder '{path}' was left half written by an earlier version"),
    )))
}

/// [`read_other`], looking at `stop` while it reads.
pub(crate) fn read_other_until(
    path: &str,
    stop: &dyn Fn() -> bool,
) -> std::result::Result<WorkBundle, Unread> {
    match skrib_format::read_bundle_until(path, stop) {
        Ok(bundle) => Ok(bundle),
        Err(SkribFormatError::TooNew { .. }) => Err(Unread::NeedsNewerVersion),
        Err(_) if stop() => Err(Unread::Local(anyhow!("{CANCELLED_TAG}"))),
        Err(SkribFormatError::Unreadable(e)) if is_scratch_failure(&e) => {
            Err(Unread::Local(scratch_error(e)))
        }
        Err(e) => {
            eprintln!("skrib: the copy at '{path}' cannot be read: {e}");
            Err(Unread::Unreadable)
        }
    }
}

/// When the state `bundle` holds was first written, as the file itself says;
/// when it does not say (no record, or a record that stops before this state),
/// when the file at `path` was last written on this disk; empty when neither is
/// known.
fn saved_at(bundle: &WorkBundle, fp: &str, path: &Path) -> String {
    let recorded = bundle
        .lineage
        .record
        .as_ref()
        .filter(|r| r.head.fp == fp && !r.head.at.is_empty())
        .map(|r| r.head.at.clone());
    recorded
        .or_else(|| {
            disk_baseline::last_touched(path)
                .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339())
        })
        .unwrap_or_default()
}

/// The label of the last copy written from this file's line, or empty.
fn label_of(bundle: &WorkBundle) -> String {
    bundle
        .lineage
        .record
        .as_ref()
        .and_then(|r| r.shared.last())
        .map(|s| s.label.clone())
        .unwrap_or_default()
}

pub(crate) fn stop_if_cancelled(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err(anyhow!("{CANCELLED_TAG}"));
    }
    Ok(())
}

/// Whether an operation has gone past its point of no return (see
/// "Cancelling" above). Set once, just before the first write at the
/// project's place.
#[derive(Default)]
pub(crate) struct NoReturn {
    past: std::cell::Cell<bool>,
    /// The project an earlier, interrupted replacement was put right at, before
    /// anything of this one: a write at its place that a cancel does not undo.
    put_right: std::cell::RefCell<Option<String>>,
}

impl NoReturn {
    /// The operation is past its point of no return: a cancel no longer stops it.
    pub(crate) fn pass(&self) {
        self.past.set(true);
    }

    /// An earlier replacement of the project at `target`, interrupted, was
    /// finished or undone before this operation began ([`recover_first`]).
    pub(crate) fn put_right_at(&self, target: &Path) {
        *self.put_right.borrow_mut() = Some(target.display().to_string());
    }

    /// How the operation ends, given what it returned: before the point of no
    /// return a cancel asked for is what it ends with, since nothing of it was
    /// done; after it, what it returned, an error being marked as coming from
    /// there.
    ///
    /// A cancel before the point of no return does not say "nothing changed"
    /// when something did. An error that says where a copy is kept
    /// ([`KEPT_AT_TAG`], [`INCOMING_KEPT_AT_TAG`]) is told as it is. An earlier
    /// replacement put right first ends it [`CANCELLED_AFTER_RECOVERY_TAG`], told as
    /// it is, never as a bare cancellation; with the copy brought in kept aside
    /// ([`INCOMING_KEPT_AT_TAG`]), [`CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG`], which
    /// says both.
    pub(crate) fn ended<T>(&self, result: Result<T>, cancel: &AtomicBool) -> Result<T> {
        let past = self.past.get();
        let cancelled = cancel.load(Ordering::Relaxed);
        let put_right = self.put_right.borrow().clone();
        // What stays on disk is always said first: a copy kept that is now the
        // only one of a file is no cancellation, cancel or not.
        let (kept_at, incoming_kept_at) = match &result {
            Err(e) => {
                let said = e.to_string();
                (
                    common::refusal_tags::path_after(&said, KEPT_AT_TAG),
                    common::refusal_tags::path_after(&said, INCOMING_KEPT_AT_TAG),
                )
            }
            Ok(_) => (None, None),
        };
        // Only of the copy brought in: this tag's sentence names that copy.
        if let (Some(kept), Some(target), false, true) =
            (&incoming_kept_at, &put_right, past, cancelled)
        {
            let cause = result.err().map(|e| format!("{e:#}")).unwrap_or_default();
            return Err(common::long_operation::past_no_return(refused(
                CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG,
                kept,
                format!(
                    "an earlier replacement of '{target}' that had been interrupted was put right, then this one was cancelled, and the copy brought in is kept at '{kept}' ({cause})"
                ),
            )));
        }
        match result {
            Err(e) if kept_at.is_some() || incoming_kept_at.is_some() => {
                Err(common::long_operation::past_no_return(e))
            }
            Ok(_) | Err(_) if !past && cancelled && put_right.is_some() => {
                let target = put_right.clone().unwrap_or_default();
                Err(common::long_operation::past_no_return(refused(
                    CANCELLED_AFTER_RECOVERY_TAG,
                    &target,
                    format!(
                        "an earlier replacement of '{target}' that had been interrupted was put right, then this one was cancelled"
                    ),
                )))
            }
            Ok(_) if !past && cancelled => Err(anyhow!("{CANCELLED_TAG}")),
            Err(e) if past => Err(common::long_operation::past_no_return(e)),
            other => other,
        }
    }
}

/// How the project file at `dto.mine_path` and the one at `dto.other_path` stand
/// to each other. Reads both, writes nothing.
///
/// The file at `mine_path` is the writer's own: failing to read it is an error.
/// The other one failing to read is the answer `OtherUnreadable` or
/// `OtherNeedsNewerVersion`, with only the writer's side filled in.
pub fn compare(
    dto: &CompareCopiesDto,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
) -> Result<CopyComparisonDto> {
    progress(OperationProgress::new(5.0, Some(PHASE_READING.to_string())));
    folder_swap::recover_quietly(Path::new(&dto.mine_path));
    let stop = || cancel.load(Ordering::Relaxed);
    let mine = read_project_until(&dto.mine_path, &stop)?;
    let mine_fp = lineage::state_fingerprint(&mine);
    let mut out = CopyComparisonDto {
        mine_title: mine.manifest.work.title.clone(),
        mine_saved_at: saved_at(&mine, &mine_fp, Path::new(&dto.mine_path)),
        mine_label: label_of(&mine),
        mine_fp: mine_fp.clone(),
        ..Default::default()
    };
    stop_if_cancelled(cancel)?;

    progress(OperationProgress::new(
        45.0,
        Some(PHASE_READING.to_string()),
    ));
    let other = match read_other_until(&dto.other_path, &stop) {
        Ok(other) => other,
        Err(Unread::Local(e)) => return Err(e),
        Err(Unread::NeedsNewerVersion) => {
            out.relation = CopyRelation::OtherNeedsNewerVersion;
            return Ok(out);
        }
        Err(Unread::Unreadable) => {
            out.relation = CopyRelation::OtherUnreadable;
            return Ok(out);
        }
    };
    let other_fp = lineage::state_fingerprint(&other);
    out.other_title = other.manifest.work.title.clone();
    out.other_saved_at = saved_at(&other, &other_fp, Path::new(&dto.other_path));
    out.other_label = label_of(&other);
    out.other_fp = other_fp.clone();
    stop_if_cancelled(cancel)?;

    progress(OperationProgress::new(
        85.0,
        Some(PHASE_COMPARING.to_string()),
    ));
    let related = lineage::relate(
        &lineage::Copy::of(&mine, &mine_fp),
        &lineage::Copy::of(&other, &other_fp),
    );
    out.relation = match related.relation {
        Relation::Identical => CopyRelation::Identical,
        Relation::OtherIsNewer => CopyRelation::OtherIsNewer,
        Relation::MineIsNewer => CopyRelation::MineIsNewer,
        Relation::BothChanged => CopyRelation::BothChanged,
        Relation::NoCommonState => CopyRelation::NoCommonState,
        Relation::DifferentProject => CopyRelation::DifferentProject,
    };

    let count = |of: &Outline, against: &Outline| {
        let d = of.differences(against);
        (d.texts, d.items)
    };
    match related.relation {
        Relation::Identical | Relation::DifferentProject => {}
        Relation::OtherIsNewer => {
            (out.other_texts_changed, out.other_items_changed) =
                count(&Outline::of(&other), &Outline::of(&mine));
        }
        Relation::MineIsNewer => {
            (out.mine_texts_changed, out.mine_items_changed) =
                count(&Outline::of(&mine), &Outline::of(&other));
        }
        Relation::BothChanged | Relation::NoCommonState => {
            let base = lineage::base(&mine, &mine_fp, &other, &other_fp);
            out.base_kind = match base.kind {
                BaseKind::Snapshot => CopyBaseKind::Snapshot,
                BaseKind::TextHistory => CopyBaseKind::TextHistory,
                BaseKind::None => CopyBaseKind::None,
            };
            // When the copy both went on from was written: the mark is in the
            // copy, and in whatever was saved from it since.
            if let Some(common) = related.common.as_ref().or(base.newest_common.as_ref()) {
                out.since = [&mine, &other]
                    .into_iter()
                    .filter_map(|b| b.lineage.record.as_ref())
                    .filter_map(|r| r.shared_mark(&common.fp))
                    .map(|s| s.at.clone())
                    .find(|at| !at.is_empty())
                    .unwrap_or_default();
            }
            let (m, o) = (Outline::of(&mine), Outline::of(&other));
            match &base.snapshot {
                Some(snapshot) => {
                    let b = Outline::of_snapshot(&snapshot.snapshot);
                    (out.mine_texts_changed, out.mine_items_changed) = count(&m, &b);
                    (out.other_texts_changed, out.other_items_changed) = count(&o, &b);
                }
                None => {
                    (out.mine_texts_changed, out.mine_items_changed) = count(&m, &o);
                    (out.other_texts_changed, out.other_items_changed) = count(&o, &m);
                }
            }
        }
    }
    Ok(out)
}

/// Put the copy at `dto.incoming_path` in place of the project at
/// `dto.target_path`, a single file nobody has open.
///
/// In order, and each step only if the one before held:
///
/// 1. the target is a single file, the one `dto.replace` names when it names
///    one, and holds the state `dto.mine_fp`;
/// 2. the incoming copy reads, holds the state `dto.other_fp`, and is the same
///    project;
/// 3. the target is copied, byte for byte, into `dto.aside_dir`, and the copy is
///    checked against the digest taken in step 1;
/// 4. the incoming project is put beside the target and renamed over it, under
///    the path's lock, only if the target is still the file of step 1;
/// 5. the file now in place is read back and must hold the state
///    `dto.other_fp`.
///
/// A file put in place as it is whose record says it was written as a copy
/// reaches the target with that record saying it is the project, and nothing
/// else in it touched: the record is settled in the file beside the target,
/// which is read back before the one rename of step 4 (see
/// [`place_as_the_project`]). No stop can leave the copy's bytes at the
/// project's place still saying they are the copy.
///
/// Up to step 4 nothing has been written at the target, and step 4 is one
/// rename: the target is either the file it was or the whole incoming project.
/// Step 4 is the point of no return (see "Cancelling" above): a cancel asked
/// for before it ends the replacement [`CANCELLED_TAG`] with nothing kept, one
/// asked for after it changes nothing.
///
/// What is put in place is **the incoming file itself, byte for byte**, when it
/// is an ordinary single-file project whose record already names the state it
/// holds: nothing of it goes through this build's reading, so whatever a later
/// build wrote into it that this one does not know stays in it. The incoming
/// project is rewritten as an ordinary single-file project only when the file
/// cannot stand as it is: a backup, a project kept as a folder, or a file whose
/// record is missing or stops short of its state (a build that keeps no record
/// saved it last, so there is nothing later in it to lose). A file in a later
/// format than this build reads never gets this far: step 2 answers
/// `OtherNeedsNewerVersion`.
///
/// The copy kept in step 3 is removed only when the target is still, for
/// certain, the file it is a copy of. A write that failed after its rename, or a
/// target somebody else replaced meanwhile, leaves it where it is, and the
/// result or the error says where.
pub fn replace(
    dto: &ReplaceWithCopyDto,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
) -> Result<ReplaceWithCopyResultDto> {
    let reach = NoReturn::default();
    let result = replace_with(
        dto,
        progress,
        cancel,
        &|place| place(),
        &mut |_| Ok(()),
        &reach,
    );
    reach.ended(result, cancel)
}

/// [`replace`] of a project kept as a folder, telling `at` each step of the
/// swap as it is reached. For tests, which stop it there.
#[doc(hidden)]
pub fn replace_stepping(
    dto: &ReplaceWithCopyDto,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
    at: &mut dyn FnMut(folder_swap::Step) -> Result<()>,
) -> Result<ReplaceWithCopyResultDto> {
    let reach = NoReturn::default();
    let result = replace_with(dto, progress, cancel, &|place| place(), at, &reach);
    reach.ended(result, cancel)
}

/// The placing of the incoming project, step 4 of [`replace`], as
/// [`replace_through`] hands it over.
#[doc(hidden)]
pub type Placing<'a> = dyn FnMut() -> Result<()> + 'a;

/// [`replace`], with step 4 run through `around`: it is handed the placing of
/// the incoming project and returns what `replace` is to take for its result.
/// For tests, which cannot otherwise make a write fail on one side or the other
/// of its rename.
#[doc(hidden)]
pub fn replace_through(
    dto: &ReplaceWithCopyDto,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
    around: &dyn Fn(&mut Placing<'_>) -> Result<()>,
) -> Result<ReplaceWithCopyResultDto> {
    let reach = NoReturn::default();
    let result = replace_with(dto, progress, cancel, around, &mut |_| Ok(()), &reach);
    reach.ended(result, cancel)
}

fn replace_with(
    dto: &ReplaceWithCopyDto,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
    around: &dyn Fn(&mut Placing<'_>) -> Result<()>,
    at: &mut dyn FnMut(folder_swap::Step) -> Result<()>,
    reach: &NoReturn,
) -> Result<ReplaceWithCopyResultDto> {
    let outcome = |outcome| ReplaceWithCopyResultDto {
        outcome,
        set_aside_path: String::new(),
    };
    let target = Path::new(&dto.target_path);
    let incoming = Path::new(&dto.incoming_path);
    if dto.aside_dir.is_empty() {
        return Err(refused_alone(
            NO_PLACE_TAG,
            "no place was given to keep the replaced file",
        ));
    }
    if same_place(target, incoming) {
        return Err(anyhow::Error::msg(common::refusal_tags::with_path(
            SAME_FILE_TAG,
            &target.display().to_string(),
        )));
    }

    progress(OperationProgress::new(5.0, Some(PHASE_READING.to_string())));
    // 1. The target, and the one file, or the one folder, this may replace.
    recover_first(target, reach)?;
    let mut folder = None;
    let digest = match probe(target)
        .with_context(|| format!("looking at the project at '{}'", target.display()))?
    {
        DiskState::Missing => return Ok(outcome(ReplaceWithCopyOutcome::TargetMissing)),
        DiskState::Folder => {
            let root = disk_baseline::folder_root(target);
            folder = Some(
                skrib_format::folder_state::Listing::scan(&root)
                    .with_context(|| format!("looking at the folder '{}'", root.display()))?,
            );
            String::new()
        }
        DiskState::NotDownloaded => {
            return Err(refused(
                NOT_ON_THIS_COMPUTER_TAG,
                target.display(),
                format!(
                    "the project at '{}' is not on this computer",
                    target.display()
                ),
            ));
        }
        DiskState::File { digest, .. } => digest,
    };
    if folder.is_none() && !dto.replace.is_empty() && dto.replace != digest {
        return Ok(outcome(ReplaceWithCopyOutcome::MineChanged));
    }
    let mine = read_project(&dto.target_path)?;
    if lineage::state_fingerprint(&mine) != dto.mine_fp {
        return Ok(outcome(ReplaceWithCopyOutcome::MineChanged));
    }
    // A folder is replaced as a whole, and only one that is whole.
    let baseline = match folder {
        None => None,
        Some(listing) => {
            if crate::merging::inside(incoming, target) {
                return Err(crate::copies::refused(
                    INSIDE_TAG,
                    incoming.display(),
                    format!(
                        "the copy at '{}' lies inside the folder of the project, which is replaced as a whole: move the copy out of it first",
                        incoming.display()
                    ),
                ));
            }
            if let Some(why) = folder_swap::cannot_swap(target, Path::new(&dto.aside_dir)) {
                return Err(crate::copies::refused(
                    CANNOT_SWAP_TAG,
                    target.display(),
                    format!(
                        "the project folder '{}' cannot be replaced as a whole: {why}",
                        target.display()
                    ),
                ));
            }
            match folder_swap::whole(target, &mine, listing) {
                Ok(baseline) => Some(baseline),
                Err(e) if e.downcast_ref::<folder_swap::NotWhole>().is_some() => {
                    return Ok(outcome(ReplaceWithCopyOutcome::TargetFolderNotWhole));
                }
                Err(e) => return Err(e),
            }
        }
    };
    // The bundle was read after the digest was taken: a file that changed between
    // the two is no longer the one this may replace, and step 4 finds that out.
    stop_if_cancelled(cancel)?;

    progress(OperationProgress::new(
        30.0,
        Some(PHASE_READING.to_string()),
    ));
    // 2. The incoming copy. Its digest is taken before it is read, as the
    // target's was: the bytes put in place in step 4 must be these.
    let incoming_digest = match probe(incoming) {
        Ok(DiskState::File { digest, .. })
            if matches!(
                skrib_format::detect_shape(&dto.incoming_path),
                Ok(SkribShape::ZipFile)
            ) =>
        {
            Some(digest)
        }
        _ => None,
    };
    let mut other = match read_other(&dto.incoming_path) {
        Ok(other) => other,
        // This computer's failure, not the file's: an error, never an answer.
        Err(Unread::Local(e)) => return Err(e),
        Err(Unread::NeedsNewerVersion) => {
            return Ok(outcome(ReplaceWithCopyOutcome::OtherNeedsNewerVersion));
        }
        Err(Unread::Unreadable) => return Ok(outcome(ReplaceWithCopyOutcome::OtherUnreadable)),
    };
    if lineage::state_fingerprint(&other) != dto.other_fp {
        return Ok(outcome(ReplaceWithCopyOutcome::OtherChanged));
    }
    let unique_id = mine.manifest.work.unique_id.clone();
    if unique_id.is_empty() || other.manifest.work.unique_id != unique_id {
        return Ok(outcome(ReplaceWithCopyOutcome::DifferentProject));
    }
    drop(mine);
    // The file as it is, when it can stand as the project: see the doc above.
    let as_it_is = incoming_digest
        .filter(|_| baseline.is_none() && stands_as_the_project(&other, &dto.other_fp));
    if as_it_is.is_none() {
        // What comes in is the project, whatever the copy was kept as. None of
        // this is part of the state: the name checked above stays the name of
        // what is written.
        other.manifest.kind = skrib_format::BundleKind::Regular;
        other.manifest.backup_of = None;
        other.manifest.backup_created_at = None;
        other.manifest.shape = match baseline {
            None => skrib_format::ShapeTag::Zip,
            Some(_) => skrib_format::ShapeTag::Folder,
        };
        // A copy last written by a build that keeps no record has a record that
        // stops one state short or more, or none: the write names the state it puts
        // down, as one found (`Lineage::stamp`).
        other.lineage.stamp(&dto.other_fp, "");
        // What is written at the project's place is the project: see
        // `place_as_the_project`.
        if let Some(record) = &mut other.lineage.record {
            record.settle_as_the_project();
        }
    }
    stop_if_cancelled(cancel)?;

    if let Some(baseline) = &baseline {
        // 3. and 4. for a folder: the new project is written as a folder
        // beside the one in place and read back, the two change places under
        // the path's lock, and the folder that was in place is what is kept.
        progress(OperationProgress::new(
            60.0,
            Some(PHASE_REPLACING.to_string()),
        ));
        // The point of no return: the swap writes beside the project, then in
        // its place.
        reach.pass();
        let swapped = folder_swap::swap_through(
            &folder_swap::Swap {
                target,
                bundle: &other,
                state: &dto.other_fp,
                was: &dto.mine_fp,
                baseline,
                aside_dir: Path::new(&dto.aside_dir),
            },
            at,
        );
        let kept = match swapped {
            Ok(swapped) => swapped.kept_old,
            // Stopped half way: the next look at the project finishes it or
            // puts the folder back. Not "nothing was replaced".
            Err(e) if e.downcast_ref::<folder_swap::Unfinished>().is_some() => {
                let old = e
                    .downcast_ref::<folder_swap::Unfinished>()
                    .map(|u| u.old.clone())
                    .unwrap_or_default();
                return Err(crate::copies::refused(
                    KEPT_AT_TAG,
                    old.display(),
                    format!(
                        "the copy was not put in place of '{}' ({e:#})",
                        target.display()
                    ),
                ));
            }
            Err(e) if e.downcast_ref::<disk_baseline::Refused>().is_some() => {
                return Ok(outcome(ReplaceWithCopyOutcome::MineChanged));
            }
            // Only a test raises this, from the step it is given, to stop the swap
            // as a power cut would (`folder_swap::Interrupted`): outside tests the
            // step does nothing, and no notice is ever worded from it.
            Err(e) if e.downcast_ref::<folder_swap::Interrupted>().is_some() => return Err(e),
            // The reason in the message itself: it is all the writer is
            // shown.
            Err(e)
                if e.downcast_ref::<folder_swap::Busy>().is_some()
                    || e.downcast_ref::<folder_swap::LockLost>().is_some()
                    || e.downcast_ref::<folder_swap::InDoubt>().is_some() =>
            {
                return Err(tag_swap(e));
            }
            Err(e) => {
                return Err(crate::copies::refused(
                    NOT_WRITTEN_TAG,
                    target.display(),
                    format!(
                        "the copy was not put in place of '{}': {e:#}",
                        target.display()
                    ),
                ));
            }
        };
        progress(OperationProgress::new(
            90.0,
            Some(PHASE_REPLACING.to_string()),
        ));
        // 5.
        return match skrib_format::read_bundle(&dto.target_path)
            .map(|b| lineage::state_fingerprint(&b))
        {
            Ok(fp) if fp == dto.other_fp => Ok(ReplaceWithCopyResultDto {
                outcome: ReplaceWithCopyOutcome::Replaced,
                set_aside_path: kept.to_string_lossy().into_owned(),
            }),
            Ok(_) => Err(crate::copies::refused(
                KEPT_AT_TAG,
                kept.display(),
                format!(
                    "the project written at '{}' does not read back as the copy",
                    target.display()
                ),
            )),
            Err(e) => Err(crate::copies::refused(
                KEPT_AT_TAG,
                kept.display(),
                format!(
                    "the project written at '{}' does not read back ({e})",
                    target.display()
                ),
            )),
        };
    }

    progress(OperationProgress::new(
        55.0,
        Some(PHASE_SETTING_ASIDE.to_string()),
    ));
    // 3. The file about to be replaced, kept as it is. `set_aside` hashes what it
    // copies and keeps nothing that is not the file of step 1.
    let kept = match disk_baseline::set_aside(target, Path::new(&dto.aside_dir), &digest) {
        Ok(kept) => kept,
        Err(e) => {
            return match probe(target) {
                Ok(DiskState::File { digest: now, .. }) if now == digest => Err(refused(
                    SET_ASIDE_FAILED_TAG,
                    &dto.aside_dir,
                    format!(
                        "keeping '{}' in '{}' before it is replaced: {e:#}",
                        target.display(),
                        dto.aside_dir
                    ),
                )),
                _ => Ok(outcome(ReplaceWithCopyOutcome::MineChanged)),
            };
        }
    };
    let forget_kept = || {
        let _ = std::fs::remove_file(disk_baseline::origin_sidecar(&kept));
        let _ = std::fs::remove_file(&kept);
    };
    let kept_path = kept.to_string_lossy().into_owned();
    // The last moment a cancel stops it: what was kept is let go, and the
    // project is as it was.
    if let Err(e) = stop_if_cancelled(cancel) {
        forget_kept();
        return Err(e);
    }
    reach.pass();

    progress(OperationProgress::new(
        70.0,
        Some(PHASE_REPLACING.to_string()),
    ));
    // 4. One write at a time at the target, and the rename only over the file
    // that was read, compared and copied to safety.
    let expect = disk_baseline::Expect::File(digest.clone());
    let written = {
        let lock = disk_baseline::lock(target);
        let _writing = disk_baseline::guard(&lock);
        let mut last_look =
            || disk_baseline::check_against(&expect, target, "").map_err(anyhow::Error::new);
        around(&mut || match &as_it_is {
            Some(incoming_digest) => place_as_the_project(
                incoming,
                target,
                incoming_digest,
                &dto.other_fp,
                &mut last_look,
            ),
            None => skrib_format::write_bundle_checked(
                &dto.target_path,
                SkribShape::ZipFile,
                &other,
                &mut last_look,
            )
            .map(|_| ()),
        })
    };
    drop(other);
    // A write that failed says nothing of where it failed: before its rename,
    // with the target untouched, or after it (the folder could not be synced),
    // with the incoming project in place. The target says.
    let failed = match written {
        Ok(()) => None,
        Err(e) => {
            if after_failed_write(target, &digest) == Kept::Forget {
                // Nothing was replaced, so the copy kept of the target is a copy
                // of a file that is still there.
                forget_kept();
                if e.downcast_ref::<disk_baseline::Refused>().is_some() {
                    return Ok(outcome(ReplaceWithCopyOutcome::MineChanged));
                }
                if e.downcast_ref::<skrib_format::SourceChanged>().is_some() {
                    return Ok(outcome(ReplaceWithCopyOutcome::OtherChanged));
                }
                return Err(refused(
                    NOT_WRITTEN_TAG,
                    target.display(),
                    format!("writing the copy in place of '{}': {e:#}", target.display()),
                ));
            }
            if e.downcast_ref::<disk_baseline::Refused>().is_some() {
                // The last look refused: somebody else replaced the target, and
                // the copy kept is now the only one of the file that was there.
                return Ok(ReplaceWithCopyResultDto {
                    outcome: ReplaceWithCopyOutcome::MineChanged,
                    set_aside_path: kept_path,
                });
            }
            Some(e)
        }
    };

    progress(OperationProgress::new(
        90.0,
        Some(PHASE_REPLACING.to_string()),
    ));
    // 5. What is in place now, read as the next open will read it.
    let in_place = skrib_format::read_bundle(&dto.target_path)
        .map(|b| lineage::state_fingerprint(&b))
        .map_err(|e| anyhow!("{e}"));
    match (in_place, failed) {
        (Ok(fp), failed) if fp == dto.other_fp => {
            if let Some(e) = failed {
                // The copy is in place and reads; what failed came after the
                // rename.
                eprintln!(
                    "skrib: the copy is in place at '{}', after: {e:#}",
                    target.display()
                );
            }
            Ok(ReplaceWithCopyResultDto {
                outcome: ReplaceWithCopyOutcome::Replaced,
                set_aside_path: kept_path,
            })
        }
        // The tag, then the path as a JSON string, whatever the error under it says
        // (`refused`): the interface reads the path from there.
        (_, Some(e)) => Err(crate::copies::refused(
            KEPT_AT_TAG,
            kept.display(),
            format!(
                "writing the copy in place of '{}' failed ({e:#}), and the file there is no longer the one it was",
                target.display()
            ),
        )),
        (Ok(_), None) => Err(crate::copies::refused(
            KEPT_AT_TAG,
            kept.display(),
            format!(
                "the project written at '{}' does not read back as the copy",
                target.display()
            ),
        )),
        (Err(e), None) => Err(crate::copies::refused(
            KEPT_AT_TAG,
            kept.display(),
            format!(
                "the project written at '{}' does not read back ({e:#})",
                target.display()
            ),
        )),
    }
}

/// Step 4 of [`replace`] for a file put in place as it is: the incoming file at
/// `incoming` (digest `digest`, state `fp`) goes to `target` byte for byte, but
/// for its record, which stops saying it was written as a copy.
///
/// A copy says so in its record, and the record came with its bytes. Left
/// there, the project would read as a copy of itself for as long as no copy is
/// written from it, and the next copy brought back would be paired with
/// whichever other file of the project does not say so. Clearing it at the next
/// save cannot work: the copy still out there is saved too, and is still the
/// copy. What makes this file the project is being put in the project's place,
/// which is known here and nowhere else; so the record is settled in the file
/// that is renamed there (`skrib_format::place_file_as_the_project_checked`),
/// and the file at the project's place is never the copy's bytes unsettled,
/// whenever the replacement stops.
///
/// The file about to be renamed is read back first and must hold the state
/// `fp`, with a record that names it and does not say it is a copy.
fn place_as_the_project(
    incoming: &Path,
    target: &Path,
    digest: &str,
    fp: &str,
    last_look: &mut dyn FnMut() -> Result<()>,
) -> Result<()> {
    skrib_format::place_file_as_the_project_checked(
        incoming,
        target,
        digest,
        &mut |new| {
            let bundle =
                skrib_format::read_bundle(&new.to_string_lossy()).map_err(|e| anyhow!("{e}"))?;
            anyhow::ensure!(
                lineage::state_fingerprint(&bundle) == fp,
                "the file with its record settled does not read as the copy"
            );
            anyhow::ensure!(
                bundle
                    .lineage
                    .record
                    .as_ref()
                    .is_some_and(|record| record.head.fp == fp && !record.is_copy()),
                "the file with its record settled does not carry that record"
            );
            Ok(())
        },
        last_look,
    )
    .map(|_| ())
}

/// Whether the incoming file can be put in place as it is: an ordinary project
/// (not a backup), whose record names the state `fp` the file holds. The caller
/// has already found it to be a single file.
fn stands_as_the_project(other: &WorkBundle, fp: &str) -> bool {
    other.manifest.kind == skrib_format::BundleKind::Regular
        && other.manifest.backup_of.is_none()
        && other
            .lineage
            .record
            .as_ref()
            .is_some_and(|record| record.head.fp == fp)
}

/// What becomes of the copy kept of the target when the write that was to
/// replace it failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kept {
    /// The target is still the file the copy was taken of: the copy is one too
    /// many.
    Forget,
    /// The target is another file, is gone, or cannot be looked at: the copy
    /// may be the only one left of what was there.
    Keep,
}

fn after_failed_write(target: &Path, digest: &str) -> Kept {
    match probe(target) {
        Ok(DiskState::File { digest: now, .. }) if now == digest => Kept::Forget,
        _ => Kept::Keep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A replacement that could not begin because another one held the
    /// folder, or because an earlier one is in doubt, is said by the tag the
    /// interface words, then the path it names as a JSON string; what led to it is
    /// its cause.
    #[test]
    fn a_replacement_that_could_not_begin_is_said_by_its_tag() {
        let busy = tag_swap(
            anyhow::Error::new(folder_swap::Busy {
                project: "/books/Novel".into(),
            })
            .context("putting right a replacement"),
        );
        assert_eq!(
            busy.to_string(),
            common::refusal_tags::with_path(BUSY_TAG, "/books/Novel")
        );
        assert_eq!(
            common::refusal_tags::path_after(&format!("{busy:#}"), BUSY_TAG).as_deref(),
            Some("/books/Novel")
        );
        assert!(
            format!("{busy:#}").contains("putting right a replacement"),
            "{busy:#}"
        );
        let doubt = tag_swap(anyhow::Error::new(folder_swap::InDoubt {
            note: "/books/.~skrib-swap-Novel.json".into(),
        }))
        .to_string();
        assert_eq!(
            doubt,
            common::refusal_tags::with_path(IN_DOUBT_TAG, "/books/.~skrib-swap-Novel.json")
        );
        let other = tag_swap(anyhow!("a disk error")).to_string();
        assert_eq!(other, "a disk error");
    }

    /// Every tag of this crate is a name in square brackets, read where a cause
    /// starts: a refusal said with one is read back as that one alone, the path after
    /// it whole, whatever the path spells.
    #[test]
    fn every_tag_is_read_back_from_its_own_refusal() {
        use crate::use_cases::write_shared_copy_uc::*;
        let tags = [
            CANCELLED_TAG,
            CANCELLED_AFTER_RECOVERY_TAG,
            CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG,
            KEPT_AT_TAG,
            INCOMING_KEPT_AT_TAG,
            COPY_DOUBTFUL_TAG,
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
            NOT_A_DEVICE_TAG,
            COPY_TARGET_CHANGED_TAG,
            COPY_ONTO_PROJECT_TAG,
            COPY_ONTO_FOLDER_TAG,
            COPY_NOT_SAVED_TAG,
            COPY_OF_BACKUP_TAG,
            COPY_SOURCE_NOT_SAVED_TAG,
            COPY_NOT_WRITTEN_TAG,
            PROJECT_UNREADABLE_TAG,
            SET_ASIDE_FAILED_TAG,
            NOT_WRITTEN_TAG,
        ];
        let path = "/home/tav/a: [copies-busy] b";
        for tag in tags {
            assert!(tag.starts_with('[') && tag.ends_with(']'), "{tag}");
            let own = common::refusal_tags::with_path(tag, path);
            for said in [own.clone(), format!("{own}: the cause: its cause")] {
                for other in tags {
                    let read = common::refusal_tags::path_after(&said, other);
                    assert_eq!(
                        read.as_deref(),
                        (other == tag).then_some(path),
                        "{tag} read as {other}"
                    );
                }
            }
        }
    }

    /// A cancel before the point of no return that still leaves a copy on disk
    /// (the one brought in vanished meanwhile, so what was kept of it is the
    /// only one left) is told with where that copy is, never as a bare
    /// cancellation, whose text nobody reads. A plain cancel stays one.
    #[test]
    fn a_cancel_that_leaves_a_kept_copy_says_where_it_is() {
        let cancel = AtomicBool::new(true);
        let reach = NoReturn::default();
        for tag in [INCOMING_KEPT_AT_TAG, KEPT_AT_TAG] {
            let kept = refused(tag, "/aside/copy (set aside).skrib", "gone".into());
            let ended = reach.ended::<()>(Err(kept), &cancel).unwrap_err();
            assert!(common::long_operation::is_past_no_return(&ended), "{tag}");
            assert_eq!(
                common::refusal_tags::path_after(&ended.to_string(), tag).as_deref(),
                Some("/aside/copy (set aside).skrib"),
                "{tag}"
            );
        }
        let plain = reach
            .ended::<()>(Err(anyhow!("{CANCELLED_TAG}")), &cancel)
            .unwrap_err();
        assert!(!common::long_operation::is_past_no_return(&plain));
    }

    /// A cancel after an earlier replacement was put right, that also leaves the
    /// only copy of the file brought in kept aside, says both: the earlier one
    /// put right, and where that copy is. Where a copy is kept is never hidden.
    #[test]
    fn a_cancel_after_recovery_that_leaves_a_kept_copy_says_both() {
        let cancel = AtomicBool::new(true);
        let reach = NoReturn::default();
        reach.put_right_at(Path::new("/books/Novel"));
        let kept = refused(
            INCOMING_KEPT_AT_TAG,
            "/aside/copy (set aside).skrib",
            "gone".into(),
        );
        let ended = reach.ended::<()>(Err(kept), &cancel).unwrap_err();
        assert!(common::long_operation::is_past_no_return(&ended));
        assert_eq!(
            common::refusal_tags::path_after(
                &ended.to_string(),
                CANCELLED_AFTER_RECOVERY_KEPT_AT_TAG
            )
            .as_deref(),
            Some("/aside/copy (set aside).skrib")
        );
        // A kept copy of the file that was the project is not the copy brought
        // in, and is never said to be: it is told as it is.
        let mine = refused(KEPT_AT_TAG, "/aside/Novel (set aside).skrib", "gone".into());
        let ended = reach.ended::<()>(Err(mine), &cancel).unwrap_err();
        assert!(common::long_operation::is_past_no_return(&ended));
        assert_eq!(
            common::refusal_tags::path_after(&ended.to_string(), KEPT_AT_TAG).as_deref(),
            Some("/aside/Novel (set aside).skrib")
        );
        // Without a kept copy, the recovery alone.
        let plain = reach
            .ended::<()>(Err(anyhow!("{CANCELLED_TAG}")), &cancel)
            .unwrap_err();
        assert!(common::refusal_tags::opens(
            &plain.to_string(),
            CANCELLED_AFTER_RECOVERY_TAG
        ));
    }

    #[test]
    fn the_kept_copy_is_forgotten_only_over_the_very_file_it_is_a_copy_of() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Novel.skrib");
        std::fs::write(&target, b"the file that was there").unwrap();
        let Ok(DiskState::File { digest, .. }) = probe(&target) else {
            panic!("a file")
        };
        assert_eq!(after_failed_write(&target, &digest), Kept::Forget);
        std::fs::write(&target, b"another file").unwrap();
        assert_eq!(after_failed_write(&target, &digest), Kept::Keep);
        std::fs::remove_file(&target).unwrap();
        assert_eq!(after_failed_write(&target, &digest), Kept::Keep);
        std::fs::create_dir(&target).unwrap();
        assert_eq!(after_failed_write(&target, &digest), Kept::Keep);
    }
}
