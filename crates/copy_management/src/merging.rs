// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! Two files of one project that both changed, brought together: what that
//! would do ([`analyze`]), one text of it side by side ([`row_texts`]), and
//! doing it ([`apply`]).
//!
//! All three work on files, like [`crate::copies`], and the merge itself is
//! `project_merge`'s: this module reads the two files, hands them over, and
//! writes what comes back. The plan the writer reads and the project that is
//! written come from the same computation. [`apply`] makes the plan again from
//! the files as they are when it runs, and writes only if it is the plan the
//! writer answered: a save or a sync service may have changed either file
//! since.
//!
//! Nothing is written at the project's place before both files have been
//! copied, byte for byte, to the folder versions are set aside in, and the
//! project is then replaced in one rename, over the very file that was read.
//! A merge stopped at any point before that rename leaves the project as it
//! was; after it, the project is the merged one, whole.
//!
//! A project kept as a folder is replaced as a whole too: the merged project
//! is written as a folder beside it, read back, and put in its place by two
//! renames, the folder that was there going to where versions are set aside
//! (`work_management::folder_swap`). A folder that is not whole on this
//! computer is not merged into.

use crate::copies::{
    KEPT_AT_TAG, NoReturn, PHASE_READING, SAME_FILE_TAG, Unread, read_other, same_place,
    stop_if_cancelled,
};
use crate::{
    AnalyzeCopyMergeDto, ApplyCopyMergeDto, CopyMergeAnalysis, CopyMergeBase, CopyMergeOutcome,
    CopyMergePlanDto, CopyMergeResultDto, MergeRowTextsDto, MergeRowTextsResultDto,
};
use anyhow::{Context, Result, anyhow};
use common::long_operation::OperationProgress;
use project_merge::{BaseKind, Choice, Inputs, Merged, Mergers, Notice};
use skrib_format::disk_state::{DiskState, probe};
use skrib_format::folder_state::Listing;
use skrib_format::lineage::{self, Relation};
use skrib_format::{SkribShape, WorkBundle};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use work_management::disk_baseline;
use work_management::folder_swap::{self, Step};

/// What a plan says a binder with no name in either file by: its place among the
/// binders, counted from one, between two of these. The window words it in the
/// writer's language; it may stand in any text of the plan (a row's title, what a
/// question is about and its answers, a notice's subject), alone or inside an
/// item's name ("<mark>2<mark> 4", the fourth item of the second binder).
///
/// An untitled scene, chapter, part or book, and the end of a book, stand between two of
/// them as well, by the name the binder shows them under and the language it is said in:
/// `scene 2 fr-FR` ([`marked_name`] reads it). [`IN_COPY`] stands between two of them in
/// parentheses after a name, to say that it is that of a row of the copy.
pub use project_merge::merge::{IN_COPY, UNNAMED_BINDER_MARK, marked_name};

/// The phase reported while the two files are merged in memory.
pub const PHASE_MERGING: &str = "copies.merging";
/// The phase reported while both files are copied to safety.
pub const PHASE_KEEPING_BOTH: &str = "copies.keeping_both";
/// The phase reported while the merged project is written.
pub const PHASE_WRITING_MERGED: &str = "copies.writing_merged";

/// What the project folder at `path` holds, before the project is read from
/// it: the one folder a merge may replace.
fn listing_of(path: &Path) -> Result<Listing> {
    let root = disk_baseline::folder_root(path);
    Listing::scan(&root).with_context(|| format!("looking at the folder '{}'", root.display()))
}

fn read_mine(path: &str) -> Result<WorkBundle> {
    crate::copies::read_project(path)
}

/// Whether the two bundles are files of one project.
fn one_project(mine: &WorkBundle, other: &WorkBundle) -> bool {
    let id = &mine.manifest.work.unique_id;
    !id.is_empty() && *id == other.manifest.work.unique_id
}

fn merged(mine: &WorkBundle, other: &WorkBundle, choices: &BTreeMap<String, Choice>) -> Merged {
    project_merge::merge(&Inputs {
        mine,
        other,
        choices,
        mergers: &Mergers::registered(),
    })
}

/// A notice as the plan says it: its kind, and what it is about. Every notice
/// about an item, a binder or a day names it (`project_merge` names an untitled
/// item as the binder shows it, or by its binder and place). The two about the
/// whole merge, with no common state or with one that is not on record in full,
/// have no subject, and are worded without one.
fn notice(n: &Notice) -> (&'static str, String) {
    match n {
        Notice::NoCommonState => ("no_common_state", String::new()),
        Notice::TextsOnly => ("texts_only", String::new()),
        Notice::OrderKeptMine { binder } => ("order_kept_mine", binder.clone()),
        Notice::ReadingChanged { binder } => ("reading_changed", binder.clone()),
        Notice::MoveRefused { item } => ("move_refused", item.clone()),
        Notice::OutOfTrash { item } => ("out_of_trash", item.clone()),
        Notice::CommentDetached { item } => ("comment_detached", item.clone()),
        Notice::KeptBoth { item } => ("kept_both", item.clone()),
        Notice::DayKeptMine { day } => ("day_kept_mine", day.clone()),
        Notice::DayShortInCopy { day } => ("day_short_in_copy", day.clone()),
        Notice::ReferenceDropped { item } => ("reference_dropped", item.clone()),
        Notice::TrashedWith { item } => ("trashed_with", item.clone()),
        Notice::FootnoteDetached { item } => ("footnote_detached", item.clone()),
        Notice::FootnoteRelabelled { item } => ("footnote_relabelled", item.clone()),
        Notice::PairedByTitle { items } => ("paired_by_title", items.join(", ")),
    }
}

/// What bringing the copy at `dto.other_path` into the project at
/// `dto.mine_path` would do. Reads both, writes nothing.
pub fn analyze(
    dto: &AnalyzeCopyMergeDto,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
) -> Result<CopyMergePlanDto> {
    let outcome = |outcome| CopyMergePlanDto {
        outcome,
        ..Default::default()
    };
    progress(OperationProgress::new(5.0, Some(PHASE_READING.to_string())));
    if same_place(Path::new(&dto.mine_path), Path::new(&dto.other_path)) {
        return Err(anyhow::Error::msg(common::refusal_tags::with_path(
            SAME_FILE_TAG,
            &dto.mine_path.to_string(),
        )));
    }
    folder_swap::recover_quietly(Path::new(&dto.mine_path));
    let folder = match probe(Path::new(&dto.mine_path)) {
        Ok(DiskState::Folder) => Some(listing_of(Path::new(&dto.mine_path))?),
        _ => None,
    };
    let mine = read_mine(&dto.mine_path)?;
    if let Some(listing) = folder
        && let Err(e) = folder_swap::whole(Path::new(&dto.mine_path), &mine, listing)
    {
        return match e.downcast_ref::<folder_swap::NotWhole>() {
            Some(_) => Ok(outcome(CopyMergeAnalysis::MineFolderNotWhole)),
            None => Err(e),
        };
    }
    stop_if_cancelled(cancel)?;
    progress(OperationProgress::new(
        35.0,
        Some(PHASE_READING.to_string()),
    ));
    let other = match read_other(&dto.other_path) {
        Ok(other) => other,
        // This computer's failure, not the file's: an error, never an answer.
        Err(Unread::Local(e)) => return Err(e),
        Err(Unread::NeedsNewerVersion) => {
            return Ok(outcome(CopyMergeAnalysis::OtherNeedsNewerVersion));
        }
        Err(Unread::Unreadable) => return Ok(outcome(CopyMergeAnalysis::OtherUnreadable)),
    };
    if !one_project(&mine, &other) {
        return Ok(outcome(CopyMergeAnalysis::DifferentProject));
    }
    stop_if_cancelled(cancel)?;
    progress(OperationProgress::new(
        60.0,
        Some(PHASE_MERGING.to_string()),
    ));
    let (mine_fp, other_fp) = (
        lineage::state_fingerprint(&mine),
        lineage::state_fingerprint(&other),
    );
    let related = lineage::relate(
        &lineage::Copy::of(&mine, &mine_fp),
        &lineage::Copy::of(&other, &other_fp),
    );
    if matches!(
        related.relation,
        Relation::Identical | Relation::MineIsNewer | Relation::OtherIsNewer
    ) {
        return Ok(outcome(CopyMergeAnalysis::NothingToMerge));
    }
    let merged = merged(&mine, &other, &BTreeMap::new());
    let plan = &merged.plan;
    let mut out = CopyMergePlanDto {
        outcome: CopyMergeAnalysis::Ready,
        plan_fingerprint: plan.fingerprint.clone(),
        base_kind: match plan.base {
            BaseKind::Snapshot => CopyMergeBase::Snapshot,
            BaseKind::TextHistory => CopyMergeBase::TextHistory,
            BaseKind::None => CopyMergeBase::None,
        },
        ..Default::default()
    };
    for row in &plan.rows {
        out.row_keys.push(row.key.clone());
        out.row_kinds.push(row.kind.name().to_string());
        out.row_titles.push(row.title.clone());
        out.row_classes.push(row.class.name().to_string());
        for c in &row.conflicts {
            out.conflict_keys.push(c.key.clone());
            out.conflict_row_keys.push(row.key.clone());
            out.conflict_kinds.push(c.kind.name().to_string());
            out.conflict_whats.push(c.what.clone());
            out.conflict_mine.push(c.mine.clone());
            out.conflict_other.push(c.other.clone());
            out.conflict_base.push(c.base.clone());
            out.conflict_defaults
                .push(c.default.map(|d| d.name().to_string()).unwrap_or_default());
            out.conflict_allowed.push(
                c.allowed
                    .iter()
                    .map(|a| a.name())
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
    }
    for n in &plan.notices {
        let (kind, subject) = notice(n);
        out.notice_kinds.push(kind.to_string());
        out.notice_subjects.push(subject);
    }
    Ok(out)
}

/// The versions of the text `dto.row_key` names, as the two files hold them
/// now, and what the merge holds with the answer `dto.choice`.
pub fn row_texts(
    dto: &MergeRowTextsDto,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
) -> Result<MergeRowTextsResultDto> {
    progress(OperationProgress::new(5.0, Some(PHASE_READING.to_string())));
    folder_swap::recover_quietly(Path::new(&dto.mine_path));
    let mine = read_mine(&dto.mine_path)?;
    stop_if_cancelled(cancel)?;
    let other = match read_other(&dto.other_path) {
        Ok(other) => other,
        // This computer's failure, not the file's: an error, never "no such row".
        Err(Unread::Local(e)) => return Err(e),
        Err(_) => return Ok(MergeRowTextsResultDto::default()),
    };
    stop_if_cancelled(cancel)?;
    progress(OperationProgress::new(
        60.0,
        Some(PHASE_MERGING.to_string()),
    ));
    let choices: BTreeMap<String, Choice> = Choice::named(&dto.choice)
        .map(|choice| (dto.row_key.clone(), choice))
        .into_iter()
        .collect();
    let merged = merged(&mine, &other, &choices);
    Ok(match merged.texts.get(&dto.row_key) {
        Some(text) => MergeRowTextsResultDto {
            found: true,
            has_base: text.base.is_some(),
            base: text.base.clone().unwrap_or_default(),
            mine: text.mine.clone().unwrap_or_default(),
            other: text.other.clone().unwrap_or_default(),
            merged: text.merged.clone(),
        },
        None => MergeRowTextsResultDto::default(),
    })
}

/// Bring the copy at `dto.other_path` into the project at `dto.mine_path`.
///
/// 1. The project is read, and what it is on disk taken first: the digest of
///    its file, or the content of its folder. That is the one project this
///    may replace.
/// 2. The copy is read, under the limits of any project opened from
///    elsewhere.
/// 3. The merge is computed with the writer's answers. It must be of the plan
///    they saw (`plan_fingerprint`), and every conflict of it must have its
///    answer among them: none is settled by a default nobody was shown.
/// 4. Both files are copied, byte for byte, into `aside_dir` (a copy kept as a
///    folder is written there as one file). A project kept as a folder is not
///    copied: step 5 moves the folder itself there.
/// 5. The merged project is written beside the project and put in its place,
///    under the path's lock, only if what is there is still what step 1 read:
///    one rename over a file, two for a folder
///    (`work_management::folder_swap`).
/// 6. It is read back, and must hold the state that was merged. Whoever listens
///    is then told what was brought together ([`crate::merge_events`]).
///
/// Up to step 5's rename nothing has changed at the project's place. A write
/// that fails before it removes the copies it kept, each only while the file
/// it is a copy of is still there; one that fails after it, or a project that
/// does not read back, leaves them and says where.
///
/// Step 5 is the point of no return (`copies`, "Cancelling"): a cancel asked
/// for before it ends the merge `CANCELLED_TAG`, with the project as it was
/// and nothing kept; one asked for after it changes nothing, and the merge
/// says what it did.
pub fn apply(
    dto: &ApplyCopyMergeDto,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
) -> Result<CopyMergeResultDto> {
    apply_on(
        dto,
        progress_management::writer_day::today(),
        progress,
        cancel,
    )
}

/// [`apply`], today's progress row filed under `today`, the writer's calendar day
/// when the merge was asked for (`progress_management::writer_day`): the long
/// operation takes it on the caller's thread, before it runs on its own.
pub fn apply_on(
    dto: &ApplyCopyMergeDto,
    today: chrono::NaiveDate,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
) -> Result<CopyMergeResultDto> {
    let reach = NoReturn::default();
    let result = apply_with(
        dto,
        today,
        progress,
        cancel,
        &|write| write(),
        &mut |_| Ok(()),
        &reach,
    );
    reach.ended(result, cancel)
}

/// The writing of the merged project, step 5 of [`apply`], as
/// [`apply_through`] hands it over.
#[doc(hidden)]
pub type Writing<'a> = dyn FnMut() -> Result<()> + 'a;

/// [`apply`], with step 5 run through `around`. For tests, which cannot
/// otherwise make a write fail on one side or the other of its rename.
#[doc(hidden)]
pub fn apply_through(
    dto: &ApplyCopyMergeDto,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
    around: &dyn Fn(&mut Writing<'_>) -> Result<()>,
) -> Result<CopyMergeResultDto> {
    let reach = NoReturn::default();
    let today = progress_management::writer_day::today();
    let result = apply_with(
        dto,
        today,
        progress,
        cancel,
        around,
        &mut |_| Ok(()),
        &reach,
    );
    reach.ended(result, cancel)
}

/// [`apply`] into a project kept as a folder, telling `at` each step of the
/// swap as it is reached. For tests, which stop it there.
#[doc(hidden)]
pub fn apply_stepping(
    dto: &ApplyCopyMergeDto,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
    at: &mut dyn FnMut(Step) -> Result<()>,
) -> Result<CopyMergeResultDto> {
    let reach = NoReturn::default();
    let today = progress_management::writer_day::today();
    let result = apply_with(dto, today, progress, cancel, &|write| write(), at, &reach);
    reach.ended(result, cancel)
}

/// What the project is on disk: what step 5 may replace.
enum InPlace {
    File(String),
    Folder(Listing),
}

fn apply_with(
    dto: &ApplyCopyMergeDto,
    today: chrono::NaiveDate,
    progress: &(dyn Fn(OperationProgress) + Send),
    cancel: &AtomicBool,
    around: &dyn Fn(&mut Writing<'_>) -> Result<()>,
    at: &mut dyn FnMut(Step) -> Result<()>,
    reach: &NoReturn,
) -> Result<CopyMergeResultDto> {
    let outcome = |outcome| CopyMergeResultDto {
        outcome,
        ..Default::default()
    };
    let target = Path::new(&dto.mine_path);
    let incoming = Path::new(&dto.other_path);
    if dto.aside_dir.is_empty() {
        return Err(crate::copies::refused_alone(
            crate::copies::NO_PLACE_TAG,
            "no place was given to keep the two files",
        ));
    }
    if dto.choice_keys.len() != dto.choices.len() {
        return Err(crate::copies::refused_alone(
            crate::copies::UNPAIRED_ANSWERS_TAG,
            "an answer is missing its conflict, or a conflict its answer",
        ));
    }
    if same_place(target, incoming) {
        return Err(anyhow::Error::msg(common::refusal_tags::with_path(
            SAME_FILE_TAG,
            &target.display().to_string(),
        )));
    }
    let mut choices: BTreeMap<String, Choice> = BTreeMap::new();
    for (key, choice) in dto.choice_keys.iter().zip(&dto.choices) {
        let choice = Choice::named(choice).ok_or_else(|| {
            crate::copies::refused(
                crate::copies::NOT_AN_ANSWER_TAG,
                key,
                format!("'{choice}' is not an answer to a conflict"),
            )
        })?;
        choices.insert(key.clone(), choice);
    }

    progress(OperationProgress::new(5.0, Some(PHASE_READING.to_string())));
    // 1.
    crate::copies::recover_first(target, reach)?;
    let in_place = match probe(target)
        .with_context(|| format!("looking at the project at '{}'", target.display()))?
    {
        DiskState::Missing => return Ok(outcome(CopyMergeOutcome::TargetMissing)),
        DiskState::Folder => InPlace::Folder(listing_of(target)?),
        DiskState::NotDownloaded => {
            return Err(crate::copies::refused(
                crate::copies::NOT_ON_THIS_COMPUTER_TAG,
                target.display(),
                format!(
                    "the project at '{}' is not on this computer",
                    target.display()
                ),
            ));
        }
        DiskState::File { digest, .. } => InPlace::File(digest),
    };
    if let InPlace::File(digest) = &in_place
        && !dto.replace.is_empty()
        && dto.replace != *digest
    {
        return Ok(outcome(CopyMergeOutcome::MineChanged));
    }
    let mine = read_mine(&dto.mine_path)?;
    let in_place = match in_place {
        InPlace::File(digest) => Ok(digest),
        InPlace::Folder(listing) => {
            if inside(incoming, target) {
                return Err(crate::copies::refused(
                    crate::copies::INSIDE_TAG,
                    incoming.display(),
                    format!(
                        "the copy at '{}' lies inside the folder of the project, which is replaced as a whole: move the copy out of it first",
                        incoming.display()
                    ),
                ));
            }
            if let Some(why) = folder_swap::cannot_swap(target, Path::new(&dto.aside_dir)) {
                return Err(crate::copies::refused(
                    crate::copies::CANNOT_SWAP_TAG,
                    target.display(),
                    format!(
                        "the project folder '{}' cannot be replaced as a whole: {why}",
                        target.display()
                    ),
                ));
            }
            match folder_swap::whole(target, &mine, listing) {
                Ok(baseline) => Err(baseline),
                Err(e) if e.downcast_ref::<folder_swap::NotWhole>().is_some() => {
                    return Ok(outcome(CopyMergeOutcome::TargetFolderNotWhole));
                }
                Err(e) => return Err(e),
            }
        }
    };
    stop_if_cancelled(cancel)?;

    progress(OperationProgress::new(
        25.0,
        Some(PHASE_READING.to_string()),
    ));
    // 2. The copy's digest before it is read, when it is one file: what is
    // kept in step 4 must be the file that was merged.
    let incoming_digest = match probe(incoming) {
        Ok(DiskState::File { digest, .. }) => Some(digest),
        _ => None,
    };
    let other = match read_other(&dto.other_path) {
        Ok(other) => other,
        // This computer's failure, not the file's: an error, never an answer.
        Err(Unread::Local(e)) => return Err(e),
        Err(Unread::NeedsNewerVersion) => {
            return Ok(outcome(CopyMergeOutcome::OtherNeedsNewerVersion));
        }
        Err(Unread::Unreadable) => return Ok(outcome(CopyMergeOutcome::OtherUnreadable)),
    };
    if !one_project(&mine, &other) {
        return Ok(outcome(CopyMergeOutcome::DifferentProject));
    }
    stop_if_cancelled(cancel)?;

    progress(OperationProgress::new(
        45.0,
        Some(PHASE_MERGING.to_string()),
    ));
    // 3.
    let mut merged = merged(&mine, &other, &choices);
    if merged.plan.fingerprint != dto.plan_fingerprint {
        return Ok(outcome(CopyMergeOutcome::PlanChanged));
    }
    // An answer the question did not offer is no answer: the merge leaves
    // its question open (`project_merge`), and the writer is told which
    // answer was refused rather than that a question is unanswered.
    if let Some((c, choice)) = merged
        .plan
        .conflicts()
        .find_map(|(_, c)| Some((c, choices.get(&c.key)?)).filter(|(c, x)| !c.allowed.contains(x)))
    {
        return Err(crate::copies::refused(
            crate::copies::NOT_AN_ANSWER_TAG,
            &c.key,
            format!(
                "the answer '{}' is not one that question offers; nothing was written",
                choice.name()
            ),
        ));
    }
    if !merged.plan.unanswered().is_empty()
        || merged
            .plan
            .conflicts()
            .any(|(_, c)| !choices.contains_key(&c.key))
    {
        return Ok(outcome(CopyMergeOutcome::Unanswered));
    }
    // Today's row of the progress history, counted on the merged text and
    // measured from it: the words the copy brought in are on the days they were
    // written, or on none (`project_merge`); counted as today's, they would show
    // twice (`progress_management::merged`). Before the seal, so that
    // the state the record names holds it.
    progress_management::merged::start_day_again(&mut merged.bundle, today)?;
    // One moment for the whole write: the versions the history records and
    // the state the record names (`project_merge::seal`).
    project_merge::seal(&mut merged, &mine, &other, chrono::Utc::now());
    let state = lineage::state_fingerprint(&merged.bundle);
    merged.bundle.manifest.shape = match &in_place {
        Ok(_) => skrib_format::ShapeTag::Zip,
        Err(_) => skrib_format::ShapeTag::Folder,
    };
    stop_if_cancelled(cancel)?;

    progress(OperationProgress::new(
        60.0,
        Some(PHASE_KEEPING_BOTH.to_string()),
    ));
    // 4.
    let aside = Path::new(&dto.aside_dir);
    // Only ever a copy this merge made, by the name it took.
    let forget = |kept: &Path| {
        let _ = std::fs::remove_file(disk_baseline::origin_sidecar(kept));
        if kept.is_dir() {
            let _ = std::fs::remove_dir_all(kept);
        } else {
            let _ = std::fs::remove_file(kept);
        }
    };
    let kept_mine = match &in_place {
        Ok(digest) => match disk_baseline::set_aside(target, aside, digest) {
            Ok(kept) => Some(kept),
            Err(e) => {
                return match probe(target) {
                    Ok(DiskState::File { digest: now, .. }) if now == *digest => {
                        Err(crate::copies::refused(
                            crate::copies::SET_ASIDE_FAILED_TAG,
                            &dto.aside_dir,
                            format!(
                                "keeping '{}' in '{}' before it is merged into: {e:#}",
                                target.display(),
                                dto.aside_dir
                            ),
                        ))
                    }
                    _ => Ok(outcome(CopyMergeOutcome::MineChanged)),
                };
            }
        },
        Err(_) => None,
    };
    let kept_other = match keep_other(incoming, incoming_digest.as_deref(), &other, aside, target) {
        Ok(kept) => kept,
        Err(e) => {
            if let Some(kept) = &kept_mine {
                forget(kept);
            }
            return Err(crate::copies::refused(
                crate::copies::KEEP_FAILED_TAG,
                incoming.display(),
                format!(
                    "keeping the copy at '{}' as it is: {e:#}",
                    incoming.display()
                ),
            ));
        }
    };
    // The copy kept of a file is one too many only while that file is still
    // there. `Err`: the copy that came in is gone or is another file, and
    // what was kept of it stays, at the path given.
    let forget_both = || -> std::result::Result<(), PathBuf> {
        if let Some(kept) = &kept_mine {
            forget(kept);
        }
        let still_there = match &incoming_digest {
            Some(digest) => matches!(
                probe(incoming),
                Ok(DiskState::File { digest: now, .. }) if now == *digest
            ),
            None => skrib_format::read_bundle(&dto.other_path).is_ok_and(|b| {
                lineage::state_fingerprint(&b) == lineage::state_fingerprint(&other)
            }),
        };
        if still_there {
            forget(&kept_other);
            Ok(())
        } else {
            Err(kept_other.clone())
        }
    };
    // An error of a merge that replaced nothing: with where the copy brought in
    // is kept when it is the only one left of it: the tag, then the path
    // (`copies::refused`). Not `KEPT_AT_TAG`, which says the project's own file
    // is no longer the one in place: here it is.
    let nothing_replaced = |e: anyhow::Error| -> anyhow::Error {
        match forget_both() {
            Ok(()) => e,
            Err(kept) => crate::copies::refused(
                crate::copies::INCOMING_KEPT_AT_TAG,
                kept.display(),
                format!(
                    "{e:#}; the copy that was to be brought in is no longer at '{}'",
                    incoming.display()
                ),
            ),
        }
    };
    if let Err(e) = stop_if_cancelled(cancel) {
        return Err(nothing_replaced(e));
    }
    // The point of no return (`copies`, "Cancelling"): from here a cancel
    // changes nothing, and the merge says what it did.
    reach.pass();

    progress(OperationProgress::new(
        75.0,
        Some(PHASE_WRITING_MERGED.to_string()),
    ));
    // 5.
    let (kept_mine, failed) = match (&in_place, kept_mine.clone()) {
        (Err(baseline), _) => {
            let swapped = folder_swap::swap_through(
                &folder_swap::Swap {
                    target,
                    bundle: &merged.bundle,
                    state: &state,
                    was: &merged.mine_state,
                    baseline,
                    aside_dir: aside,
                },
                at,
            );
            match swapped {
                Ok(swapped) => (swapped.kept_old, None),
                // Stopped half way, and the next look at the project finishes
                // it or puts the folder back: nothing kept is let go, and the
                // writer is told where their folder is.
                Err(e) if e.downcast_ref::<folder_swap::Unfinished>().is_some() => {
                    let old = e
                        .downcast_ref::<folder_swap::Unfinished>()
                        .map(|u| u.old.clone())
                        .unwrap_or_default();
                    return Err(crate::copies::refused(
                        KEPT_AT_TAG,
                        old.display(),
                        format!(
                            "the merged project was not put in place at '{}' ({e:#}); the copy that was brought in is kept at '{}'",
                            target.display(),
                            kept_other.display()
                        ),
                    ));
                }
                // A swap that fails leaves the folder that was there, or says
                // in its error where it is.
                Err(e) if e.downcast_ref::<disk_baseline::Refused>().is_some() => {
                    return match forget_both() {
                        Ok(()) => Ok(outcome(CopyMergeOutcome::MineChanged)),
                        Err(kept) => Ok(CopyMergeResultDto {
                            other_aside_path: kept.to_string_lossy().into_owned(),
                            ..outcome(CopyMergeOutcome::MineChanged)
                        }),
                    };
                }
                // Only a test raises this, from the step it is given, to stop the swap
                // as a power cut would (`folder_swap::Interrupted`): outside tests the
                // step does nothing, and no notice is ever worded from it.
                Err(e) if e.downcast_ref::<folder_swap::Interrupted>().is_some() => return Err(e),
                Err(e)
                    if e.downcast_ref::<folder_swap::Busy>().is_some()
                        || e.downcast_ref::<folder_swap::LockLost>().is_some()
                        || e.downcast_ref::<folder_swap::InDoubt>().is_some() =>
                {
                    return Err(nothing_replaced(crate::copies::tag_swap(e)));
                }
                Err(e) => {
                    return Err(nothing_replaced(crate::copies::refused(
                        crate::copies::NOT_WRITTEN_TAG,
                        target.display(),
                        format!(
                            "the merged project was not written at '{}': {e:#}",
                            target.display()
                        ),
                    )));
                }
            }
        }
        (Ok(digest), Some(kept_mine)) => {
            let expect = disk_baseline::Expect::File(digest.clone());
            let written = {
                let lock = disk_baseline::lock(target);
                let _writing = disk_baseline::guard(&lock);
                let mut last_look = || {
                    disk_baseline::check_against(&expect, target, "").map_err(anyhow::Error::new)
                };
                around(&mut || {
                    skrib_format::write_bundle_checked(
                        &dto.mine_path,
                        SkribShape::ZipFile,
                        &merged.bundle,
                        &mut last_look,
                    )
                    .map(|_| ())
                })
            };
            match written {
                Ok(()) => (kept_mine, None),
                Err(e) => {
                    let untouched = matches!(
                        probe(target),
                        Ok(DiskState::File { digest: now, .. }) if now == *digest
                    );
                    let refused = e.downcast_ref::<disk_baseline::Refused>().is_some();
                    if untouched {
                        // Nothing was replaced: the copies kept are copies of
                        // files that are still there.
                        if refused {
                            return match forget_both() {
                                Ok(()) => Ok(outcome(CopyMergeOutcome::MineChanged)),
                                Err(kept) => Ok(CopyMergeResultDto {
                                    other_aside_path: kept.to_string_lossy().into_owned(),
                                    ..outcome(CopyMergeOutcome::MineChanged)
                                }),
                            };
                        }
                        return Err(nothing_replaced(crate::copies::refused(
                            crate::copies::NOT_WRITTEN_TAG,
                            target.display(),
                            format!(
                                "writing the merged project at '{}': {e:#}",
                                target.display()
                            ),
                        )));
                    }
                    if refused {
                        // Somebody else replaced the project meanwhile: the
                        // copy kept is now the only one of the file that was
                        // there.
                        return Ok(CopyMergeResultDto {
                            outcome: CopyMergeOutcome::MineChanged,
                            mine_aside_path: kept_mine.to_string_lossy().into_owned(),
                            other_aside_path: kept_other.to_string_lossy().into_owned(),
                            ..Default::default()
                        });
                    }
                    (kept_mine, Some(e))
                }
            }
        }
        (Ok(_), None) => unreachable!("a file in place was copied in step 4"),
    };
    let kept = |outcome| CopyMergeResultDto {
        outcome,
        output_path: dto.mine_path.clone(),
        mine_aside_path: kept_mine.to_string_lossy().into_owned(),
        other_aside_path: kept_other.to_string_lossy().into_owned(),
        comments_moved: merged.comments_moved,
        comments_orphaned: merged.comments_orphaned,
    };

    progress(OperationProgress::new(
        92.0,
        Some(PHASE_WRITING_MERGED.to_string()),
    ));
    // 6.
    let read_back = skrib_format::read_bundle(&dto.mine_path)
        .map(|b| (lineage::state_fingerprint(&b), b))
        .map_err(|e| anyhow!("{e}"));
    match (read_back, failed) {
        (Ok((fp, back)), failed) if fp == state => {
            if let Some(e) = failed {
                eprintln!(
                    "skrib: the merged project is in place at '{}', after: {e:#}",
                    target.display()
                );
            }
            crate::merge_events::merged(&dto.mine_path, &mine, &other, &back);
            Ok(kept(CopyMergeOutcome::Merged))
        }
        // The tag, then the path as a JSON string (`copies::refused`): the interface
        // reads the path from there.
        (_, Some(e)) => Err(crate::copies::refused(
            KEPT_AT_TAG,
            kept_mine.display(),
            format!(
                "writing the merged project at '{}' failed ({e:#}), and the file there is no longer the one it was",
                target.display()
            ),
        )),
        (Ok(_), None) => Err(crate::copies::refused(
            KEPT_AT_TAG,
            kept_mine.display(),
            format!(
                "the project written at '{}' does not read back as it was merged",
                target.display()
            ),
        )),
        (Err(e), None) => Err(crate::copies::refused(
            KEPT_AT_TAG,
            kept_mine.display(),
            format!(
                "the project written at '{}' does not read back ({e:#})",
                target.display()
            ),
        )),
    }
}

/// Whether `path` lies in the folder of the folder project at `project`.
pub(crate) fn inside(path: &Path, project: &Path) -> bool {
    let root = disk_baseline::folder_root(project);
    match (path.canonicalize(), root.canonicalize()) {
        (Ok(path), Ok(root)) => path.starts_with(root),
        _ => false,
    }
}

/// Keep the copy as it is, in `dir`: the file itself, byte for byte, when it
/// is one (`digest`: the file that was read); the folder, whole, when it is
/// one; otherwise the project as it was read, written as one file.
///
/// It is a version of the project at `project`, and its note says so from the
/// moment it is kept: the list of what was set aside shows it under that
/// project. It is written under a hidden name and named only once whole and
/// noted (`disk_baseline::finish_set_aside`).
fn keep_other(
    incoming: &Path,
    digest: Option<&str>,
    other: &WorkBundle,
    dir: &Path,
    project: &Path,
) -> Result<PathBuf> {
    if let Some(digest) = digest {
        return disk_baseline::set_aside_noted(incoming, dir, digest, project);
    }
    // A folder is kept as a folder, whole: what no list of the project names
    // (a photograph kept in it, a hidden note) is the writer's too, and the
    // notice names this copy as the version kept.
    if matches!(probe(incoming), Ok(DiskState::Folder)) {
        return folder_swap::keep_copy(incoming, dir, project);
    }
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let stem = incoming
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("project");
    let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S");
    let (path, partial, _hold) = disk_baseline::claim_set_aside(
        dir,
        &format!("{stem} (set aside {stamp})"),
        Some("skrib"),
        false,
    )
    .with_context(|| format!("no free name in {}", dir.display()))?;
    let mut as_file = other.clone();
    as_file.manifest.shape = skrib_format::ShapeTag::Zip;
    let kept =
        skrib_format::write_bundle(&partial.to_string_lossy(), SkribShape::ZipFile, &as_file)
            .map_err(|e| anyhow!("{e}"))
            .and_then(|_| disk_baseline::finish_set_aside(&partial, &path, project));
    if let Err(e) = kept {
        let _ = std::fs::remove_file(&partial);
        return Err(e);
    }
    Ok(path)
}
